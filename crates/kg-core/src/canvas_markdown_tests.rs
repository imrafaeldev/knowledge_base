//! Differential tests: the legacy `canvas_markdown.py` and this port must print the same bytes for the
//! versioned fixtures, every real canvas under `data/*/canvas` (when present) and adversarial texts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use super::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A legacy `graph.json` as the export sees it (legacy vocabulary, no aliases).
fn view_of(graph: &Value) -> GraphView {
    let mut view = GraphView::default();
    for n in graph["nos"].as_array().into_iter().flatten() {
        let id = n["id"].as_str().unwrap().to_string();
        view.nodes.insert(
            id.clone(),
            GraphNode {
                id,
                title: n["titulo"].as_str().unwrap_or_default().to_string(),
                active: n["ciclo"]["status"] != "obsoleto",
            },
        );
    }
    for a in graph["arestas"].as_array().into_iter().flatten() {
        view.edges.push(GraphEdge {
            from: a["origem"].as_str().unwrap().to_string(),
            to: a["destino"].as_str().unwrap().to_string(),
            kind: a["tipo"].as_str().unwrap().to_string(),
            alt_kind: None,
            description: a["descricao"].as_str().unwrap_or_default().to_string(),
            active: a["ciclo"]["status"] != "obsoleto",
        });
    }
    view
}

struct Case {
    name: String,
    doc: Value,
    section: Option<String>,
    base: Option<String>,
    /// Path of a legacy graph.json.
    graph: Option<PathBuf>,
}

fn case(name: &str, doc: Value) -> Case {
    Case {
        name: name.into(),
        doc,
        section: None,
        base: None,
        graph: None,
    }
}

