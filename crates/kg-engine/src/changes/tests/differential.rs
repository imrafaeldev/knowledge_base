//! Differential: the Python service and the Rust engine read the same real Changes (a copy of `data/<project>`).
//! Tolerant of absence: a project without a `changes` directory is skipped.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &q);
        } else {
            fs::copy(&p, &q).unwrap();
        }
    }
}

const SCRIPT: &str = r##"
import json, sys, os
sys.path.insert(0, sys.argv[2])
from pathlib import Path
from kglib import ErroKG
from kglib.normas import servico
raiz = Path(sys.argv[1])
def seguro(f, *a):
    try:
        return f(raiz, *a)
    except ErroKG as e:
        return {"__erro": e.codigo}
out = {"listar": servico.listar(raiz), "obter": {}, "secoes": {}, "itens": {}, "toon": {}, "visao": {}, "diff": {},
       "conflitos": {}, "conformidade": {}, "impacto": {}, "specs": {}, "spec_reqs": {}}
for c in out["listar"]:
    i = c["id"]
    out["obter"][i] = seguro(servico.obter, {"id": i})
    out["secoes"][i] = seguro(servico.obter, {"id": i, "secoes": ["objetivo", "progresso", "estado", "evidencias"]})
    out["itens"][i] = seguro(servico.obter, {"id": i, "itens": ["delta:d1", "tarefa:" + (out["obter"][i].get("contrato", {}).get("tarefas") or [{"id": "x"}])[0]["id"]]})
    out["toon"][i] = seguro(servico.obter, {"id": i, "formato": "toon"})
    out["visao"][i] = seguro(lambda r, x: servico.visao(r, x), i)
    if c["revisao"] > 1:
        out["diff"][i] = seguro(servico.diff, {"id": i})
        out["obter"][i + "@1"] = seguro(servico.obter, {"id": i, "revisao": 1})
        out["visao"][i + "@1"] = seguro(lambda r, x: servico.visao(r, x, 1), i)
    out["conflitos"][i] = seguro(servico.conflitos, {"id": i})
    out["conformidade"][i] = seguro(servico.conformidade_de, {"id": i})
    out["impacto"][i] = seguro(servico.impacto_de, {"id": i})
out["spec_listar"] = servico.spec_listar(raiz)
for s in out["spec_listar"]["specs"]:
    cap = s["capacidade"]
    out["specs"][cap] = seguro(servico.spec_obter, {"capacidade": cap})
    for r in s["requisitos"][:3]:
        out["spec_reqs"][cap + "#" + r["id"]] = seguro(servico.spec_obter, {"capacidade": cap, "requisito": r["id"]})
out["drift"] = servico.drift(raiz)
print(json.dumps(out, ensure_ascii=False))
"##;

/// Translate API field names on both sides, including nested objects. Persisted
/// legacy documents may use Portuguese on both sides, so both are normalized.
fn english_keys(value: &Value) -> Value {
    const NAMES: &[(&str, &str)] = &[
        ("revisao", "revision"),
        ("bloqueada", "blocked"),
        ("conflitos", "conflicts"),
    ];
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let translated = NAMES
                        .iter()
                        .find(|(pt, _)| *pt == key)
                        .map_or(key.as_str(), |(_, en)| *en);
                    let value = if matches!(key.as_str(), "estado" | "status" | "resultado") {
                        const ENUMS: &[(&str, &str)] = &[
                            ("rascunho", "draft"),
                            ("proposta", "proposed"),
                            ("aprovada", "approved"),
                            ("aprovado", "approved"),
                            ("pendente", "pending"),
                            ("em-andamento", "in-progress"),
                            ("concluida", "done"),
                            ("falhou", "failed"),
                            ("bloqueada", "blocked"),
                            ("arquivada", "archived"),
                            ("cancelada", "cancelled"),
                        ];
                        match value
                            .as_str()
                            .and_then(|s| ENUMS.iter().find(|(pt, _)| *pt == s))
                        {
                            Some((_, en)) => json!(en),
                            None => english_keys(value),
                        }
                    } else {
                        english_keys(value)
                    };
                    (translated.to_string(), value)
                })
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(english_keys).collect()),
        _ => value.clone(),
    }
}

/// Differences between two JSON values, skipping the human-readable message fields (they are English here).
fn diff(a: &Value, b: &Value, path: &str, skip: &[&str], out: &mut Vec<String>) {
    diff_normalized(&english_keys(a), &english_keys(b), path, skip, out);
}

