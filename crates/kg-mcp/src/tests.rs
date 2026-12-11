use super::*;

async fn server() -> (Server, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    kg.create_project("demo", Some(dir.path().to_str().unwrap()), None)
        .await
        .unwrap();
    let cwd = dir.path().join("sub");
    std::fs::create_dir_all(&cwd).unwrap();
    (Server::with_env(kg, cwd, Env::default()), dir)
}

async fn call(s: &Server, name: &str, args: Value) -> (Value, bool) {
    let r = s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}})).await.unwrap();
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    (
        serde_json::from_str(text).unwrap(),
        r["result"]["isError"].as_bool().unwrap(),
    )
}

#[tokio::test]
async fn canvas_read_contract_honors_filters_and_sections() {
    let (s, _dir) = server().await;
    let doc = json!({"versao": 1, "titulo": "Teste", "tags": ["alpha"], "secoes": [
        {"id": "one", "titulo": "Uma", "blocos": [{"id": "a", "tipo": "markdown", "texto": "a"}]},
        {"id": "two", "titulo": "Duas", "blocos": [{"id": "b", "tipo": "markdown", "texto": "b"}]}
    ]});
    let (_, error) = call(
        &s,
        "canvas_create",
        json!({"project": "demo", "by": "ana", "id": "teste", "document": doc}),
    )
    .await;
    assert!(!error);
    let (found, error) = call(
        &s,
        "canvas_list",
        json!({"project": "demo", "tag": ["alpha"]}),
    )
    .await;
    assert!(!error);
    assert_eq!(found.as_array().unwrap().len(), 1);
    let (empty, error) = call(
        &s,
        "canvas_list",
        json!({"project": "demo", "tag": ["missing"]}),
    )
    .await;
    assert!(!error);
    assert_eq!(empty, json!([]));
    let (section, error) = call(
        &s,
        "canvas_get",
        json!({"project": "demo", "id": "teste", "section": "two"}),
    )
    .await;
    assert!(!error, "{section}");
    assert_eq!(section["secoes"].as_array().unwrap().len(), 1);
    assert_eq!(section["secoes"][0]["id"], "two");
}

