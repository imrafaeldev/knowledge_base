//! Differential test of the canvas DSL validator: the legacy Python (`canvas_dsl.py` and its extensions)
//! and `kg_core::canvas_dsl::validate` must decide the same thing for every document of the corpus.
//!
//! The corpus (`tests/fixtures/dsl_corpus.jsonl`) was recorded from the calls the Python canvas test suite
//! makes to `validar_documento`, plus mutations of the valid ones. The expected outcome is always computed
//! by the real Python (`tests/support/dsl_oracle.py`), never stored.
//!
//! Identifiers are English on the Rust side (D1) and Portuguese on the Python side; the comparison goes
//! through the explicit tables below. Texts a person reads (messages, hints) are compared byte for byte.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kg_core::canvas_dsl::{Options, validate};
use serde_json::{Map, Value, json};

/// Python key → Rust key, applied to every warning and to `errors` entries.
const KEYS: &[(&str, &str)] = &[
    ("nivel", "level"),
    ("caminho", "path"),
    ("mensagem", "message"),
    ("dica", "hint"),
    ("codigo", "code"),
    ("descricao", "description"),
];

/// Python warning level → Rust warning level.
const LEVELS: &[(&str, &str)] = &[("qualidade", "quality"), ("editorial", "editorial")];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn translate_warning(w: &Value) -> Value {
    let mut out = Map::new();
    for (k, v) in w.as_object().unwrap() {
        let (_, key) = KEYS
            .iter()
            .find(|(py, _)| py == k)
            .unwrap_or_else(|| panic!("Python warning key without a mapping: {k}"));
        let v = if *key == "level" {
            let level = v.as_str().unwrap();
            let (_, en) = LEVELS
                .iter()
                .find(|(py, _)| *py == level)
                .unwrap_or_else(|| panic!("Python level without a mapping: {level}"));
            json!(en)
        } else {
            v.clone()
        };
        out.insert((*key).to_string(), v);
    }
    Value::Object(out)
}

fn set_of(v: &Value) -> Option<HashSet<String>> {
    match v {
        Value::Null => None,
        Value::Object(m) if m.contains_key("__set__") => Some(
            m["__set__"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect(),
        ),
        Value::Object(m) => Some(m.keys().cloned().collect()),
        Value::Array(a) => Some(a.iter().map(|x| x.as_str().unwrap().to_string()).collect()),
        other => panic!("not a set: {other}"),
    }
}

fn options(opts: &Value) -> Options {
    let mut o = Options {
        nodes: set_of(&opts["nos_existentes"]),
        relation_types: opts["tipos_relacao"]
            .as_array()
            .map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect()),
        canvas_id: opts["canvas_id"].as_str().map(str::to_string),
        metrics: set_of(&opts["metricas"]),
        domains: set_of(&opts["dominios"]),
        allow_system: opts["permitir_sistema"].as_bool().unwrap_or(false),
        strict: opts["estrito"].as_bool().unwrap_or(false),
        ..Options::default()
    };
    if let Some(m) = opts["canvases"].as_object() {
        o.canvases = Some(
            m.iter()
                .map(|(id, sections)| (id.clone(), set_of(sections).unwrap_or_default()))
                .collect(),
        );
    }
    if let Some(m) = opts["canvases_info"].as_object() {
        o.trail_canvases = m
            .iter()
            .filter(|(_, info)| info["trilha"].as_bool().unwrap_or(false))
            .map(|(id, _)| id.clone())
            .collect();
    }
    if let Some(m) = opts["nos_info"].as_object() {
        o.obsolete_nodes = m
            .iter()
            .filter(|(_, n)| n["ciclo"]["status"] == "obsoleto")
            .map(|(id, _)| id.clone())
            .collect();
    }
    if let Some(m) = opts["titulos_nos"].as_object() {
        o.node_titles = m
            .iter()
            .map(|(id, t)| (id.clone(), t.as_str().unwrap().to_string()))
            .collect::<HashMap<_, _>>();
    }
    o
}

fn rust_outcome(doc: &Value, opts: &Value) -> Value {
    match validate(doc, &options(opts)) {
        Ok(warnings) => json!({"ok": true, "warnings": warnings}),
        Err(e) => {
            let mut err = Map::new();
            err.insert("code".into(), json!(e.code));
            err.insert("message".into(), json!(e.message));
            err.insert("path".into(), json!(e.path.clone().unwrap_or_default()));
            err.insert("hint".into(), json!(e.hint.clone().unwrap_or_default()));
            if let Some(list) = e.errors {
                err.insert("errors".into(), Value::Array(*list));
            }
            json!({"ok": false, "error": err})
        }
    }
}

fn python_outcome(raw: &Value) -> Value {
    if raw["ok"] == true {
        let warnings: Vec<Value> = raw["avisos"]
            .as_array()
            .unwrap()
            .iter()
            .map(translate_warning)
            .collect();
        return json!({"ok": true, "warnings": warnings});
    }
    let e = &raw["erro"];
    let mut err = Map::new();
    err.insert("code".into(), e["codigo"].clone());
    err.insert("message".into(), e["mensagem"].clone());
    err.insert("path".into(), e["caminho"].clone());
    err.insert("hint".into(), e["dica"].clone());
    if let Some(list) = e["erros"].as_array() {
        err.insert(
            "errors".into(),
            Value::Array(list.iter().map(translate_warning).collect()),
        );
    }
    json!({"ok": false, "error": err})
}

fn oracle(cases: &[Value]) -> Option<Vec<Value>> {
    let root = repo();
    let script = root.join("crates/kg-core/tests/support/dsl_oracle.py");
    let mut child = Command::new("python3")
        .arg(&script)
        .env("PYTHONPATH", root.join("scripts"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .ok()?;
    let input: String = cases.iter().map(|c| format!("{c}\n")).collect();
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()).unwrap());
    let out = child.wait_with_output().ok()?;
    writer.join().unwrap();
    assert!(out.status.success(), "the Python oracle failed");
    Some(
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect(),
    )
}

fn fixtures() -> Vec<Value> {
    let path = repo().join("crates/kg-core/tests/fixtures/dsl_corpus.jsonl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn validator_decides_like_the_python_for_the_whole_corpus() {
    let cases = fixtures();
    assert!(cases.len() > 100, "corpus too small: {}", cases.len());
    let Some(expected) = oracle(&cases) else {
        panic!("python3 is required for the differential test");
    };
    let mut diffs = Vec::new();
    for (i, (case, py)) in cases.iter().zip(&expected).enumerate() {
        let want = python_outcome(py);
        let got = rust_outcome(&case["doc"], &case["opts"]);
        if want != got {
            diffs.push(format!("#{i}\n  python: {want}\n  rust:   {got}"));
        }
    }
    assert!(
        diffs.is_empty(),
        "{} of {} documents diverge:\n{}",
        diffs.len(),
        cases.len(),
        diffs
            .iter()
            .take(
                std::env::var("KG_PARITY_ALL")
                    .map(|_| usize::MAX)
                    .unwrap_or(40)
            )
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