fn diff_normalized(a: &Value, b: &Value, path: &str, skip: &[&str], out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                if skip.contains(&k.as_str()) {
                    continue;
                }
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => diff_normalized(p, q, &format!("{path}.{k}"), skip, out),
                    (p, q) => out.push(format!(
                        "{path}.{k}: python={} rust={}",
                        p.map(|v| v.to_string())
                            .unwrap_or("-".into())
                            .chars()
                            .take(80)
                            .collect::<String>(),
                        q.map(|v| v.to_string())
                            .unwrap_or("-".into())
                            .chars()
                            .take(80)
                            .collect::<String>()
                    )),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                diff_normalized(p, q, &format!("{path}[{i}]"), skip, out);
            }
        }
        _ if a == b => {}
        _ => out.push(format!(
            "{path}: python={} rust={}",
            a.to_string().chars().take(120).collect::<String>(),
            b.to_string().chars().take(120).collect::<String>()
        )),
    }
}

async fn rust_side(kg: &Kg, listed: &[Value]) -> Value {
    fn ok(r: Result<Value>) -> Value {
        r.unwrap_or_else(|e| json!({"__erro": e.code}))
    }
    let mut out = serde_json::Map::new();
    for name in [
        "obter",
        "secoes",
        "itens",
        "toon",
        "visao",
        "diff",
        "conflitos",
        "conformidade",
        "impacto",
        "specs",
        "spec_reqs",
    ] {
        out.insert(name.to_string(), json!({}));
    }
    let mut put = |name: &str, key: &str, v: Value| {
        out.entry(name.to_string()).or_insert_with(|| json!({}))[key] = v;
    };
    for c in listed {
        let i = c["id"].as_str().unwrap();
        let o =
            |sections: &[&str], items: &[String], toon: bool, revision: Option<i64>| ReadOptions {
                id: i.into(),
                sections: sections.iter().map(|s| s.to_string()).collect(),
                items: items.to_vec(),
                toon,
                revision,
            };
        let whole = ok(kg.change_read("demo", &o(&[], &[], false, None)).await);
        put("obter", i, whole.clone());
        put(
            "secoes",
            i,
            ok(kg
                .change_read(
                    "demo",
                    &o(
                        &["objetivo", "progresso", "estado", "evidencias"],
                        &[],
                        false,
                        None,
                    ),
                )
                .await),
        );
        let first_task = whole["contrato"]["tarefas"][0]["id"]
            .as_str()
            .unwrap_or("x")
            .to_string();
        put(
            "itens",
            i,
            ok(kg
                .change_read(
                    "demo",
                    &o(
                        &[],
                        &["delta:d1".into(), format!("tarefa:{first_task}")],
                        false,
                        None,
                    ),
                )
                .await),
        );
        put(
            "toon",
            i,
            ok(kg.change_read("demo", &o(&[], &[], true, None)).await),
        );
        put("visao", i, ok(kg.change_view("demo", i, None).await));
        if c["revisao"].as_i64().unwrap() > 1 {
            put(
                "diff",
                i,
                ok(kg.change_diff_view("demo", i, None, None).await),
            );
            put(
                "obter",
                &format!("{i}@1"),
                ok(kg.change_read("demo", &o(&[], &[], false, Some(1))).await),
            );
            put(
                "visao",
                &format!("{i}@1"),
                ok(kg.change_view("demo", i, Some(1)).await),
            );
        }
        put(
            "conflitos",
            i,
            ok(kg.changes_read("demo", |tx| tx.conflicts(i)).await),
        );
        put(
            "conformidade",
            i,
            ok(kg.changes_read("demo", |tx| tx.conformance(i)).await),
        );
        put(
            "impacto",
            i,
            ok(kg.changes_read("demo", |tx| tx.impact(i, None)).await),
        );
    }
    let spec_list = kg.spec_index("demo").await.unwrap();
    for s in spec_list["specs"].as_array().unwrap() {
        let cap = s["capacidade"].as_str().unwrap();
        put(
            "specs",
            cap,
            ok(kg.spec_view("demo", cap, None, false).await),
        );
        for r in s["requisitos"].as_array().unwrap().iter().take(3) {
            let rid = r["id"].as_str().unwrap();
            put(
                "spec_reqs",
                &format!("{cap}#{rid}"),
                ok(kg.spec_view("demo", cap, Some(rid), false).await),
            );
        }
    }
    out.insert("spec_listar".into(), spec_list);
    out.insert(
        "drift".into(),
        kg.drift_report("demo", &WriteMeta::default(), false)
            .await
            .unwrap(),
    );
    Value::Object(out)
}

