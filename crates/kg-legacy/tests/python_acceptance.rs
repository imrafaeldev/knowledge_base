//! After edits made by the Rust engine, the export must be accepted by the Python reference:
//! `kg.py validar` passes and the Python readers (`buscar`, `mostrar`, `tarefa dossie`) see the
//! Rust-written items under their legacy ids.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::*;
use kg_core::ops::{NewEdge, NewNode, NodePatch};
use kg_core::sources::parse_short;
use kg_core::{ReviewResult, tasks::Synthesis};
use kg_engine::{Kg, WriteMeta};
use serde_json::{Value, json};

fn python(root: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new("python3")
        .arg(repo_root().join("scripts/kg.py"))
        .args(args)
        .env("KG_REPO", root)
        .env("KG_RAIZ", root)
        .env("KG_PROJETO", "fx")
        .env("KG_AGENTE", "teste")
        .env("KG_SESSAO", "s-teste")
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("cfg"))
        .env("XDG_DATA_HOME", root.join("share"))
        .output()
        .expect("python3 is required for the acceptance test");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), text)
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("not JSON ({e}): {text}"))
}

fn meta(task: Option<&str>) -> WriteMeta {
    WriteMeta {
        by: Some("rust".into()),
        session: Some("s-rust".into()),
        task: task.map(str::to_string),
        note: Some("edited by the Rust engine".into()),
        secret_confirmed: false,
    }
}