#[tokio::test]
async fn canvas_generate_and_export_contract() {
    let (s, _dir) = server().await;
    let (generated, error) = call(
        &s,
        "canvas_generate",
        json!({"project": "demo", "generator": "dados",
        "columns": ["Item", "Tempo"], "rows": [["A", 12]], "chart": "barras"}),
    )
    .await;
    assert!(!error, "{generated}");
    assert_eq!(generated["blocos"][0]["tipo"], "tabela");
    let doc = json!({"versao": 1, "titulo": "Teste", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Olá"}]});
    let (_, error) = call(
        &s,
        "canvas_create",
        json!({"project": "demo", "by": "ana", "id": "teste", "document": doc}),
    )
    .await;
    assert!(!error);
    let (export, error) = call(
        &s,
        "canvas_export",
        json!({"project": "demo", "id": "teste", "format": "md", "baseUrl": "https://kg.example"}),
    )
    .await;
    assert!(!error, "{export}");
    assert!(
        export["markdown"]
            .as_str()
            .unwrap()
            .starts_with("# Teste\n")
    );
}

#[tokio::test]
async fn canvas_deep_contract_rejects_a_canvas_that_is_not_an_index() {
    let (s, _dir) = server().await;
    let doc = json!({"versao": 1, "titulo": "Teste", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Olá"}]});
    let (_, error) = call(
        &s,
        "canvas_create",
        json!({"project": "demo", "by": "ana", "id": "teste", "document": doc}),
    )
    .await;
    assert!(!error);
    let (failure, error) = call(&s, "canvas_deep", json!({"project": "demo", "id": "teste"})).await;
    assert!(error);
    assert_eq!(failure["error"]["code"], "DEEP_NAO_E_INDICE", "{failure}");
}

#[tokio::test]
async fn tasks_tools_accept_multiple_projects() {
    let (s, dir) = server().await;
    s.kg.create_project("outro", Some(dir.path().to_str().unwrap()), None)
        .await
        .unwrap();
    for project in ["demo", "outro"] {
        let (result, error) = call(
            &s,
            "kg_add_node",
            json!({"project": project, "by": "ana", "task": "t1",
            "type": "concept", "title": format!("Conceito {project}"), "summary": "Conhecimento.",
            "sources": [{"kind": "conversation", "reference": "teste"}], "noDomain": true}),
        )
        .await;
        assert!(!error, "{result}");
    }
    let (report, error) = call(
        &s,
        "kg_task_report",
        json!({"project": "demo", "projects": ["demo", "outro"], "id": "t1"}),
    )
    .await;
    assert!(!error, "{report}");
    assert_eq!(report["data"]["counts"]["nodes"], 2);
    assert!(
        report["markdown"]
            .as_str()
            .unwrap()
            .starts_with("# Tarefa t1\n")
    );
    let (index, error) = call(
        &s,
        "kg_tasks",
        json!({"project": "demo", "projects": ["demo", "outro"]}),
    )
    .await;
    assert!(!error, "{index}");
    assert_eq!(index[0]["projects"], json!(["demo", "outro"]));
}

#[tokio::test]
async fn protocol_and_tools() {
    let (s, _dir) = server().await;
    let init = s.handle(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).await.unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert!(
        s.handle(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await
            .is_none()
    );
    let list = s
        .handle(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}))
        .await
        .unwrap();
    assert_eq!(
        list["result"]["tools"].as_array().unwrap().len(),
        tools().len()
    );
    let missing = s
        .handle(json!({"jsonrpc": "2.0", "id": 3, "method": "nope"}))
        .await
        .unwrap();
    assert_eq!(missing["error"]["code"], -32601);

    // project resolved from the working directory (inside the project's root)
    let (r, err) = call(&s, "kg_add_node", json!({"type": "concept", "title": "Ledger", "summary": "Balances", "sources": [{"kind": "conversation", "reference": "x"}]})).await;
    assert!(err);
    assert_eq!(r["error"]["code"], "AUTHOR_MISSING");
    let (r, err) = call(&s, "kg_add_node", json!({"by": "claude", "type": "concept", "title": "Ledger", "summary": "Balances", "sources": [{"kind": "conversation", "reference": "x"}]})).await;
    assert!(!err, "{r}");
    assert_eq!(r["id"], "concept:ledger");
    let secret_args = json!({"by": "claude", "type": "service", "title": "Credential vault", "summary": "Stores service credentials",
        "details": "password = confirmed-secret-value-123", "sources": [{"kind": "conversation", "reference": "security-test"}]});
    let (r, err) = call(&s, "kg_add_node", secret_args.clone()).await;
    assert!(err && r["error"]["code"] == "SEGREDO_DETECTADO", "{r}");
    assert!(!r.to_string().contains("confirmed-secret-value-123"));
    let mut confirmed_args = secret_args;
    confirmed_args["secretConfirmed"] = json!(true);
    let (r, err) = call(&s, "kg_add_node", confirmed_args).await;
    assert!(!err && r["id"] == "service:credential-vault", "{r}");
    let (r, _) = call(&s, "kg_record", json!({"by": "claude", "task": "t1", "operations": [
        {"op": "create_node", "ref": "w", "type": "module", "title": "Wallet", "summary": "Holds balances", "sources": [{"kind": "conversation", "reference": "x"}]},
        {"op": "link", "from": "$w", "type": "depends-on", "to": "concept:ledger", "description": "posts entries"}
    ]})).await;
    assert_eq!(r["created"].as_array().unwrap().len(), 2, "{r}");
    let (r, err) = call(
        &s,
        "kg_record",
        json!({"by": "claude", "operations": [{"op": "bogus"}]}),
    )
    .await;
    assert!(err);
    assert_eq!(r["errors"][0]["path"], "operations[0]");
    let (r, _) = call(&s, "kg_context", json!({"query": "wallet balances"})).await;
    assert_eq!(r["nodes"].as_array().unwrap().len(), 2);
    let (r, _) = call(
        &s,
        "kg_revalidate",
        json!({"by": "claude", "id": "concept:ledger", "result": "changed"}),
    )
    .await;
    assert_eq!(r["propagated"].as_array().unwrap().len(), 2, "{r}");
    let (r, _) = call(&s, "kg_pending", json!({})).await;
    assert_eq!(r[0]["status"], "suspect");
    let (r, err) = call(&s, "kg_show", json!({"project": "nope", "id": "x"})).await;
    assert!(err);
    assert_eq!(r["error"]["code"], "NOT_FOUND");
    let (r, _) = call(&s, "kg_projects", json!({})).await;
    assert_eq!(r["default"], "demo");
    assert_eq!(r["defaultExists"], true);
    assert_eq!(r["projects"][0]["revision"], 4);
    assert_eq!(r["projects"][0]["nodes"], 3);
    assert_eq!(r["projects"][0]["edges"], 1);
    assert_eq!(r["projects"][0]["canvases"], 0);
    let (_, err) = call(&s, "kg_nothing_to_record", json!({"reason": "typo only"})).await;
    assert!(!err);
}

#[tokio::test]
async fn show_includes_read_only_core_suggestions() {
    let (s, _dir) = server().await;
    let (created, err) = call(&s, "kg_add_node", json!({
        "by": "claude", "type": "concept", "title": "Withdrawal limits", "summary": "Limits for withdrawals",
        "sources": [{"kind": "conversation", "reference": "alias-suggestions"}]
    })).await;
    assert!(!err, "{created}");
    assert_eq!(created["aliasesSuggested"][0]["alias"], "limites de saque");
    let (updated, err) = call(&s, "kg_update_node", json!({
        "by": "claude", "id": "concept:withdrawal-limits", "summary": "Updated withdrawal policy"
    })).await;
    assert!(!err, "{updated}");
    assert_eq!(
        updated["aliasesSuggested"][0]["reason"],
        "traducao de withdrawal limits"
    );
    let (shown, err) = call(
        &s,
        "kg_show",
        json!({"project": "demo", "id": "concept:withdrawal-limits"}),
    )
    .await;
    assert!(!err, "{shown}");
    assert_eq!(
        shown["aliasesSuggested"][0],
        json!({
            "alias": "limites de saque", "reason": "traducao de withdrawal limits"
        })
    );
    assert!(!shown.as_object().unwrap().contains_key("domainSuggested"));
}

#[tokio::test]
async fn metrics_and_measurements() {
    let (s, _dir) = server().await;
    call(
        &s,
        "kg_add_node",
        json!({"by": "claude", "type": "concept", "title": "Suite", "summary": "Test suite",
        "sources": [{"kind": "conversation", "reference": "x"}]}),
    )
    .await;
    let measure = |extra: Value| {
        let mut o = json!({"by": "claude", "node": "concept:suite", "metric": "duration", "environment": "ci", "source": "conversation:bench"});
        o.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        o
    };
    let first = measure(json!({"value": 30, "at": "2026-11-18"}));
    let (r, err) = call(&s, "kg_measure", first.clone()).await;
    assert!(err && r["error"]["path"] == "metric", "{r}");

    let metric = json!({"action": "add", "id": "duration", "name": "Duration", "unit": "s", "direction": "lower-better"});
    let (r, err) = call(&s, "kg_metrics", metric.clone()).await;
    assert!(!err && r["metrics"][0]["id"] == "duration", "{r}");
    let (r, err) = call(&s, "kg_metrics", metric).await;
    assert!(err && r["error"]["code"] == "CONFLICT", "{r}");
    let (r, err) = call(&s, "kg_metrics", json!({"action": "add", "id": "Bad Id", "name": "x", "unit": "s", "direction": "lower-better"})).await;
    assert!(err && r["error"]["path"] == "metrics[1].id", "{r}");
    let (r, _) = call(&s, "kg_metrics", json!({"action": "list"})).await;
    assert_eq!(r["metrics"].as_array().unwrap().len(), 1);

    let (r, err) = call(&s, "kg_measure", first).await;
    assert!(!err && r["measurement"]["target"] == "concept:suite", "{r}");
    call(
        &s,
        "kg_measure",
        measure(json!({"value": 24, "at": "2026-11-19"})),
    )
    .await;
    let (r, err) = call(&s, "kg_measurements", json!({"metric": "duration"})).await;
    assert!(!err, "{r}");
    let series = &r["series"][0];
    assert_eq!(series["points"].as_array().unwrap().len(), 2);
    assert_eq!(
        (series["last"].as_f64(), series["best"].as_f64()),
        (Some(24.0), Some(24.0))
    );
    assert_eq!(
        (series["change"].as_f64(), series["changePercent"].as_f64()),
        (Some(-6.0), Some(-0.2))
    );
    // history of the node, not a review of it
    let (r, _) = call(&s, "kg_show", json!({"id": "concept:suite"})).await;
    assert_eq!(
        (
            r["cycle"]["reviews"].as_u64(),
            r["measurements"].as_array().unwrap().len()
        ),
        (Some(0), 2)
    );
    let (r, _) = call(&s, "kg_journal", json!({"limit": 1})).await;
    assert_eq!(
        (r[0]["operation"].as_str(), r[0]["id"].as_str()),
        (Some("update"), Some("concept:suite"))
    );
}

#[tokio::test]
async fn curation_tasks_and_documents() {
    let (s, _dir) = server().await;
    let src = json!([{"kind": "conversation", "reference": "x"}]);
    let w = |extra: Value| {
        let mut o = json!({"by": "claude", "project": "demo"});
        o.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        o
    };
    let (r, err) = call(&s, "kg_record", w(json!({"task": "t1", "operations": [
        {"op": "create_node", "ref": "$a", "type": "concept", "title": "Ledger", "summary": "Balances", "sources": src, "isolatedAllowed": "merge target"},
        {"op": "create_node", "ref": "$b", "type": "concept", "title": "Ledger book", "summary": "Same thing", "sources": src},
        {"op": "create_node", "ref": "$c", "type": "module", "title": "Wallet", "summary": "Holds money", "sources": src},
        {"op": "link", "from": "$c", "type": "depends-on", "to": "$b", "description": "uses", "sources": src}
    ]}))).await;
    assert!(!err, "{r}");

    // synonyms
    let (r, err) = call(
        &s,
        "kg_synonyms",
        json!({"project": "demo", "action": "add", "group": ["ledger", "razao"]}),
    )
    .await;
    assert!(!err, "{r}");
    let (r, err) = call(
        &s,
        "kg_synonyms",
        json!({"project": "demo", "action": "add", "group": ["razao", "livro"]}),
    )
    .await;
    assert!(err && r["error"]["code"] == "CONFLICT", "{r}");
    let (r, err) = call(
        &s,
        "kg_synonyms",
        json!({"project": "demo", "action": "add", "group": ["solo"]}),
    )
    .await;
    assert!(err && r["error"]["path"] == "group", "{r}");

    // merge: the edge to the duplicate moves to the kept node
    let (r, err) = call(
        &s,
        "kg_merge",
        w(json!({"keep": "concept:ledger", "absorb": "concept:ledger-book"})),
    )
    .await;
    assert!(!err, "{r}");
    let (r, _) = call(
        &s,
        "kg_neighbors",
        json!({"project": "demo", "id": "concept:ledger"}),
    )
    .await;
    assert!(
        r.to_string()
            .contains("module:wallet|depends-on|concept:ledger"),
        "{r}"
    );
    let (r, _) = call(
        &s,
        "kg_show",
        json!({"project": "demo", "id": "concept:ledger-book"}),
    )
    .await;
    assert_eq!(r["cycle"]["status"], "obsolete");

    // retype a relation
    let (r, err) = call(
        &s,
        "kg_retype",
        w(json!({"id": "module:wallet|depends-on|concept:ledger", "newType": "implements"})),
    )
    .await;
    assert!(!err, "{r}");
    assert_eq!(r["id"], "module:wallet|implements|concept:ledger");
    let (r, err) = call(
        &s,
        "kg_retype",
        w(json!({"id": "module:wallet|implements|concept:ledger", "newType": "bogus"})),
    )
    .await;
    assert!(err, "{r}");

    // journal summary, session, health, maintenance
    let (r, _) = call(&s, "kg_changes", json!({"project": "demo", "since": "1h"})).await;
    assert!(r["events"].as_u64().unwrap() >= 4, "{r}");
    let (r, _) = call(
        &s,
        "kg_changes",
        json!({"project": "demo", "since": "1h", "operations": ["create"]}),
    )
    .await;
    assert_eq!(r["summary"]["byOperation"]["create"], 3, "{r}");
    let (r, err) = call(
        &s,
        "kg_changes",
        json!({"project": "demo", "since": "yesterday-ish"}),
    )
    .await;
    assert!(err && r["error"]["path"] == "since", "{r}");
    let (r, _) = call(&s, "kg_health", json!({"project": "demo"})).await;
    assert_eq!(r["authorship"]["byAuthor"]["claude"], 3, "{r}");
    let (r, err) = call(
        &s,
        "kg_maintenance",
        json!({"project": "demo", "simulate": true}),
    )
    .await;
    assert!(!err && r["simulated"] == true, "{r}");
    let (r, err) = call(
        &s,
        "kg_maintenance",
        json!({"project": "demo", "findDuplicates": true, "simulate": true}),
    )
    .await;
    assert!(!err && r["duplicates"].is_array(), "{r}");
    let (r, err) = call(
        &s,
        "kg_maintenance",
        json!({"project": "demo", "inferDomains": true, "simulate": true}),
    )
    .await;
    assert!(err && r["error"]["code"] == "DOMINIOS_AUSENTES", "{r}");

    // tasks: dossier, link (all errors at once), report, close
    let (r, _) = call(
        &s,
        "kg_task_dossier",
        json!({"project": "demo", "id": "t1"}),
    )
    .await;
    assert_eq!(r["task"], "t1");
    let (r, err) = call(
        &s,
        "kg_task_link",
        w(json!({"id": "t1", "nodes": ["nope:a", "nope:b"], "canvases": ["missing"]})),
    )
    .await;
    assert!(err && r["errors"].as_array().unwrap().len() == 3, "{r}");
    let (r, _) = call(&s, "kg_task_report", json!({"project": "demo", "id": "t1"})).await;
    assert!(r["markdown"].as_str().unwrap().contains("t1"));
    let (r, err) = call(&s, "kg_task_close", w(json!({"id": "t1", "simulate": true,
        "syntheses": [{"type": "decision", "title": "Use a ledger", "summary": "Balances live in a ledger", "sources": src}],
        "absorb": ["concept:ledger"]}))).await;
    assert!(!err, "{r}");
    let (r, _) = call(&s, "kg_tasks", json!({"project": "demo"})).await;
    assert_eq!(r[0]["state"], "open", "{r}");

    // documents
    let store = s.kg.store();
    let canvas = json!({"id": "ledger", "titulo": "Ledger explained", "descricao": "How balances work", "tags": [],
        "secoes": [{"titulo": "Model", "blocos": [{"tipo": "grafo", "nos": ["concept:ledger"]}]}]});
    store
        .put_document(
            "demo",
            kg_engine::extra::CANVAS_KIND,
            "canvas/ledger.json",
            "application/json",
            &canvas.to_string(),
        )
        .await
        .unwrap();
    store
        .put_document(
            "demo",
            kg_engine::extra::SPEC_KIND,
            "specs/money.toon",
            "text/plain",
            "esquema: 1\ncapacidade: money\nproposito: Money\nrevisao: 1\nrequisitos[0]:\n",
        )
        .await
        .unwrap();
    store
        .put_document(
            "demo",
            kg_engine::extra::CHANGE_KIND,
            "changes/c1/change.toon",
            "text/plain",
            "esquema: 1\nid: c1\ntitulo: First\n",
        )
        .await
        .unwrap();
    store
        .put_document(
            "demo",
            kg_engine::extra::CHANGE_KIND,
            "changes/c1/estado.json",
            "application/json",
            r#"{"estado":"aprovada"}"#,
        )
        .await
        .unwrap();
    let (r, _) = call(&s, "canvas_list", json!({"project": "demo"})).await;
    assert_eq!(r[0]["cites"], json!(["concept:ledger"]));
    let (r, _) = call(
        &s,
        "canvas_search",
        json!({"project": "demo", "query": "balances"}),
    )
    .await;
    assert_eq!(r[0]["id"], "ledger");
    let (r, err) = call(&s, "canvas_get", json!({"project": "demo", "id": "nope"})).await;
    assert!(err && r["error"]["code"] == "NOT_FOUND");
    let (r, _) = call(&s, "kg_spec_list", json!({"project": "demo"})).await;
    assert_eq!(r["specs"][0]["proposito"], "Money");
    let (r, _) = call(
        &s,
        "kg_spec_get",
        json!({"project": "demo", "capability": "money"}),
    )
    .await;
    assert_eq!(r["capacidade"], "money");
    let (r, _) = call(
        &s,
        "kg_change_list",
        json!({"project": "demo", "state": "aprovada"}),
    )
    .await;
    assert_eq!(r[0]["titulo"], "First");
    let (r, _) = call(&s, "kg_change_get", json!({"project": "demo", "id": "c1"})).await;
    assert_eq!(r["estado"], "aprovada");
    let (r, err) = call(
        &s,
        "kg_task_link",
        w(json!({"id": "t1", "canvases": ["ledger"]})),
    )
    .await;
    assert!(!err, "{r}");
    let (r, _) = call(&s, "canvas_list", json!({"project": "demo"})).await;
    assert_eq!(r[0]["tags"], json!(["task-t1"]));
}

#[tokio::test]
async fn canvas_lifecycle() {
    let (s, _dir) = server().await;
    let w = |extra: Value| {
        let mut o = json!({"by": "claude", "project": "demo"});
        o.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        o
    };
    let (r, err) = call(&s, "kg_add_node", w(json!({"type": "concept", "title": "Ledger", "summary": "Balances", "sources": [{"kind": "conversation", "reference": "x"}]}))).await;
    assert!(!err, "{r}");
    let doc = json!({"titulo": "Ledger explicado", "nos": ["concept:ledger"], "blocos": [{"id": "a", "tipo": "markdown", "texto": "Saldos."}]});

    let (r, err) = call(&s, "canvas_validate", json!({"project": "demo", "document": {"titulo": "X", "blocos": [{"id": "a", "tipo": "lista", "itens": []}]}})).await;
    assert!(err && r["error"]["path"] == "blocos[0].itens", "{r}");
    let (r, err) = call(&s, "canvas_validate", json!({"project": "demo", "document": {"titulo": "X", "nos": ["concept:nope"], "blocos": [{"id": "a", "tipo": "markdown", "texto": "x"}]}})).await;
    assert!(
        err && r["error"]["code"] == "DSL_REFERENCIA_INVALIDA",
        "{r}"
    );

    let (r, err) = call(&s, "canvas_create", w(json!({"document": doc}))).await;
    assert!(!err, "{r}");
    assert_eq!(
        (r["id"].as_str(), r["revision"].as_u64()),
        (Some("ledger-explicado"), Some(1))
    );
    let (r, err) = call(&s, "canvas_create", w(json!({"document": doc}))).await;
    assert!(err && r["error"]["code"] == "CANVAS_JA_EXISTE", "{r}");
    let (r, _) = call(
        &s,
        "canvas_get",
        json!({"project": "demo", "id": "ledger-explicado"}),
    )
    .await;
    assert_eq!(r["estado"], "atual");
    assert!(
        r["impressoes"]["concept:ledger"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );

    let (r, err) = call(&s, "canvas_update", w(json!({"id": "ledger-explicado", "revision": 1, "patch": {"descricao": "Como os saldos funcionam"}}))).await;
    assert!(!err && r["revision"] == 2 && r["changed"] == true, "{r}");
    let (r, err) = call(
        &s,
        "canvas_update",
        w(json!({"id": "ledger-explicado", "revision": 1, "patch": {"descricao": "outra"}})),
    )
    .await;
    assert!(
        err && r["error"]["code"] == "CANVAS_REVISAO_CONFLITANTE",
        "{r}"
    );
    assert!(
        r["error"]["message"].as_str().unwrap().contains("claude"),
        "{r}"
    );
    let (r, err) = call(
        &s,
        "canvas_update",
        w(json!({"id": "ledger-explicado", "revision": 2, "patch": {"titulo": null}})),
    )
    .await;
    assert!(err && r["error"]["path"] == "titulo", "{r}");
    let (r, err) = call(&s, "canvas_update", w(json!({"id": "ledger-explicado", "revision": 2, "patch": {"descricao": "Como os saldos funcionam"}}))).await;
    assert!(!err && r["changed"] == false, "{r}");
    let (r, _) = call(
        &s,
        "canvas_get",
        json!({"project": "demo", "id": "ledger-explicado", "revision": 1}),
    )
    .await;
    assert!(r.get("descricao").is_none(), "{r}");
    let (r, _) = call(
        &s,
        "canvas_diff",
        json!({"project": "demo", "id": "ledger-explicado"}),
    )
    .await;
    assert!(r["topo"].to_string().contains("descricao"), "{r}");

    // a node change makes the canvas outdated on maintenance
    let (_, err) = call(
        &s,
        "kg_update_node",
        w(json!({"id": "concept:ledger", "summary": "Saldos por conta"})),
    )
    .await;
    assert!(!err);
    let (r, _) = call(
        &s,
        "kg_maintenance",
        json!({"project": "demo", "by": "claude"}),
    )
    .await;
    assert_eq!(
        r["canvases"]["outdated"][0]["id"], "ledger-explicado",
        "{r}"
    );
    let (r, _) = call(
        &s,
        "canvas_get",
        json!({"project": "demo", "id": "ledger-explicado"}),
    )
    .await;
    assert_eq!(r["estado"], "desatualizado");
    let rev = r["revisao"].as_u64().unwrap();
    let (r, err) = call(
        &s,
        "canvas_update",
        w(json!({"id": "ledger-explicado", "revision": rev, "review": true})),
    )
    .await;
    assert!(!err && r["changed"] == true, "{r}");
    let (r, _) = call(
        &s,
        "canvas_get",
        json!({"project": "demo", "id": "ledger-explicado"}),
    )
    .await;
    assert_eq!(r["estado"], "atual");

    let (r, _) = call(&s, "kg_journal", json!({"project": "demo", "limit": 50})).await;
    let canvas_ops: Vec<&str> = r
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["nature"] == "canvas")
        .filter_map(|e| e["operation"].as_str())
        .collect();
    assert!(
        canvas_ops.contains(&"create") && canvas_ops.contains(&"update"),
        "{canvas_ops:?}"
    );
    let rev = rev + 1;
    let (r, err) = call(
        &s,
        "canvas_remove",
        w(json!({"id": "ledger-explicado", "revision": rev})),
    )
    .await;
    assert!(!err, "{r}");
    let (r, _) = call(&s, "canvas_list", json!({"project": "demo"})).await;
    assert_eq!(r.as_array().unwrap().len(), 0, "{r}");
}
#[tokio::test]
async fn change_lifecycle() {
    let (s, dir) = server().await;
    std::fs::write(
        dir.path().join("wallet.py"),
        "def withdraw(x):\n    return x <= 100\n",
    )
    .unwrap();
    let w = |extra: Value| {
        let mut o = json!({"by": "claude", "project": "demo"});
        o.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        o
    };
    let contract = json!({
        "id": "daily-limit", "titulo": "Daily limit", "objetivo": "Limit withdrawals.", "escopo": ["wallet"], "naoObjetivos": [],
        "design": "A counter per user.", "decisoes": [{"titulo": "Per user", "texto": "The limit is per user."}],
        "deltas": [{"capacidade": "wallet/withdraw", "operacao": "adicionar", "nome": "Daily limit",
            "conteudo": {"enunciado": "A withdrawal MUST respect the daily limit.", "cenarios": [{"nome": "Over the limit", "passos": ["WHEN over", "THEN refused"]}]}}],
        "tarefas": [{"id": "t1", "titulo": "Implement", "escopo": ["wallet.py"]}, {"id": "t2", "titulo": "Test", "depende": ["t1"]}],
    });
    let (r, err) = call(&s, "kg_change_create", w(json!({"contract": contract}))).await;
    assert!(!err, "{r}");
    assert_eq!(
        (
            r["state"].as_str(),
            r["revision"].as_i64(),
            r["presentation"].as_str()
        ),
        (Some("rascunho"), Some(1), Some("atual"))
    );
    let (r, err) = call(&s, "kg_change_create", w(json!({"contract": contract}))).await;
    assert!(err && r["error"]["code"] == "CHANGE_JA_EXISTE", "{r}");

    let (r, _) = call(
        &s,
        "kg_change_validate",
        json!({"project": "demo", "id": "daily-limit"}),
    )
    .await;
    assert_eq!(r["ready"], false);
    assert!(
        r["problems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["code"] == "TAREFA_SEM_CLASSIFICACAO"),
        "{r}"
    );
    let (r, err) = call(
        &s,
        "kg_change_propose",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert!(
        err && r["error"]["code"] == "TAREFA_SEM_CLASSIFICACAO",
        "{r}"
    );

    let classes = json!({"t1": {"criterios": {"alcance": 1}, "justificativa": "one module"}, "t2": {"nivel": "simples", "justificativa": "a test"}});
    let (r, err) = call(&s, "kg_change_revise", w(json!({"id": "daily-limit", "revision": 1, "contract": contract, "classifications": classes}))).await;
    assert!(!err, "{r}");
    assert_eq!(
        (r["revision"].as_i64(), r["revisionChanged"].as_bool()),
        (Some(1), Some(false))
    );
    let (r, err) = call(
        &s,
        "kg_change_revise",
        w(json!({"id": "daily-limit", "revision": 7, "contract": contract})),
    )
    .await;
    assert!(
        err && r["error"]["code"] == "REVISAO_CONFLITANTE" && r["error"]["currentRevision"] == 1,
        "{r}"
    );

    let (r, err) = call(
        &s,
        "kg_change_propose",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert!(!err && r["state"] == "proposta", "{r}");
    let (r, err) = call(&s, "kg_change_approve", w(json!({"id": "daily-limit", "revision": 1, "approvedBy": "claude", "confirmation": "yes"}))).await;
    assert!(err && r["error"]["code"] == "APROVACAO_NAO_HUMANA", "{r}");
    let (r, err) = call(&s, "kg_change_approve", w(json!({"id": "daily-limit", "revision": 1, "approvedBy": "Ana", "confirmation": "pode seguir"}))).await;
    assert!(!err && r["state"] == "aprovada", "{r}");
    let (r, err) = call(
        &s,
        "kg_change_start",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert!(!err && r["state"] == "em-implementacao", "{r}");

    let (r, err) = call(
        &s,
        "kg_change_task",
        w(json!({"id": "daily-limit", "taskId": "t2", "status": "concluida", "revision": 1})),
    )
    .await;
    assert!(err && r["error"]["code"] == "DEPENDENCIA_PENDENTE", "{r}");
    for t in ["t1", "t2"] {
        let (r, err) = call(
            &s,
            "kg_change_task",
            w(json!({"id": "daily-limit", "taskId": t, "status": "concluida", "revision": 1})),
        )
        .await;
        assert!(!err, "{r}");
    }
    let (r, err) = call(
        &s,
        "kg_change_verify",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert!(
        err && r["error"]["code"] == "VERIFICACAO_REPROVADA"
            && r["error"]["matrix"]["semProva"][0] == "wallet/withdraw#daily-limit#over-the-limit",
        "{r}"
    );

    let ev = json!({"cenario": "wallet/withdraw#daily-limit#over-the-limit", "tipo": "teste", "resultado": "aprovado", "ambiente": "local",
        "comando": "pytest", "fontes": ["wallet.py:1-2"]});
    let (r, err) = call(
        &s,
        "kg_change_evidence",
        w(json!({"id": "daily-limit", "revision": 1, "evidence": ev})),
    )
    .await;
    assert!(!err, "{r}");
    assert_eq!(r["evidence"]["fontes"][0]["caminho"], "wallet.py");
    let (r, _) = call(
        &s,
        "kg_change_conformance",
        json!({"project": "demo", "id": "daily-limit"}),
    )
    .await;
    assert_eq!(r["verificavel"], true, "{r}");
    let (r, err) = call(
        &s,
        "kg_change_verify",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert!(!err && r["state"] == "verificada", "{r}");
    let (r, _) = call(
        &s,
        "kg_change_simulate",
        json!({"project": "demo", "id": "daily-limit"}),
    )
    .await;
    assert_eq!(r["specs"][0]["capacidade"], "wallet/withdraw", "{r}");

    let (r, err) = call(
        &s,
        "kg_change_archive",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert!(!err && r["state"] == "arquivada", "{r}");
    assert_eq!(r["consolidation"]["specs"]["wallet/withdraw"], 1);
    let (r, _) = call(
        &s,
        "kg_change_archive",
        w(json!({"id": "daily-limit", "revision": 1})),
    )
    .await;
    assert_eq!(r["alreadyArchived"], true);
    let (r, _) = call(
        &s,
        "kg_spec_get",
        json!({"project": "demo", "capability": "wallet/withdraw"}),
    )
    .await;
    assert_eq!(r["requisitos"][0]["id"], "daily-limit", "{r}");
    let (r, _) = call(&s, "kg_change_list", json!({"project": "demo"})).await;
    assert_eq!(r[0]["estado"], "arquivada", "{r}");
    let (r, err) = call(
        &s,
        "kg_change_canvas",
        json!({"project": "demo", "id": "daily-limit", "resolved": true}),
    )
    .await;
    assert!(
        !err && r["canvas"]["secoes"][0]["blocos"][0]["tipo"] == "markdown",
        "{r}"
    );
    let (r, _) = call(&s, "kg_drift", json!({"project": "demo"})).await;
    assert_eq!(r["requisitos"], 1, "{r}");

    // a second Change modifying the archived requirement; the base is filled from the current spec
    let mut m = contract.clone();
    m["id"] = json!("tighter-limit");
    m["deltas"] = json!([{"capacidade": "wallet/withdraw", "operacao": "modificar", "requisito": "daily-limit",
        "conteudo": {"enunciado": "A withdrawal MUST respect the lower daily limit.", "cenarios": [{"id": "over-the-limit", "nome": "Over the limit", "passos": ["WHEN over", "THEN refused"]}]}}]);
    let (r, err) = call(&s, "kg_change_create", w(json!({"contract": m}))).await;
    assert!(!err, "{r}");
    let (r, _) = call(
        &s,
        "kg_change_get",
        json!({"project": "demo", "id": "tighter-limit"}),
    )
    .await;
    assert_eq!(r["contrato"]["deltas"][0]["base"]["revisao"], 1, "{r}");
    let (r, err) = call(
        &s,
        "kg_change_cancel",
        w(json!({"id": "tighter-limit", "reason": "not now"})),
    )
    .await;
    assert!(!err && r["state"] == "cancelada", "{r}");
    let (r, _) = call(
        &s,
        "kg_change_diff",
        json!({"project": "demo", "id": "daily-limit", "from": 1, "to": 1}),
    )
    .await;
    assert_eq!(r["diff"], json!([]));
}

#[tokio::test]
async fn tool_names_are_unique_and_every_listed_tool_is_served() {
    let (s, _dir) = server().await;
    let listed = tools();
    let mut seen = std::collections::HashSet::new();
    for t in &listed {
        let name = t["name"].as_str().expect("tool name");
        assert!(seen.insert(name.to_string()), "duplicate tool name: {name}");
    }
    assert!(listed.len() > 50, "{} tools", listed.len());
    // an area that does not serve the name makes `call` answer "unknown tool"; any other
    // answer (even an argument error) means some area took it
    for name in &seen {
        let args = json!({"project": "demo"});
        let r = s.call(name, &args).await;
        let text = match &r {
            Ok(v) | Err(v) => v.to_string(),
        };
        assert!(
            !text.contains("unknown tool"),
            "{name} is listed but no area serves it: {text}"
        );
    }
    let r = s.call("kg_not_a_tool", &json!({"project": "demo"})).await;
    assert!(r.unwrap_err().to_string().contains("unknown tool"));
}

#[tokio::test]
async fn kg_search_exposes_natures_filters_and_the_envelope() {
    let (s, _dir) = server().await;
    let src = json!([{"kind": "conversation", "reference": "x"}]);
    for (title, summary) in [
        ("Ledger", "Balances of accounts"),
        ("Wallet", "Holds the ledger"),
    ] {
        let (r, err) = call(&s, "kg_add_node", json!({"by": "ana", "type": "concept", "title": title, "summary": summary, "sources": src, "task": "t1"})).await;
        assert!(!err, "{r}");
    }
    // lexical default: the list of results, nodes carry nature, snippet and link
    let (r, err) = call(&s, "kg_search", json!({"query": "ledger"})).await;
    assert!(!err, "{r}");
    assert_eq!(r[0]["nature"], "node");
    assert!(r[0]["snippet"].as_str().unwrap().contains('«'), "{r}");
    assert!(r[0]["link"].as_str().unwrap().starts_with("#sel="));
    // envelope: terms nobody has and the partial flag
    let (r, _) = call(
        &s,
        "kg_search",
        json!({"query": "ledger zzzterm", "envelope": true}),
    )
    .await;
    assert_eq!(r["missingTerms"], json!(["zzzterm"]), "{r}");
    assert_eq!(r["partial"], true);
    // filters: nature, author, status and task
    let (r, _) = call(
        &s,
        "kg_search",
        json!({"query": "ledger", "natures": ["canvas"]}),
    )
    .await;
    assert_eq!(r, json!([]));
    let (r, _) = call(
        &s,
        "kg_search",
        json!({"query": "ledger", "authors": ["ana"], "task": "t1"}),
    )
    .await;
    assert_eq!(r.as_array().unwrap().len(), 2, "{r}");
    let (r, _) = call(
        &s,
        "kg_search",
        json!({"query": "ledger", "authors": ["nobody"]}),
    )
    .await;
    assert_eq!(r, json!([]));
    let (r, _) = call(
        &s,
        "kg_search",
        json!({"query": "ledger", "statuses": ["suspect"]}),
    )
    .await;
    assert_eq!(r, json!([]));
}