async fn project_diffs(project: &str) -> Option<Vec<String>> {
    let src = repo().join("data").join(project);
    if !src.join("changes").is_dir() {
        eprintln!("{project}: no changes directory, skipped");
        return None;
    }
    let tmp = tempfile::tempdir().unwrap();
    let copy = tmp.path().join("data").join(project);
    copy_dir(&src, &copy);
    // Both implementations must resolve workspace sources against the same
    // isolated copy; Python otherwise falls back to its installed source tree.
    copy_dir(&repo().join("scripts"), &tmp.path().join("scripts"));
    copy_dir(
        &repo().join("knowledge/viewer"),
        &tmp.path().join("knowledge/viewer"),
    );
    let out = Command::new("python3")
        .args(["-I", "-c", SCRIPT])
        .arg(tmp.path())
        .arg(tmp.path().join("scripts"))
        .env("KG_RAIZ", tmp.path())
        .env("KG_REPO", tmp.path())
        .env("KG_PROJETO", project)
        .output()
        .expect("python3");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let py: Value = serde_json::from_slice(&out.stdout).unwrap();

    let url = format!("sqlite:{}", tmp.path().join("kg.db").display());
    let store = kg_store::open(&url, Default::default()).await.unwrap();
    let t = kg_legacy::translate_dir(&copy).unwrap();
    kg_legacy::import(&*store, "demo", t, false).await.unwrap();
    store.set_root("demo", tmp.path().to_str()).await.unwrap();
    let kg = Kg::new(store);
    let listed = kg.changes_index("demo", &[]).await.unwrap();
    let rs = {
        let mut r = rust_side(&kg, &listed).await;
        r["listar"] = json!(listed);
        r
    };
    let mut diffs = Vec::new();
    for key in [
        "listar",
        "obter",
        "secoes",
        "itens",
        "toon",
        "diff",
        "specs",
        "spec_reqs",
        "spec_listar",
    ] {
        diff(&py[key], &rs[key], key, &[], &mut diffs);
    }
    diff(&py["visao"], &rs["visao"], "visao", &[], &mut diffs);
    diff(
        &py["conflitos"],
        &rs["conflitos"],
        "conflitos",
        &[],
        &mut diffs,
    );
    diff(
        &py["conformidade"],
        &rs["conformidade"],
        "conformidade",
        &[],
        &mut diffs,
    );
    // Impact entities are ordered by graph id; translate legacy ids before
    // sorting because translated prefixes change their lexical order.
    for (i, p) in py["impacto"].as_object().unwrap() {
        let r = &rs["impacto"][i];
        let (mut p, mut r) = (p.clone(), r.clone());
        if let Some(entities) = p["entidades"].as_array_mut() {
            for entity in entities.iter_mut() {
                if let Some(id) = entity["id"].as_str() {
                    entity["id"] = json!(kg_legacy::node_id(id));
                }
                if let Some(kind) = entity["tipo"].as_str() {
                    let id = kg_legacy::node_id(&format!("{kind}:x"));
                    entity["tipo"] = json!(id.split_once(':').map_or(kind, |(prefix, _)| prefix));
                }
                if let Some(path) = entity["caminho"].as_array_mut() {
                    for step in path {
                        if let Some(s) = step.as_str() {
                            const RELATIONS: &[(&str, &str)] = &[
                                ("depende-de", "depends-on"),
                                ("chama", "calls"),
                                ("publica", "publishes"),
                                ("consome", "consumes"),
                                ("persiste-em", "persists-to"),
                                ("implementa", "implements"),
                                ("aplica-regra", "applies-rule"),
                                ("documentado-em", "documented-in"),
                                ("parte-de", "part-of"),
                                ("expoe", "exposes"),
                                ("decidido-por", "decided-by"),
                                ("substitui", "replaces"),
                                ("relacionado-a", "related-to"),
                            ];
                            *step = json!(RELATIONS.iter().find(|(pt, _)| *pt == s).map_or_else(
                                || kg_legacy::node_id(s),
                                |(_, en)| (*en).to_string()
                            ));
                        }
                    }
                }
            }
        }
        if let Some(gaps) = p["lacunas"].as_array_mut() {
            for gap in gaps {
                if let Some(id) = gap["item"].as_str() {
                    gap["item"] = json!(kg_legacy::node_id(id));
                }
            }
        }
        for value in [&mut p, &mut r] {
            if let Some(entities) = value["entidades"].as_array_mut() {
                entities.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
            }
        }
        diff(&p, &r, &format!("impacto.{i}"), &[], &mut diffs);
    }
    // The independently generated report timestamp depends on wall-clock time.
    diff(&py["drift"], &rs["drift"], "drift", &["em"], &mut diffs);
    eprintln!(
        "{project}: {} changes compared, {} differences",
        listed.len(),
        diffs.len()
    );
    Some(diffs)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn real_changes_read_the_same_in_python_and_rust() {
    let mut all = Vec::new();
    for project in ["adgenda-ai", "enginex", "crm", "kg"] {
        if let Some(d) = project_diffs(project).await {
            all.extend(d.into_iter().map(|x| format!("[{project}] {x}")));
        }
    }
    assert!(
        all.is_empty(),
        "{} differences:\n{}",
        all.len(),
        all.join("\n")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn real_kg_change_reads_the_same_in_python_and_rust() {
    if let Some(differences) = project_diffs("kg").await {
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}
