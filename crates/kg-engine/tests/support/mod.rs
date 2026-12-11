//! Shared helpers of the search parity tests: the Python reference runner, project loading from
//! legacy data and a deterministic query generator.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kg_engine::Kg;
use serde_json::{Value, json};

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf()
}

/// Runs `search_reference.py` with `input` on stdin; `None` when no Python is available.
pub fn python_reference(input: &Value) -> Option<Vec<Value>> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/search_reference.py");
    let mut child = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .env("KG_REPO_ROOT", repo_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    {
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "Python reference failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

/// Copies the parts of a legacy project the search reads (graph, schema, canvases) to `dest`.
pub fn copy_legacy(src: &Path, dest: &Path) {
    std::fs::create_dir_all(dest.join("canvas")).unwrap();
    for name in ["graph.json", "schema.json"] {
        if src.join(name).is_file() {
            std::fs::copy(src.join(name), dest.join(name)).unwrap();
        }
    }
    if let Ok(entries) = std::fs::read_dir(src.join("canvas")) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().is_some_and(|x| x == "json") {
                std::fs::copy(&p, dest.join("canvas").join(e.file_name())).unwrap();
            }
        }
    }
}

pub struct Loaded {
    pub kg: Kg,
    pub id_map: HashMap<String, String>,
}

pub async fn load(dir: &Path, project: &str) -> Loaded {
    let t = kg_legacy::translate_dir(dir).expect("translate legacy project");
    let id_map: HashMap<String, String> = t.id_map.clone().into_iter().collect();
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    kg_legacy::import(store.as_ref(), project, t, false)
        .await
        .expect("import");
    Loaded {
        kg: Kg::new(store),
        id_map,
    }
}

/// Deterministic pseudo-random sequence (no dependency on `rand`).
pub struct Lcg(pub u64);

impl Lcg {
    pub fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(str::to_string)
        .collect()
}

/// What the query generator needs of a node (legacy vocabulary).
pub struct NodeInfo {
    pub title: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub summary: String,
    pub author: Option<String>,
    pub repo: Option<String>,
    pub domain: Option<String>,
    pub status: String,
}

impl NodeInfo {
    pub fn from_legacy(x: &Value) -> Self {
        let strings = |v: &Value| -> Vec<String> {
            v.as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| t.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        Self {
            title: x["titulo"].as_str().unwrap_or("").into(),
            kind: x["tipo"].as_str().unwrap_or("").into(),
            tags: strings(&x["tags"]),
            aliases: strings(&x["apelidos"]),
            summary: x["resumo"].as_str().unwrap_or("").into(),
            author: x["origem"]["criadoPor"].as_str().map(String::from),
            repo: x["fontes"]
                .as_array()
                .and_then(|f| f.iter().find_map(|s| s["repo"].as_str().map(String::from))),
            domain: x["dominio"].as_str().map(String::from),
            status: x["ciclo"]["status"].as_str().unwrap_or("ativo").into(),
        }
    }
}

/// Queries derived from the data: titles, words, aliases, tags, plurals, typos, prefixes,
/// combinations, canvas texts, absent words and filters.
pub fn derive_queries(
    graph_nodes: &[NodeInfo],
    canvases: &[(String, Vec<String>)],
    count: usize,
) -> Vec<(String, Value)> {
    let mut rng = Lcg(7);
    let mut out: Vec<(String, Value)> = Vec::new();
    for q in [
        "wallet",
        "wallets",
        "walet",
        "carteira",
        "notificacao email",
        "saldo",
        "teste benchmark",
    ] {
        out.push((q.to_string(), json!({})));
    }
    if graph_nodes.is_empty() {
        return out;
    }
    let step = (graph_nodes.len() / count.max(1)).max(1);
    let mut all_summary_words: Vec<String> = Vec::new();
    for n in graph_nodes {
        all_summary_words.extend(words(&n.summary));
    }
    for (i, n) in graph_nodes.iter().enumerate() {
        if i % step != 0 {
            continue;
        }
        let (title, kind, tags, aliases, summary) =
            (&n.title, &n.kind, &n.tags, &n.aliases, &n.summary);
        let tw = words(title);
        out.push((title.clone(), json!({})));
        if tw.len() >= 2 {
            out.push((format!("{} {}", tw[0], tw[1]), json!({})));
        }
        if let Some(w) = tw.get(rng.next(tw.len())) {
            out.push((w.clone(), json!({})));
            out.push((format!("{w}s"), json!({})));
            if w.chars().count() >= 5 {
                let mut c: Vec<char> = w.chars().collect();
                c.remove(rng.next(c.len()));
                out.push((c.into_iter().collect(), json!({})));
                out.push((w.chars().take(4).collect(), json!({})));
            }
        }
        if let Some(a) = aliases.first() {
            out.push((a.clone(), json!({})));
        }
        if let Some(t) = tags.first() {
            out.push((t.replace('-', " "), json!({"tags": [t]})));
        }
        let sw = words(summary);
        if sw.len() >= 2 {
            out.push((format!("{} {}", sw[0], sw[sw.len() - 1]), json!({})));
        }
        if !all_summary_words.is_empty() {
            let a = &all_summary_words[rng.next(all_summary_words.len())];
            let b = &all_summary_words[rng.next(all_summary_words.len())];
            out.push((format!("{a} {b}"), json!({})));
        }
        out.push((title.clone(), json!({"tipos": [kind]})));
        if let Some(a) = &n.author {
            out.push((title.clone(), json!({"por": [a]})));
        }
        if let Some(r) = &n.repo {
            out.push((title.clone(), json!({"repos": [r]})));
        }
        if let Some(d) = &n.domain {
            out.push((title.clone(), json!({"dominios": [d]})));
        }
        if let Some(t) = tags.iter().find(|t| t.starts_with("tarefa-")) {
            out.push((
                title.clone(),
                json!({"tarefa": t.trim_start_matches("tarefa-")}),
            ));
        }
        if n.status != "ativo" {
            out.push((title.clone(), json!({"status": [n.status]})));
        }
        if i % (step * 4) == 0 {
            out.push((title.clone(), json!({"incluir_obsoletos": true})));
            out.push((title.clone(), json!({"natureza": ["no"]})));
        }
        out.push((
            format!("{} xqzvbw", tw.first().cloned().unwrap_or_default()),
            json!({}),
        ));
    }
    for (title, section_titles) in canvases {
        out.push((title.clone(), json!({})));
        if let Some(s) = section_titles.first() {
            out.push((s.clone(), json!({"natureza": ["canvas"]})));
        }
    }
    out.push(("".to_string(), json!({})));
    out.push(("zzzz qqqq".to_string(), json!({})));
    out
}

pub fn overlap(a: &[String], b: &[String]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let sa: std::collections::HashSet<_> = a.iter().collect();
    let common = b.iter().filter(|x| sa.contains(x)).count();
    common as f64 / a.len().max(b.len()) as f64
}

pub type Sorted = BTreeMap<String, Value>;
