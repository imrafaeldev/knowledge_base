use super::*;
use kg_core::sources::parse_short;

async fn kg() -> (Kg, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    kg.create_project("demo", Some(dir.path().to_str().unwrap()), None)
        .await
        .unwrap();
    (kg, dir)
}

fn node(kind: &str, title: &str, summary: &str) -> NewNode {
    NewNode {
        kind: kind.into(),
        title: title.into(),
        summary: summary.into(),
        sources: vec![parse_short("conversation:test").unwrap()],
        ..Default::default()
    }
}

fn meta() -> WriteMeta {
    WriteMeta {
        by: Some("tester".into()),
        session: Some("s-1".into()),
        task: Some("first-task".into()),
        note: None,
        secret_confirmed: false,
    }
}

/// Batch creation of a node nothing links to.
fn isolated(node: NewNode) -> BatchOperation {
    BatchOperation {
        isolated_allowed: Some("test".into()),
        ..Operation::CreateNode {
            reference: None,
            node,
        }
        .into()
    }
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=KG tests",
            "-c",
            "user.email=kg-tests@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[tokio::test]
async fn write_flow_and_queries() {
    let (kg, _dir) = kg().await;
    let a = kg
        .add_node(
            "demo",
            node("module", "Payment gateway", "Routes payments to providers"),
            &meta(),
        )
        .await
        .unwrap();
    assert!(a.tags.contains(&"task-first-task".to_string()));
    let b = kg
        .add_node(
            "demo",
            node("concept", "Ledger", "Double-entry record of balances"),
            &meta(),
        )
        .await
        .unwrap();
    kg.link(
        "demo",
        NewEdge {
            from: a.id.clone(),
            kind: "depends-on".into(),
            to: b.id.clone(),
            description: "posts entries".into(),
            ..Default::default()
        },
        &meta(),
    )
    .await
    .unwrap();
    let (g, rev) = kg.graph("demo").await.unwrap();
    assert_eq!((g.nodes.len(), g.edges.len(), rev), (2, 1, 3));
    assert!(g.tasks.contains_key("first-task"));
    assert_eq!(kg.journal("demo", 10).await.unwrap().len(), 3);

    let hits = kg
        .search("demo", "payment", &SearchOptions::default())
        .await
        .unwrap();
    assert_eq!(hits[0].id, a.id);
    let n = kg.neighbors("demo", &a.id, 1).await.unwrap();
    assert_eq!((n.nodes.len(), n.edges.len()), (1, 1));

    let up = kg
        .update_node(
            "demo",
            &b.id,
            NodePatch {
                summary: Some("Balances".into()),
                ..Default::default()
            },
            &meta(),
        )
        .await
        .unwrap();
    assert_eq!(up.propagated.len(), 2);
    let pending = kg.pending("demo").await.unwrap();
    assert!(
        pending
            .iter()
            .any(|p| p.id == a.id && p.status == Status::Suspect)
    );
    let ctx = kg
        .context("demo", "payment ledger zzz", &[], 3000)
        .await
        .unwrap();
    assert_eq!(ctx["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(ctx["gaps"]["terms"], json!(["zzz"]));
    let stats = kg.stats("demo").await.unwrap();
    assert_eq!(stats.by_status.get("suspect"), Some(&1));
    kg.nothing_to_record("demo", "only a typo", Some("tester".into()), None, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn maintenance_confirms_committed_sources_only_when_the_hash_matches() {
    let (kg, dir) = kg().await;
    git(dir.path(), &["init", "-q"]);
    let source_path = dir.path().join("src.rs");
    std::fs::write(&source_path, "fn value() {}\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);

    std::fs::write(&source_path, "fn value() { 1 }\n").unwrap();
    let mut committed_node = node(
        "concept",
        "Committed source",
        "A source that will be committed.",
    );
    committed_node.sources = vec![parse_short("code:workspace:src.rs").unwrap()];
    let committed_node = kg.add_node("demo", committed_node, &meta()).await.unwrap();
    assert!(
        kg.graph("demo")
            .await
            .unwrap()
            .0
            .nodes
            .iter()
            .find(|n| n.id == committed_node.id)
            .unwrap()
            .sources[0]
            .uncommitted
    );

    git(dir.path(), &["add", "src.rs"]);
    git(dir.path(), &["commit", "-qm", "commit unchanged source"]);
    let committed_head = git(dir.path(), &["rev-parse", "HEAD"]);
    let report = kg.maintenance("demo", None, false).await.unwrap();
    assert_eq!(
        report["sourcesCommitted"][0],
        json!({
            "id": committed_node.id,
            "source": "workspace:src.rs",
            "commit": committed_head
        })
    );
    let stored = kg.graph("demo").await.unwrap().0;
    let stored = stored
        .nodes
        .iter()
        .find(|n| n.id == committed_node.id)
        .unwrap();
    assert!(!stored.sources[0].uncommitted);
    assert_eq!(
        stored.sources[0].commit.as_deref(),
        Some(committed_head.as_str())
    );

    let changed_path = dir.path().join("changed.rs");
    std::fs::write(&changed_path, "fn changed() {}\n").unwrap();
    git(dir.path(), &["add", "changed.rs"]);
    git(dir.path(), &["commit", "-qm", "add changed source"]);
    std::fs::write(&changed_path, "fn changed() { 1 }\n").unwrap();
    let mut changed_node = node(
        "concept",
        "Changed source",
        "A source changed after recording.",
    );
    changed_node.sources = vec![parse_short("code:workspace:changed.rs").unwrap()];
    let changed_node = kg.add_node("demo", changed_node, &meta()).await.unwrap();
    std::fs::write(&changed_path, "fn changed() { 2 }\n").unwrap();
    git(dir.path(), &["add", "changed.rs"]);
    git(dir.path(), &["commit", "-qm", "change recorded source"]);

    let report = kg.maintenance("demo", None, false).await.unwrap();
    assert!(report["sourcesCommitted"].as_array().unwrap().is_empty());
    assert!(
        report["suspect"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == &changed_node.id)
    );
    let stored = kg.graph("demo").await.unwrap().0;
    let stored = stored
        .nodes
        .iter()
        .find(|n| n.id == changed_node.id)
        .unwrap();
    assert!(stored.sources[0].uncommitted);
}

#[tokio::test]
async fn writes_return_transient_warnings_for_uncommitted_and_ignored_sources() {
    let (kg, dir) = kg().await;
    git(dir.path(), &["init", "-q"]);
    let tracked = dir.path().join("src.rs");
    std::fs::write(&tracked, "fn value() {}\n").unwrap();
    std::fs::write(dir.path().join(".gitignore"), "generated/\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);

    std::fs::write(&tracked, "fn value() { 1 }\n").unwrap();
    let mut input = node("concept", "Wallet source", "Source warning fixture.");
    input.sources = vec![parse_short("code:workspace:src.rs").unwrap()];
    let created = kg
        .add_node_with_report("demo", input, &meta())
        .await
        .unwrap();
    assert!(created.warnings[0].starts_with("source in uncommitted code: workspace:src.rs"));
    assert!(
        serde_json::to_value(&created.node)
            .unwrap()
            .get("warnings")
            .is_none()
    );

    let updated = kg
        .update_node(
            "demo",
            &created.node.id,
            NodePatch {
                summary: Some("Updated source warning fixture.".into()),
                ..Default::default()
            },
            &meta(),
        )
        .await
        .unwrap();
    assert!(updated.warnings[0].starts_with("source in uncommitted code: workspace:src.rs"));

    let peer = kg
        .add_node(
            "demo",
            node("concept", "Peer endpoint", "Separate endpoint concept."),
            &meta(),
        )
        .await
        .unwrap();
    let mut edge = NewEdge {
        from: created.node.id.clone(),
        kind: "related-to".into(),
        to: peer.id,
        description: "shares source evidence".into(),
        ..Default::default()
    };
    edge.sources = vec![parse_short("code:workspace:src.rs").unwrap()];
    let linked = kg.link("demo", edge, &meta()).await.unwrap();
    assert!(linked.warnings[0].starts_with("source in uncommitted code: workspace:src.rs"));

    let revalidated = kg
        .revalidate("demo", &created.node.id, ReviewResult::Unchanged, &meta())
        .await
        .unwrap();
    assert!(
        revalidated
            .warnings
            .iter()
            .any(|warning| warning.starts_with("source in uncommitted code: workspace:src.rs"))
    );

    let ignored_path = dir.path().join("generated/mock.rs");
    std::fs::create_dir_all(ignored_path.parent().unwrap()).unwrap();
    std::fs::write(&ignored_path, "fn mock() {}\n").unwrap();
    let mut ignored_input = node(
        "concept",
        "Ignored source",
        "Ignored source warning fixture.",
    );
    ignored_input.sources = vec![parse_short("code:workspace:generated/mock.rs").unwrap()];
    let ignored = kg
        .add_node_with_report("demo", ignored_input, &meta())
        .await
        .unwrap();
    assert!(ignored.warnings[0].starts_with("source ignored by git: workspace:generated/mock.rs"));

    let mut batch_input = node("concept", "Batch source", "Batch warning fixture.");
    batch_input.sources = vec![parse_short("code:workspace:src.rs").unwrap()];
    let batch = kg
        .record("demo", vec![isolated(batch_input)], &meta(), false)
        .await
        .unwrap();
    assert!(
        batch
            .warnings
            .iter()
            .any(|warning| { warning.starts_with("source in uncommitted code: workspace:src.rs") })
    );
}

#[tokio::test]
async fn duplicate_warning_matches_python_model_notice() {
    use std::{path::Path, process::Command};

    let fixture = serde_json::json!({
        "existing": {
            "id": "concept:payment-limits",
            "tipo": "concept",
            "titulo": "Payment limits",
            "resumo": "withdrawal limits for each account"
        },
        "candidate": {
            "id": "concept:payment-policy-warning",
            "tipo": "concept",
            "titulo": "Payment limits",
            "resumo": "corporate budgets annual expenses fiscal planning"
        }
    });
    let script = r#"
import json, re, sys
from kglib import modelo
f = json.loads(sys.argv[1])
graph = {"nos": [{**f["existing"], "ciclo": {"status": "ativo"}}], "arestas": []}
notice = modelo.aviso_duplicatas(modelo.verificar_duplicatas(graph, f["candidate"]))
notice = notice.replace("possível duplicata:", "possible duplicate:")
notice = notice.replace(
    " — confira com kg_mostrar; se for o mesmo fato, funda com kg_fundir; se não, registre com kg_atualizar_no/distinto_de",
    " — inspect with kg_show; if it is the same fact, merge it with kg_merge; otherwise record it with kg_update_node/distinctFrom"
)
notice = re.sub(r"\(([0-9]+(?:\.[0-9]+)?)\)", lambda m: f"({float(m[1]):.3f})", notice)
print(json.dumps(notice))
"#;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap();
    let output = Command::new("python3")
        .arg("-c")
        .arg(script)
        .arg(fixture.to_string())
        .env("PYTHONPATH", root.join("scripts"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Python reference failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected: String = serde_json::from_slice(&output.stdout).unwrap();

    let (kg, _) = kg().await;
    let mut existing = node(
        "concept",
        "Payment limits",
        "withdrawal limits for each account",
    );
    existing.id = Some(fixture["existing"]["id"].as_str().unwrap().into());
    kg.add_node("demo", existing, &meta()).await.unwrap();

    let mut candidate = node(
        "concept",
        fixture["candidate"]["titulo"].as_str().unwrap(),
        fixture["candidate"]["resumo"].as_str().unwrap(),
    );
    candidate.id = Some(fixture["candidate"]["id"].as_str().unwrap().into());
    let outcome = kg
        .record("demo", vec![isolated(candidate)], &meta(), false)
        .await
        .unwrap();
    assert_eq!(outcome.warnings, vec![expected]);
}

#[tokio::test]
async fn relation_suggestions_are_returned_but_not_persisted() {
    let (kg, _dir) = kg().await;
    let service = kg
        .add_node(
            "demo",
            node("service", "Wallet", "Routes withdrawals"),
            &meta(),
        )
        .await
        .unwrap();
    let table = kg
        .add_node(
            "demo",
            node("table", "Ledger", "Stores account balances"),
            &meta(),
        )
        .await
        .unwrap();
    let outcome = kg
        .link(
            "demo",
            NewEdge {
                from: service.id.clone(),
                kind: "related-to".into(),
                to: table.id.clone(),
                description: "the service writes the balance".into(),
                ..Default::default()
            },
            &meta(),
        )
        .await
        .unwrap();
    assert_eq!(outcome.type_suggestions[0].kind, "persists-to");
    assert!(outcome.warning.as_deref().unwrap().contains("persists-to"));

    let details = kg.node_details("demo", &service.id).await.unwrap();
    assert_eq!(details["relations"][0]["suggestedType"], "persists-to");
    let neighbors = kg.neighbors("demo", &service.id, 1).await.unwrap();
    let edge = serde_json::to_value(&neighbors.edges[0]).unwrap();
    assert_eq!(edge["suggestedType"], "persists-to");

    let graph = kg.graph("demo").await.unwrap().0;
    assert!(graph.edges[0].extra.is_empty());
}

#[tokio::test]
async fn record_is_atomic_and_reports_every_error() {
    let (kg, _dir) = kg().await;
    let ops: Vec<Operation> = serde_json::from_value(json!([
        {"op": "create_node", "ref": "$a", "type": "module", "title": "A", "summary": "a", "sources": [{"kind": "conversation", "reference": "x"}]},
        {"op": "create_node", "type": "bogus", "title": "B", "summary": "b", "sources": [{"kind": "conversation", "reference": "x"}]},
        {"op": "link", "from": "$a", "type": "calls", "to": "module:missing", "description": "d"}
    ]))
    .unwrap();
    let err = kg.record("demo", ops, &meta(), false).await.unwrap_err();
    let paths: Vec<_> = err.errors.iter().map(|e| e.path.clone().unwrap()).collect();
    assert_eq!(
        paths,
        vec!["operations[1].type", "operations[2].to", "operations[0]"]
    );
    assert_eq!(err.errors[2].code, "NO_ILHADO");
    assert_eq!(kg.graph("demo").await.unwrap().0.nodes.len(), 0);

    let ops: Vec<Operation> = serde_json::from_value(json!([
        {"op": "create_node", "ref": "a", "type": "module", "title": "A", "summary": "a", "sources": [{"kind": "conversation", "reference": "x"}]},
        {"op": "create_node", "ref": "b", "type": "module", "title": "B", "summary": "b", "sources": [{"kind": "conversation", "reference": "x"}]},
        {"op": "link", "from": "$a", "type": "calls", "to": "$b", "description": "d"},
        {"op": "revalidate", "id": "$a", "result": "unchanged"}
    ]))
    .unwrap();
    let sim = kg.record("demo", ops.clone(), &meta(), true).await.unwrap();
    assert!(sim.simulated);
    assert_eq!(kg.graph("demo").await.unwrap().0.nodes.len(), 0);
    let out = kg.record("demo", ops, &meta(), false).await.unwrap();
    assert_eq!(
        out.created,
        vec!["module:a", "module:b", "module:a|calls|module:b"]
    );
    assert_eq!(out.refs.get("a").map(String::as_str), Some("module:a"));
    assert_eq!(kg.graph("demo").await.unwrap().1, 1);
}

fn batch(ops: Value) -> Vec<BatchOperation> {
    serde_json::from_value(ops).unwrap()
}

#[tokio::test]
async fn batch_refuses_isolated_nodes_bad_refs_and_oversize() {
    let (kg, _dir) = kg().await;
    let src = json!([{"kind": "conversation", "reference": "x"}]);
    let create = |reference: &str, title: &str| json!({"op": "create_node", "ref": reference, "type": "module", "title": title, "summary": title, "sources": src});
    let codes = |e: BatchErrors| -> Vec<(String, String)> {
        e.errors
            .into_iter()
            .map(|e| (e.code, e.path.unwrap_or_default()))
            .collect()
    };
    let reject = |ops: Value| {
        let kg = kg.clone();
        async move {
            let err = kg.record("demo", batch(ops), &meta(), false).await;
            let (graph, revision) = kg.graph("demo").await.unwrap();
            assert_eq!((graph.nodes.len(), revision), (0, 0), "nothing is written");
            err.unwrap_err()
        }
    };

    let err = reject(json!([])).await;
    assert_eq!(codes(err), [("INVALID".into(), "operations".into())]);
    let many: Vec<Value> = (0..=MAX_OPERATIONS)
        .map(|i| create(&format!("$n{i}"), &format!("Node {i}")))
        .collect();
    let err = reject(json!(many)).await;
    assert_eq!(codes(err), [("INVALID".into(), "operations".into())]);

    let err = reject(json!([
        create("$a", "Alpha"),
        create("$a", "Beta"),
        create("$not ok", "Gamma"),
        {"op": "create_node", "ref": "$d", "type": "bogus", "title": "D", "summary": "d", "sources": src},
        {"op": "link", "from": "$a", "type": "calls", "to": "$d", "description": "d"},
        {"op": "link", "from": "$a", "type": "calls", "to": "$never", "description": "d"},
    ]))
    .await;
    assert_eq!(err.errors[3].extra.as_ref().unwrap()["consequence"], true);
    assert!(err.errors[4].extra.is_none());
    let invalid = || "LOTE_REFERENCIA_INVALIDA".to_string();
    assert_eq!(
        codes(err),
        [
            (invalid(), "operations[1].ref".into()),
            (invalid(), "operations[2].ref".into()),
            ("INVALID".into(), "operations[3].type".into()),
            (invalid(), "operations[4].to".into()),
            (invalid(), "operations[5].to".into()),
            ("NO_ILHADO".into(), "operations[0]".into()),
        ]
    );

    // a reason lets it through and goes to the history
    let mut alone = create("$a", "Alpha");
    alone["isolatedAllowed"] = json!("starting point");
    let out = kg
        .record("demo", batch(json!([alone])), &meta(), false)
        .await
        .unwrap();
    let node = kg.node("demo", &out.created[0]).await.unwrap();
    assert_eq!(
        node.cycle.history[0].note.as_deref(),
        Some("isolated allowed: starting point")
    );
    // an edge to an existing node counts
    kg.record(
        "demo",
        batch(json!([create("$b", "Beta"), {"op": "link", "from": "$b", "type": "calls", "to": "module:alpha", "description": "d"}])),
        &meta(),
        false,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn batch_confirms_secrets_one_operation_at_a_time() {
    let (kg, _dir) = kg().await;
    let secret = |title: &str, confirmed: bool| {
        json!({"op": "create_node", "type": "service", "title": title, "summary": title,
               "details": "password = confirmed-secret-value-123", "isolatedAllowed": "test", "secretConfirmed": confirmed,
               "sources": [{"kind": "conversation", "reference": "x"}]})
    };
    let mut whole = meta();
    whole.secret_confirmed = true;
    let err = kg
        .record(
            "demo",
            batch(json!([secret("Vault", true), secret("Broker", false)])),
            &whole,
            false,
        )
        .await
        .unwrap_err();
    assert_eq!(err.errors.len(), 1);
    assert_eq!(err.errors[0].code, "SEGREDO_DETECTADO");
    assert!(
        err.errors[0]
            .path
            .as_deref()
            .unwrap()
            .starts_with("operations[1]")
    );
    kg.record(
        "demo",
        batch(json!([secret("Vault", true)])),
        &meta(),
        false,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn updates_join_the_task_once_and_warn_when_it_is_closed() {
    let (kg, _dir) = kg().await;
    let no_task = WriteMeta {
        task: None,
        ..meta()
    };
    let a = kg
        .add_node("demo", node("concept", "Ledger", "Balances"), &no_task)
        .await
        .unwrap();
    let b = kg
        .add_node(
            "demo",
            NewNode {
                tags: vec!["tarefa-first-task".into()],
                ..node("concept", "Wallet", "Holds money")
            },
            &no_task,
        )
        .await
        .unwrap();
    let patch = |summary: &str| NodePatch {
        summary: Some(summary.into()),
        ..Default::default()
    };

    let up = kg
        .update_node("demo", &a.id, patch("Double entry"), &meta())
        .await
        .unwrap();
    assert_eq!(up.node.tags, ["task-first-task"]);
    // legacy spelling already makes the node a member: nothing to add, nothing changed
    let up = kg
        .update_node("demo", &b.id, NodePatch::default(), &meta())
        .await
        .unwrap();
    assert!(!up.changed);
    assert_eq!(up.node.tags, ["tarefa-first-task"]);

    let ops = batch(
        json!([{"op": "update_node", "id": b.id, "summary": "Money", "task": "task-second"}]),
    );
    kg.record("demo", ops, &meta(), false).await.unwrap();
    let (graph, _) = kg.graph("demo").await.unwrap();
    assert!(
        graph
            .node(&b.id)
            .unwrap()
            .tags
            .contains(&"task-second".to_string())
    );
    let ids: Vec<_> = graph.tasks.keys().collect();
    assert_eq!(ids, ["first-task", "second"]);

    kg.task_close("demo", "first-task", vec![], vec![], &no_task, false)
        .await
        .unwrap();
    let up = kg
        .update_node("demo", &a.id, patch("Entries"), &meta())
        .await
        .unwrap();
    assert!(
        up.warnings
            .iter()
            .any(|w| w.starts_with("task first-task is closed (since 20")),
        "{:?}",
        up.warnings
    );
}

#[tokio::test]
async fn maintenance_propagates_new_suspicions_to_dependents() {
    let (kg, dir) = kg().await;
    let file = dir.path().join("a.rs");
    std::fs::write(&file, "fn a() {}\n").unwrap();
    let mut origin = node("module", "Ledger", "Balances");
    origin.sources = vec![parse_short("code:workspace:a.rs").unwrap()];
    let origin = kg.add_node("demo", origin, &meta()).await.unwrap().id;
    let dependent = kg
        .add_node("demo", node("module", "Wallet", "Holds money"), &meta())
        .await
        .unwrap()
        .id;
    let edge = kg
        .link(
            "demo",
            NewEdge {
                from: dependent.clone(),
                kind: "depends-on".into(),
                to: origin.clone(),
                description: "posts entries".into(),
                ..Default::default()
            },
            &meta(),
        )
        .await
        .unwrap()
        .edge
        .id;

    std::fs::write(&file, "fn a() { 1 }\n").unwrap();
    let report = kg.maintenance("demo", None, false).await.unwrap();
    assert_eq!(report["suspect"], json!([origin]));
    assert_eq!(
        report["propagated"],
        json!([{"id": edge, "dependency": origin}, {"id": dependent, "dependency": origin}])
    );
    let first = kg.graph("demo").await.unwrap();
    let cycle = &first.0.node(&dependent).unwrap().cycle;
    assert_eq!(cycle.status, Status::Suspect);
    assert_eq!(
        cycle.suspect_by[0].cause,
        kg_core::SuspicionCause::SourceChanged
    );

    // the same divergence again is reported, but changes nothing
    let report = kg.maintenance("demo", None, false).await.unwrap();
    assert_eq!(report["suspect"], json!([origin]));
    assert_eq!(report["propagated"], json!([]));
    assert_eq!(kg.graph("demo").await.unwrap().1, first.1);

    // confirming the origin withdraws what it caused
    kg.revalidate("demo", &origin, ReviewResult::Unchanged, &meta())
        .await
        .unwrap();
    let (graph, _) = kg.graph("demo").await.unwrap();
    assert_eq!(graph.node(&dependent).unwrap().cycle.status, Status::Active);
}

#[tokio::test]
async fn hybrid_search_adds_npmi_matches_and_auto_keeps_complete_lexical_results() {
    let (kg, dir) = kg().await;
    for (title, summary) in [
        (
            "Estorno da retirada",
            "O pagamento estornado devolve o saldo após a recusa.",
        ),
        (
            "Reversal flow one",
            "O reversal registra o estorno do pagamento.",
        ),
        (
            "Reversal flow two",
            "O reversal confirma o estorno após a recusa.",
        ),
        (
            "Reversal flow three",
            "Cada reversal de estorno gera um evento.",
        ),
        (
            "Payment provider",
            "O ledger encaminha os pagamentos ao provedor.",
        ),
    ] {
        kg.add_node("demo", node("concept", title, summary), &meta())
            .await
            .unwrap();
    }
    let (graph, _) = kg.graph("demo").await.unwrap();
    let schema = kg.schema("demo").await.unwrap();
    let options = SearchOptions {
        limit: 20,
        mode: SearchMode::Hybrid,
        ..Default::default()
    };
    let cache = dir.path().join("embeddings.jsonl");
    let report = search::search_with_provider(
        &graph,
        &schema,
        "reversal withdrawal",
        &options,
        time::now(),
        None,
        &cache,
    )
    .await
    .unwrap();
    let estorno = report
        .results
        .iter()
        .find(|hit| hit.title == "Estorno da retirada")
        .unwrap();
    assert_eq!(estorno.reason.as_deref(), Some("semantic"));
    assert!(
        estorno
            .associated_terms
            .iter()
            .any(|term| term == "estorno")
    );

    let filtered = SearchOptions {
        types: vec!["service".into()],
        ..options.clone()
    };
    let report = search::search_with_provider(
        &graph,
        &schema,
        "reversal withdrawal",
        &filtered,
        time::now(),
        None,
        &cache,
    )
    .await
    .unwrap();
    assert!(report.results.is_empty());

    let options = SearchOptions {
        mode: SearchMode::Auto,
        ..options
    };
    let complete = search::search_with_provider(
        &graph,
        &schema,
        "reversal",
        &options,
        time::now(),
        None,
        &cache,
    )
    .await
    .unwrap();
    assert!(complete.results.iter().all(|hit| hit.reason.is_none()));
    assert!(
        !complete
            .results
            .iter()
            .any(|hit| hit.title == "Estorno da retirada")
    );
}