fn node(kind: &str, title: &str) -> NewNode {
    NewNode {
        kind: kind.into(),
        title: title.into(),
        summary: format!("Resumo de {title}."),
        sources: vec![parse_short("conversation:rust-edit").unwrap()],
        domain: Some("nucleo".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn export_after_rust_edits_is_accepted_by_python() {
    let work = tempfile::tempdir().unwrap();
    let copy = work.path().join("in/fx");
    copy_tree(&fixture_dir(), &copy);
    let store = open_store(work.path()).await;
    kg_legacy::import(
        store.as_ref(),
        "fx",
        kg_legacy::translate_dir(&copy).unwrap(),
        false,
    )
    .await
    .unwrap();
    let kg = Kg::new(store.clone());
    let task = meta(Some("t-rust"));
    let plain = meta(None);

    // create, update, link, merge, revalidate, retype, measure, task, canvas
    let gateway = kg
        .add_node("fx", node("module", "Gateway novo"), &task)
        .await
        .unwrap();
    let duplicate = kg
        .add_node("fx", node("module", "Gateway duplicado"), &task)
        .await
        .unwrap();
    kg.link(
        "fx",
        NewEdge {
            from: gateway.id.clone(),
            kind: "depends-on".into(),
            to: "service:servico-exemplo".into(),
            description: "novo módulo depende do serviço".into(),
            ..Default::default()
        },
        &task,
    )
    .await
    .unwrap();
    kg.link(
        "fx",
        NewEdge {
            from: duplicate.id.clone(),
            kind: "part-of".into(),
            to: "concept:conceito-exemplo".into(),
            description: "duplicata ligada".into(),
            ..Default::default()
        },
        &task,
    )
    .await
    .unwrap();
    kg.update_node(
        "fx",
        "concept:conceito-exemplo",
        NodePatch {
            summary: Some("Resumo atualizado pelo Rust.".into()),
            tags: vec!["editado-no-rust".into()],
            aliases: vec!["apelido-novo".into()],
            ..Default::default()
        },
        &plain,
    )
    .await
    .unwrap();
    kg.merge("fx", &gateway.id, &duplicate.id, &plain)
        .await
        .unwrap();
    kg.revalidate(
        "fx",
        "service:servico-exemplo",
        ReviewResult::Changed,
        &plain,
    )
    .await
    .unwrap();
    kg.retype(
        "fx",
        "service:servico-exemplo|persists-to|module:modulo-exemplo",
        "implements",
        &plain,
    )
    .await
    .unwrap();
    kg.measure(
        "fx",
        serde_json::from_value(json!({
            "node": "flow:fluxo-exemplo", "metric": "duracao", "value": 2.5, "at": "2026-12-01",
            "environment": "ci", "source": "conversation:rust-edit"
        }))
        .unwrap(),
        &plain,
    )
    .await
    .unwrap();
    kg.canvas_create(
        "fx",
        &json!({"titulo": "Canvas do Rust", "nos": ["concept:conceito-exemplo", gateway.id],
                "blocos": [{"id": "a", "tipo": "markdown", "texto": "Escrito pelo Rust."}]}),
        None,
        &plain,
        false,
    )
    .await
    .unwrap();
    kg.task_close(
        "fx",
        "t-rust",
        vec![Synthesis {
            kind: "concept".into(),
            title: "Síntese do t-rust".into(),
            summary: "O que a tarefa produziu.".into(),
            domain: Some("nucleo".into()),
            sources: vec![parse_short("conversation:rust-edit").unwrap()],
            ..Default::default()
        }],
        vec![],
        &plain,
        false,
    )
    .await
    .unwrap();

    let out = work.path().join("out");
    let exported = out.join("data/fx");
    let report = kg_legacy::export(store.as_ref(), "fx", &exported)
        .await
        .unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    // Python also reads the canvas, spec and Change documents; keep its own caches out of the way
    if let Ok(keep) = std::env::var("KG_KEEP_EXPORT") {
        copy_tree(&out, Path::new(&keep));
    }
    let (ok, text) = python(&out, &["validar"]);
    assert!(
        ok && text.contains("Grafo válido") && !text.contains("ERRO"),
        "{text}"
    );

    // canvases: the one the Rust engine wrote cites legacy ids once exported
    let (ok, text) = python(&out, &["canvas", "validar"]);
    assert!(ok && !text.contains("ERRO"), "{text}");
    let canvas: Value = serde_json::from_str(
        &fs::read_to_string(exported.join("canvas/canvas-do-rust.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        canvas["nos"],
        json!(["conceito:conceito-exemplo", "modulo:gateway-novo"])
    );
    assert!(canvas["impressoes"]["modulo:gateway-novo"].is_string());

    // reads: the Rust-written items answer to their legacy ids
    let (ok, text) = python(&out, &["buscar", "Gateway", "--json"]);
    assert!(ok, "{text}");
    let hits = json_of(&text);
    let ids: Vec<&str> = hits["resultados"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|h| h["id"].as_str())
        .collect();
    assert!(ids.contains(&"modulo:gateway-novo"), "{ids:?}");
    let (ok, text) = python(&out, &["mostrar", "modulo:gateway-novo", "--json"]);
    assert!(ok, "{text}");
    let shown = json_of(&text);
    assert_eq!(shown["tipo"], "modulo");
    assert_eq!(shown["origem"]["criadoPor"], "rust");
    let (ok, text) = python(&out, &["mostrar", "conceito:conceito-exemplo", "--json"]);
    assert!(ok, "{text}");
    assert_eq!(json_of(&text)["resumo"], "Resumo atualizado pelo Rust.");
    let (ok, text) = python(&out, &["tarefa", "dossie", "t-rust", "--json"]);
    assert!(ok, "{text}");
    let dossier = json_of(&text);
    assert_eq!(dossier["tarefa"], "t-rust");
    assert_eq!(dossier["registro"]["estado"], "encerrada");
    let raw: Value =
        serde_json::from_str(&fs::read_to_string(exported.join("graph.json")).unwrap()).unwrap();
    assert!(raw["nos"].as_array().unwrap().iter().all(|n| {
        let id = n["id"].as_str().unwrap();
        let kind = n["tipo"].as_str().unwrap();
        id.starts_with(&format!("{kind}:"))
            && !["service", "module", "concept", "decision"].contains(&kind)
    }));
    let (ok, text) = python(&out, &["medicoes", "duracao", "--json"]);
    assert!(ok, "{text}");
    assert!(text.contains("2.5"), "{text}");
}