/// Runs the legacy converter on every case; each result is `{"ok": text}` or `{"error": [kind, code]}`.
fn python_export(cases: &[Case]) -> Vec<Value> {
    let script = r#"
import json, sys
sys.path.insert(0, sys.argv[1] + "/scripts")
from kglib import ErroKG, canvas_markdown
from kglib.canvas_dsl import ErroDSL
graphs = {}
out = []
for c in json.load(sys.stdin):
    grafo = None
    if c["graph"]:
        grafo = graphs.setdefault(c["graph"], json.load(open(c["graph"], encoding="utf-8")))
    try:
        out.append({"ok": canvas_markdown.exportar(c["doc"], secao=c["section"], base=c["base"], grafo=grafo)})
    except ErroDSL as e:
        out.append({"error": ["dsl", e.codigo]})
    except ErroKG as e:
        out.append({"error": ["kg", str(e)]})
print(json.dumps(out))
"#;
    let input: Vec<Value> = cases
        .iter()
        .map(|c| json!({"doc": c.doc, "section": c.section, "base": c.base, "graph": c.graph}))
        .collect();
    let mut child = Command::new("python3")
        .args(["-I", "-c", script, repo().to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let payload = serde_json::to_vec(&input).unwrap();
    let writer =
        std::thread::spawn(move || std::io::Write::write_all(&mut stdin, &payload).unwrap());
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn compare(cases: &[Case]) {
    let python = python_export(cases);
    let mut graphs: HashMap<PathBuf, GraphView> = HashMap::new();
    let mut failures = Vec::new();
    for (c, py) in cases.iter().zip(&python) {
        let view = c
            .graph
            .as_ref()
            .map(|p| &*graphs.entry(p.clone()).or_insert_with(|| view_of(&read(p))));
        let rust = export(&c.doc, c.section.as_deref(), c.base.as_deref(), view);
        match (&rust, py) {
            (Ok(md), py) if py.get("ok").is_some() => {
                if py["ok"].as_str().unwrap() != md {
                    failures.push(format!(
                        "{}: text differs\n--- python\n{}\n--- rust\n{md}",
                        c.name,
                        py["ok"].as_str().unwrap()
                    ));
                }
            }
            (Err(e), py) if py.get("error").is_some() => {
                if py["error"][0] == "dsl" && py["error"][1] != e.code.as_str() {
                    failures.push(format!(
                        "{}: error code {} vs {}",
                        c.name, py["error"][1], e.code
                    ));
                }
            }
            (r, py) => failures.push(format!(
                "{}: rust {:?} vs python {py}",
                c.name,
                r.as_ref().map(|s| s.len())
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n=====\n")
    );
}

fn fixtures() -> Vec<(String, Value)> {
    [
        "nucleo",
        "visuais",
        "graficos",
        "leitura",
        "coreografia",
        "norma",
        "benchmark-wallet",
    ]
    .iter()
    .map(|n| {
        let mut d = read(&repo().join(format!("tests/fixtures/canvas/{n}.json")));
        d["id"] = json!(n);
        d["revisao"] = json!(1);
        (n.to_string(), d)
    })
    .collect()
}

#[test]
fn every_block_type_and_pattern_has_a_converter() {
    assert_eq!(types_without_converter(), Vec::<String>::new());
    let mut known: Vec<&str> = CONVERTED_TYPES.to_vec();
    known.sort_unstable();
    assert_eq!(known, canvas_dsl::block_types());
}

#[test]
fn fixtures_match_python_and_have_no_html() {
    let mut cases = Vec::new();
    for (name, doc) in fixtures() {
        for base in [
            None,
            Some("https://kg.exemplo/"),
            Some("https://kg.exemplo:8443/p"),
            Some("http://[::1]:8765/"),
        ] {
            let mut c = case(&format!("{name} {base:?}"), doc.clone());
            c.base = base.map(str::to_string);
            cases.push(c);
        }
        for sec in arr(g(&doc, "secoes")) {
            let mut c = case(&format!("{name} section {}", sec["id"]), doc.clone());
            c.section = sec["id"].as_str().map(str::to_string);
            cases.push(c);
        }
        let md = export(&doc, None, None, None).unwrap();
        assert_eq!(
            md,
            export(&doc, None, None, None).unwrap(),
            "deterministic: {name}"
        );
        assert!(md.starts_with(&format!("# {}", doc["titulo"].as_str().unwrap())));
        assert!(md.ends_with('\n') && !md.ends_with("\n\n"));
    }
    compare(&cases);
}

#[test]
fn real_canvases_match_python_byte_for_byte() {
    let data = repo().join("data");
    let Ok(projects) = std::fs::read_dir(&data) else {
        eprintln!("no data/ directory: skipped");
        return;
    };
    let mut cases = Vec::new();
    let mut projects: Vec<_> = projects.flatten().map(|e| e.path()).collect();
    projects.sort();
    for project in projects {
        let graph = project.join("graph.json");
        let graph = graph.is_file().then_some(graph);
        let Ok(files) = std::fs::read_dir(project.join("canvas")) else {
            continue;
        };
        let mut files: Vec<_> = files
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for file in files {
            let Ok(doc) = serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap())
            else {
                continue;
            };
            let name = format!(
                "{}/{}",
                project.file_name().unwrap().to_string_lossy(),
                file.file_name().unwrap().to_string_lossy()
            );
            for sec in arr(g(&doc, "secoes")) {
                let mut c = case(&format!("{name}#{}", sec["id"]), doc.clone());
                c.section = sec["id"].as_str().map(str::to_string);
                c.graph = graph.clone();
                cases.push(c);
            }
            let mut c = case(&name, doc);
            c.graph = graph.clone();
            cases.push(c);
        }
    }
    eprintln!("{} real cases", cases.len());
    compare(&cases);
}

fn texts() -> Vec<Value> {
    let pieces = [
        "`",
        "``",
        "```",
        "\\`",
        "\\\\`",
        "\n",
        "\n\n",
        "    ",
        "> ",
        "- ",
        "1. ",
        "~~~",
        "<img src=x onerror=1>",
        "x ",
    ];
    let mut combos: Vec<String> = Vec::new();
    for a in pieces {
        combos.push(a.to_string());
        for b in pieces {
            combos.push(format!("{a}{b}"));
        }
    }
    let (mut n3, mut n4) = (0usize, 0usize);
    for a in pieces {
        for b in pieces {
            for c in pieces {
                if n3 % 5 == 0 {
                    combos.push(format!("{a}{b}{c}"));
                }
                n3 += 1;
                for d in pieces {
                    if n4 % 97 == 0 {
                        combos.push(format!("{a}{b}{c}{d}"));
                    }
                    n4 += 1;
                }
            }
        }
    }
    combos
        .into_iter()
        .map(|c| json!(format!("{c}<img src=x onerror=1>")))
        .collect()
}

#[test]
fn adversarial_texts_match_python() {
    let mut cases = Vec::new();
    let all = texts();
    assert!(all.len() > 600);
    // several blocks per document keeps the Python start-up cost low
    for (i, chunk) in all.chunks(8).enumerate() {
        let blocks: Vec<Value> = chunk
            .iter()
            .enumerate()
            .flat_map(|(j, t)| {
                vec![
                    json!({"id": format!("m{j}"), "tipo": "markdown", "texto": t}),
                    json!({"id": format!("l{j}"), "tipo": "lista", "itens": [t]}),
                    json!({"id": format!("a{j}"), "tipo": "aviso", "texto": t}),
                    json!({"id": format!("c{j}"), "tipo": "cartoes", "itens": [{"titulo": t, "texto": t}]}),
                    json!({"id": format!("e{j}"), "tipo": "etapas", "itens": [{"titulo": t, "texto": t}]}),
                    json!({"id": format!("t{j}"), "tipo": "tabela", "colunas": [t], "linhas": [[t]]}),
                    json!({"id": format!("h{j}"), "tipo": "cabecalho", "texto": t}),
                    json!({"id": format!("d{j}"), "tipo": "destaque", "titulo": t, "subtitulo": t, "texto": t}),
                ]
            })
            .collect();
        cases.push(case(
            &format!("adversarial {i}"),
            json!({"id": "x", "revisao": 1, "titulo": "T", "blocos": blocks}),
        ));
        // one per document as well: a fence left open must not leak into the next block
        let single = json!({"id": "x", "revisao": 1, "titulo": "T", "blocos": [{"id": "m", "tipo": "markdown", "texto": chunk[0]}]});
        cases.push(case(&format!("adversarial single {i}"), single));
    }
    compare(&cases);
}

#[test]
fn hand_written_cases_and_bases_match_python() {
    let mut cases = vec![
        case(
            "html",
            json!({"id": "x", "revisao": 1, "titulo": "T <b>x</b>", "blocos": [
            {"id": "a", "tipo": "markdown", "texto": "Veja <script>alert(1)</script> e <https://exemplo.com> e `<div>`\n\n```html\n<p>fica no código</p>\n```"},
            {"id": "b", "tipo": "tabela", "colunas": ["a|b", "<i>"], "linhas": [["1\n2", "<br>"]]},
            {"id": "c", "tipo": "codigo", "codigo": "x = '<a>'\n```\nfim", "linguagem": "py"}]}),
        ),
        case(
            "sources",
            json!({"id": "x", "revisao": 1, "titulo": "T", "blocos": [
            {"id": "a", "tipo": "markdown", "texto": "barra \\<b>x</b> e \\\\<i>y</i>"},
            {"id": "b", "tipo": "markdown", "texto": "x ``` <img src=x onerror=alert(1)> `` y"},
            {"id": "c", "tipo": "codigo", "codigo": "a = 1", "linguagem": "py`x<b>", "arquivo": "a`b<i>.py"},
            {"id": "d", "tipo": "visual", "padrao": "codigo-anotado", "dados": {"codigo": "x", "linguagem": "```<u>", "anotacoes": [{"id": "n", "inicio": 1, "fim": 1, "texto": "t"}, {"id": "o", "inicio": 2, "fim": 5, "texto": "u"}]}}],
            "fontes": [{"tipo": "pesquisa", "url": "<img src=x onerror=alert(1)>"}, {"tipo": "doc", "url": "https://ok.exemplo/a b<i>"},
                       {"tipo": "pesquisa", "url": "https://ok.exemplo/p"}, {"tipo": "codigo", "repo": "r`<s>", "caminho": "c.go", "linhas": [3, 9]},
                       {"tipo": "codigo", "repo": "r", "caminho": "d.go", "linhas": [4, 4]}, {"tipo": "doc", "caminho": "docs/a.md"},
                       "pesquisa:<script>x</script>", "https://ok.exemplo/s", "https://x/\n"]}),
        ),
        case(
            "indent",
            json!({"id": "x", "revisao": 1, "titulo": "T", "blocos": [
            {"id": "a", "tipo": "markdown", "texto": "    <div>codigo</div>\n\ntexto\n- item\n\n    <i>x</i>\n\na\n    <b>\n`a\nb` <img src=x onerror=c> `c`\n\n`a\n\nb` <img>\n```x`y\n<img src=x onerror=2>\n~~~\n<b>x</b>\n~~~"}]}),
        ),
        case(
            "numbers",
            json!({"id": "x", "revisao": 1, "titulo": "T", "secoes": [{"id": "s", "titulo": "S", "blocos": [
            {"id": "m", "tipo": "metrica", "rotulo": "R", "valor": 1234567.891, "variacao": "+3", "contexto": "c"},
            {"id": "t", "tipo": "tabela", "colunas": ["a", "b", "c"], "linhas": [[1.0, 1e-7, 123456789012.0], [0.1, 1e22, true], [null, 12345678901234567i64, -0.0]]},
            {"id": "v", "tipo": "visual", "padrao": "barras", "dados": {"categorias": ["a", "b", "c"], "unidade": "ms", "series": [
                {"id": "s1", "rotulo": "Base", "valores": [1.0, 0.123456789012345, 123456789012i64], "procedencia": "inferido"}]}},
            {"id": "p", "tipo": "visual", "padrao": "pizza", "dados": {"categorias": ["a", "b", "c"], "series": [{"id": "s1", "rotulo": "S", "valores": [0.1, 0.2, 0.3]}]}},
            {"id": "h", "tipo": "visual", "padrao": "histograma", "dados": {"valores": [1, 2, 2, 3, 3, 3, 4, 4, 4, 4, 10.5], "unidade": "s", "procedencia": "verificado"}},
            {"id": "h2", "tipo": "visual", "padrao": "histograma", "dados": {"valores": [5, 5, 5]}},
            {"id": "d", "tipo": "visual", "padrao": "dispersao", "dados": {"eixoX": "ex", "pontos": [{"id": "a", "rotulo": "A", "x": 1.5, "y": 2, "procedencia": "hipotetico"}, {"id": "b", "rotulo": "B", "x": 1e20, "y": 0.000012}]}},
            {"id": "mx", "tipo": "visual", "padrao": "matriz", "dados": {"eixos": {"x": {"rotulo": "X", "baixo": "b", "alto": "a"}, "y": {"rotulo": "Y", "baixo": "b", "alto": "a"}}, "itens": [{"id": "i", "rotulo": "I", "x": 0.125, "y": 0.375}, {"id": "j", "rotulo": "J", "x": 1, "y": 0.005, "procedencia": "verificado"}]}},
            {"id": "es", "tipo": "visual", "padrao": "espectro", "dados": {"eixo": {"rotulo": "E", "baixo": "b", "alto": "a"}, "itens": [{"id": "i", "rotulo": "I", "posicao": 0.125}, {"id": "j", "rotulo": "J", "posicao": 0.005, "detalhes": "d"}, {"id": "k", "rotulo": "K", "posicao": 0.025}]}}]}]}),
        ),
    ];
    // base URLs: accepted and refused
    for base in [
        "javascript:alert(1)",
        "ftp://x/",
        "http://",
        "http://a b/",
        "http://x/)[y](z",
        "http://x/<i>",
        "x.com",
        "http://x:abc/",
        "http://x:0/",
        "http://x:65536/",
        "http://x:8080",
        "http://x:8080/a/b/",
        "HTTP://X/",
        "https://kg.exemplo:8443/p",
        "http://[::1]:8765/",
        "http://[::1/",
        "http://x/[a]",
        "http://x/]b",
        "http://[::1]/[",
        "http://user@host/",
        "http://u:p@host:1/",
        "http://[FE80::1]/",
        "http://[::1]:/",
        "http://x:/",
        "//x/",
        "http:/x/",
        "http://x/?a=1",
        "http://x/#f",
        "http://[zz]/",
        "https://xn--e1afmkfd.example/",
        "http://x:١٢/",
        "",
        " http://x/",
    ] {
        let mut c = case(
            &format!("base {base:?}"),
            json!({"id": "d", "revisao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}),
        );
        c.base = Some(base.to_string());
        cases.push(c);
    }
    let mut missing = case(
        "section missing",
        json!({"id": "d", "revisao": 1, "titulo": "T", "secoes": [{"id": "s", "titulo": "S", "blocos": []}]}),
    );
    missing.section = Some("nada".into());
    cases.push(missing);
    compare(&cases);
}

#[test]
fn error_for_missing_section_lists_the_sections() {
    let doc = json!({"id": "d", "revisao": 1, "titulo": "T", "secoes": [{"id": "um", "titulo": "U", "blocos": []}, {"id": "dois", "titulo": "D", "blocos": []}]});
    let e = export(&doc, Some("nada"), None, None).unwrap_err();
    assert_eq!(e.code, "SECAO_INEXISTENTE");
    assert!(e.message.contains("um, dois"), "{}", e.message);
    let e = export(&json!({"id": "d", "titulo": "T"}), Some("nada"), None, None).unwrap_err();
    assert!(e.message.contains("the canvas has no sections"));
    let e = export(&doc, None, Some("javascript:alert(1)"), None).unwrap_err();
    assert_eq!(e.code, "CANVAS_BASE_INVALIDA");
    assert!(e.hint.is_some());
}

#[test]
fn graph_cut_uses_the_view_with_aliases_and_alt_kinds() {
    // a project imported into the English vocabulary: ids and kinds are mapped back to the legacy spelling
    let mut view = GraphView::default();
    for (canon, shown, title) in [
        ("service:a", "servico:a", "A"),
        ("concept:b", "conceito:b", "B"),
    ] {
        view.nodes.insert(
            canon.into(),
            GraphNode {
                id: shown.into(),
                title: title.into(),
                active: true,
            },
        );
        view.aliases.insert(shown.into(), canon.into());
    }
    view.edges.push(GraphEdge {
        from: "service:a".into(),
        to: "concept:b".into(),
        kind: legacy_relation_name("applies-rule").into(),
        alt_kind: Some("applies-rule".into()),
        description: "usa".into(),
        active: true,
    });
    let doc = json!({"id": "g", "revisao": 1, "titulo": "G", "blocos": [
        {"id": "r", "tipo": "grafo", "nos": ["servico:a"], "profundidade": 1, "relacoes": ["applies-rule"]}]});
    let md = export(&doc, None, None, Some(&view)).unwrap();
    assert!(md.contains("- A (`servico:a`)\n- B (`conceito:b`)"), "{md}");
    assert!(md.contains("- A → aplica-regra → B: usa"), "{md}");
}
