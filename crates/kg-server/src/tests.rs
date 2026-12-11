use super::*;
use crate::routes::period_bound;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

async fn get_json(app: &Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let res = app
        .clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn routes() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    kg.create_project("demo", Some("/tmp"), None).await.unwrap();
    let node = kg_core::ops::NewNode {
        kind: "concept".into(),
        title: "Ledger".into(),
        summary: "Balances".into(),
        sources: vec![kg_core::sources::parse_short("conversation:x").unwrap()],
        ..Default::default()
    };
    kg.add_node("demo", node, &Default::default())
        .await
        .unwrap();
    let app = router(kg, None, None);
    assert_eq!(get_json(&app, "/api/health").await.1["backend"], "sqlite");
    assert_eq!(get_json(&app, "/api/projects").await.1[0]["name"], "demo");
    assert_eq!(get_json(&app, "/api/projects/demo").await.1["nodes"], 1);
    assert_eq!(
        get_json(&app, "/api/projects/demo/search?q=ledger").await.1[0]["id"],
        "concept:ledger"
    );
    assert_eq!(
        get_json(&app, "/api/projects/demo/nodes/concept:ledger")
            .await
            .1["title"],
        "Ledger"
    );
    let (status, body) = get_json(&app, "/api/projects/demo/nodes/concept:nope").await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("NOT_FOUND"))
    );
    assert_eq!(
        get_json(&app, "/api/projects/nope").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get_json(&app, "/api/projects/demo/journal")
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn snapshot_uses_imported_documents_and_viewer_assets() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    let original = r#"{"nos":[{"id":"conceito:original"}],"arestas":[]}"#;
    store
        .put_document("demo", "legacy", "graph.json", "application/json", original)
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "<main></main>").unwrap();
    let app = router(kg, None, Some(dir.path().to_path_buf()));
    assert_eq!(
        get_json(&app, "/snapshot/demo/graph.json").await.1["nos"][0]["id"],
        "conceito:original"
    );
    assert_eq!(
        get_json(&app, "/snapshot/demo/schema.json").await.0,
        StatusCode::NOT_FOUND
    );
    let res = app
        .clone()
        .oneshot(
            Request::get("/snapshot/demo/index.html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(
        std::str::from_utf8(&body)
            .unwrap()
            .contains("Snapshot da importação; alterações posteriores não são exibidas.")
    );
    assert_ne!(
        app.oneshot(
            Request::get("/snapshot/demo/%2e%2e/Cargo.toml")
                .body(Body::empty())
                .unwrap()
        )
        .await
        .unwrap()
        .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn live_view_reflects_database_changes_without_changing_snapshot() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    store
        .put_document(
            "demo",
            "legacy",
            "graph.json",
            "application/json",
            r#"{"nos":[],"arestas":[]}"#,
        )
        .await
        .unwrap();
    store
        .put_document(
            "demo",
            "legacy",
            "id-map",
            "application/json",
            r#"{"conceito:ledger":"concept:ledger"}"#,
        )
        .await
        .unwrap();
    let app = router(kg.clone(), None, Some(PathBuf::from(".")));
    let new = kg_core::ops::NewNode {
        kind: "concept".into(),
        title: "Ledger".into(),
        summary: "Balances".into(),
        sources: vec![kg_core::sources::parse_short("conversation:test").unwrap()],
        ..Default::default()
    };
    kg.add_node("demo", new, &Default::default()).await.unwrap();
    let first = get_json(&app, "/live/demo/graph.json").await.1;
    assert_eq!(first["nos"][0]["id"], "conceito:ledger");
    assert_eq!(first["nos"][0]["tipo"], "conceito");
    assert_eq!(first["nos"][0]["titulo"], "Ledger");
    kg.update_node(
        "demo",
        "concept:ledger",
        kg_core::ops::NodePatch {
            title: Some("Updated ledger".into()),
            ..Default::default()
        },
        &Default::default(),
    )
    .await
    .unwrap();
    let updated = get_json(&app, "/live/demo/graph.json").await.1;
    assert_eq!(updated["nos"][0]["titulo"], "Updated ledger");
    assert_eq!(
        get_json(&app, "/snapshot/demo/graph.json").await.1["nos"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn new_edges_keep_legacy_endpoints_in_graph_and_journal() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    store
        .put_document(
            "demo",
            "legacy",
            "id-map",
            "application/json",
            r#"{"conceito:original":"concept:original"}"#,
        )
        .await
        .unwrap();
    for title in ["Original", "New item"] {
        kg.add_node(
            "demo",
            kg_core::ops::NewNode {
                kind: "concept".into(),
                title: title.into(),
                summary: "A node".into(),
                sources: vec![kg_core::sources::parse_short("conversation:test").unwrap()],
                ..Default::default()
            },
            &Default::default(),
        )
        .await
        .unwrap();
    }
    kg.link(
        "demo",
        kg_core::ops::NewEdge {
            from: "concept:original".into(),
            to: "concept:new-item".into(),
            kind: "depends-on".into(),
            description: "Original depends on the new item".into(),
            ..Default::default()
        },
        &Default::default(),
    )
    .await
    .unwrap();
    let app = router(kg, None, Some(PathBuf::from(".")));
    let graph = get_json(&app, "/live/demo/graph.json").await.1;
    let edge = &graph["arestas"][0];
    assert_eq!(edge["origem"], "conceito:original");
    assert_eq!(edge["destino"], "conceito:new-item");
    assert_eq!(edge["tipo"], "depende-de");
    assert_eq!(edge["id"], "conceito:original|depende-de|conceito:new-item");
    let diary = get_json(&app, "/live/demo/diario.json?operacao=ligar")
        .await
        .1;
    assert_eq!(diary["eventos"][0]["id"], edge["id"]);
    assert_eq!(diary["resumo"]["itens"][0]["removido"], false);
}

#[tokio::test]
async fn live_graph_rejects_ambiguous_translated_ids() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    let mut schema = kg_core::Schema::default();
    schema.node_types.push("conceito".into());
    kg.create_project("demo", None, Some(schema)).await.unwrap();
    for kind in ["concept", "conceito"] {
        kg.add_node(
            "demo",
            kg_core::ops::NewNode {
                kind: kind.into(),
                title: "Example".into(),
                summary: "Test".into(),
                sources: vec![kg_core::sources::parse_short("conversation:test").unwrap()],
                ..Default::default()
            },
            &Default::default(),
        )
        .await
        .unwrap();
    }
    let app = router(kg, None, Some(PathBuf::from(".")));
    let (status, error) = get_json(&app, "/live/demo/graph.json").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("conceito:example")
    );
}

#[tokio::test]
async fn live_canvas_indexes_follow_database_documents() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    let app = router(kg, None, Some(PathBuf::from(".")));
    let doc = r#"{"id":"example","titulo":"Example","nos":["conceito:a"],"secoes":[{"id":"one","titulo":"First","blocos":[{"tipo":"texto","texto":"Searchable text","no":"conceito:b"}]}]}"#;
    store
        .put_document(
            "demo",
            "legacy/canvas",
            "canvas/example.json",
            "application/json",
            doc,
        )
        .await
        .unwrap();
    let index = get_json(&app, "/live/demo/canvas/indice.json").await.1;
    assert_eq!(index[0]["citados"], json!(["conceito:a", "conceito:b"]));
    assert_eq!(index[0]["secoes"], 1);
    let texts = get_json(&app, "/live/demo/canvas/textos.json").await.1;
    assert!(
        texts[0]["secoes"][0]["texto"]
            .as_str()
            .unwrap()
            .contains("Searchable text")
    );
    let updated = doc.replace("Searchable text", "Updated text");
    store
        .put_document(
            "demo",
            "legacy/canvas",
            "canvas/example.json",
            "application/json",
            &updated,
        )
        .await
        .unwrap();
    assert!(
        get_json(&app, "/live/demo/canvas/textos.json").await.1[0]["secoes"][0]["texto"]
            .as_str()
            .unwrap()
            .contains("Updated text")
    );
    assert_eq!(
        get_json(&app, "/live/demo/canvas/example.json").await.1["titulo"],
        "Example"
    );
}

#[tokio::test]
async fn canvas_revision_routes_use_imported_snapshots() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    let current = json!({"id":"example","titulo":"New title","revisao":3,"atualizadoEm":"2026-01-03T00:00:00Z","atualizadoPor":"bob",
        "historico":[{"revisao":1,"em":"2026-01-01T00:00:00Z","por":"alice"},{"revisao":3,"em":"2026-01-03T00:00:00Z","por":"bob"}]});
    store
        .put_document(
            "demo",
            "legacy/canvas",
            "canvas/example.json",
            "application/json",
            &current.to_string(),
        )
        .await
        .unwrap();
    store
        .put_document(
            "demo",
            "legacy/canvas",
            "canvas/.revisoes/example/1.json",
            "application/json",
            r#"{"id":"example","titulo":"Old title","revisao":1}"#,
        )
        .await
        .unwrap();
    let app = router(kg, None, Some(PathBuf::from(".")));
    let body = get_json(&app, "/live/demo/canvas/example/revisoes.json")
        .await
        .1;
    assert_eq!(body["atual"], 3);
    assert_eq!(
        body["revisoes"][0],
        json!({"revisao":1,"guardada":true,"em":"2026-01-01T00:00:00Z","por":"alice"})
    );
    assert_eq!(
        body["revisoes"][1],
        json!({"revisao":2,"guardada":false,"em":null,"por":null})
    );
    assert_eq!(body["revisoes"][2]["guardada"], true);
    assert_eq!(
        get_json(&app, "/live/demo/canvas/example/revisao/1.json")
            .await
            .1["revisao"],
        1
    );
    assert_eq!(
        get_json(&app, "/live/demo/canvas/example/revisao/2.json")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get_json(&app, "/live/demo/canvas/example/revisao/3.json")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let diff = get_json(&app, "/live/demo/canvas/example/diff.json?de=1&para=3")
        .await
        .1;
    assert_eq!(diff["topo"][0]["campo"], "titulo");
    assert_eq!(
        diff["topo"][0]["palavras"],
        json!([{"op":"-","texto":"Old"},{"op":"+","texto":"New"}])
    );
    assert_eq!(
        get_json(&app, "/live/demo/canvas/example/diff.json?de=2&para=3")
            .await
            .1["codigo"],
        "REVISAO_INEXISTENTE"
    );
    assert_eq!(
        get_json(&app, "/live/demo/canvas/no-such/revisoes.json")
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn live_schema_follows_database_including_domain_metadata() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    store.put_document("demo", "legacy", "schema.json", "application/json",
        r#"{"dominios":[{"id":"old","nome":"Old","descricao":"Before","repos":["source"]},{"id":"removed","nome":"Removed"}]}"#).await.unwrap();
    let mut schema = store.get_schema("demo").await.unwrap();
    schema.domains.push(kg_core::schema::Domain {
        id: "old".into(),
        name: "Updated".into(),
        description: "After".into(),
        extra: Default::default(),
    });
    schema.domains.push(kg_core::schema::Domain {
        id: "new".into(),
        name: "New".into(),
        description: "".into(),
        extra: Default::default(),
    });
    schema.node_types.push("custom-kind".into());
    schema.synonyms = vec![vec!["ledger".into(), "accounts".into()]];
    store.put_schema("demo", &schema).await.unwrap();
    let app = router(kg, None, Some(PathBuf::from(".")));
    let result = get_json(&app, "/live/demo/schema.json").await.1;
    assert_eq!(
        result["dominios"],
        json!([
            {"id":"old","nome":"Updated","descricao":"After"},
            {"id":"new","nome":"New","descricao":""}
        ])
    );
    assert!(
        result["tiposNo"]
            .as_array()
            .unwrap()
            .contains(&json!("custom-kind"))
    );
    assert_eq!(result["sinonimos"], json!([["ledger", "accounts"]]));
    assert_eq!(result["tiposNo"][0], "servico");
    let snapshot = get_json(&app, "/snapshot/demo/schema.json").await.1;
    assert_eq!(snapshot["dominios"][0]["nome"], "Old");
    schema.domains[0]
        .extra
        .insert("repos".into(), json!(["updated-repo"]));
    store.put_schema("demo", &schema).await.unwrap();
    assert_eq!(
        get_json(&app, "/live/demo/schema.json").await.1["dominios"][0]["repos"],
        json!(["updated-repo"])
    );
    schema.domains[0].extra.remove("repos");
    store.put_schema("demo", &schema).await.unwrap();
    assert!(
        get_json(&app, "/live/demo/schema.json").await.1["dominios"][0]
            .get("repos")
            .is_none()
    );
    schema.domains.remove(0);
    schema.node_types.retain(|s| s != "custom-kind");
    schema.synonyms.clear();
    store.put_schema("demo", &schema).await.unwrap();
    let updated = get_json(&app, "/live/demo/schema.json").await.1;
    assert_eq!(updated["dominios"].as_array().unwrap().len(), 1);
    assert_eq!(updated["dominios"][0]["id"], "new");
    assert!(
        !updated["tiposNo"]
            .as_array()
            .unwrap()
            .contains(&json!("custom-kind"))
    );
    assert_eq!(updated["sinonimos"], json!([]));
}

#[tokio::test]
async fn live_journal_uses_database_and_validates_period() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", None, None).await.unwrap();
    store
        .put_document(
            "demo",
            "legacy",
            "id-map",
            "application/json",
            r#"{"conceito:ledger":"concept:ledger"}"#,
        )
        .await
        .unwrap();
    kg.add_node(
        "demo",
        kg_core::ops::NewNode {
            kind: "concept".into(),
            title: "Ledger".into(),
            summary: "Balances".into(),
            sources: vec![kg_core::sources::parse_short("conversation:test").unwrap()],
            ..Default::default()
        },
        &kg_engine::WriteMeta {
            by: Some("alice".into()),
            task: Some("task-one".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let app = router(kg, None, Some(PathBuf::from(".")));
    let body = get_json(
        &app,
        "/live/demo/diario.json?desde=2000-01-01&ate=2100-01-01",
    )
    .await
    .1;
    assert_eq!(body["eventos"][0]["id"], "conceito:ledger");
    assert_eq!(body["eventos"][0]["operacao"], "criar");
    assert_eq!(body["resumo"]["itens"][0]["removido"], false);
    assert_eq!(
        get_json(&app, "/live/demo/diario.json?desde=2100-01-01")
            .await
            .1["resumo"]["total"],
        0
    );
    assert_eq!(
        get_json(
            &app,
            "/live/demo/diario.json?desde=2100-01-01&ate=2000-01-01"
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        get_json(&app, "/live/demo/diario.json?por=someone").await.1["resumo"]["total"],
        0
    );
    let (status, error) = get_json(&app, "/live/demo/diario.json?natureza=unknown").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["codigo"], "DIARIO_FILTRO_INVALIDO");
    assert_eq!(error["caminho"], "natureza");
    assert_eq!(
        get_json(&app, "/live/demo/diario.json?desde=ontem").await.1["codigo"],
        "DIARIO_PERIODO_INVALIDO"
    );
    assert_eq!(get_json(&app, "/live/demo/diario.json?desde=30d&por=bob&por=alice&tarefa=task-one&natureza=canvas%2Cno&operacao=criar").await.1["resumo"]["total"], 1);
}

#[test]
fn journal_counts_canvas_domains() {
    let event: kg_core::JournalEntry = serde_json::from_value(json!({
        "at":"2026-12-05T12:00:00Z","operation":"update","nature":"canvas","id":"example"
    }))
    .unwrap();
    let graph = json!({"nos":[{"id":"conceito:a","dominio":"domain-a"}],"arestas":[]});
    let canvases =
        std::collections::HashMap::from([("example".to_string(), json!({"nos":["conceito:a"]}))]);
    let result = legacy_view::journal(&[event], &graph, None, &canvases, &Default::default());
    assert_eq!(result["resumo"]["porDominio"]["domain-a"], 1);
    assert_eq!(result["resumo"]["itens"][0]["removido"], false);
}

#[test]
fn journal_relative_periods_are_checked_and_utc() {
    let now = kg_core::time::parse("2026-01-11T12:00:00Z").unwrap();
    let parse = |value, end| {
        period_bound(Some(value), end, now)
            .unwrap()
            .map(kg_core::time::format)
            .unwrap()
    };
    assert_eq!(parse("24h", false), "2026-01-10T12:00:00Z");
    assert_eq!(parse("2 W", true), "2025-12-28T12:00:00Z");
    assert_eq!(parse("2026-01-05", true), "2026-01-06T00:00:00Z");
    assert!(period_bound(Some("999999999999999999999999w"), false, now).is_err());
    assert!(period_bound(Some("yesterday"), false, now).is_err());
}

#[test]
fn journal_combines_filters_and_resummarizes() {
    let records: Vec<kg_core::JournalEntry> = serde_json::from_value(json!([
        {"at":"2026-01-01T01:00:00Z","operation":"create","nature":"node","id":"concept:a","by":"alice","task":"task-one"},
        {"at":"2026-01-01T02:00:00Z","operation":"link","nature":"edge","id":"concept:a|depends-on|concept:b","by":"bob","task":"task-two"},
        {"at":"2026-01-01T03:00:00Z","operation":"update","nature":"canvas","id":"canvas-one","by":"alice","task":"task-one"}
    ])).unwrap();
    let graph = json!({"nos":[{"id":"conceito:a","dominio":"a"},{"id":"conceito:b","dominio":"b"}],
        "arestas":[{"id":"conceito:a|depende-de|conceito:b","origem":"conceito:a","destino":"conceito:b"}]});
    let canvases =
        std::collections::HashMap::from([("canvas-one".into(), json!({"nos":["conceito:b"]}))]);
    let filters = legacy_view::JournalFilters {
        domains: vec!["b".into()],
        tasks: vec!["task-one".into(), "task-two".into()],
        authors: vec!["alice".into(), "bob".into()],
        natures: vec!["aresta".into(), "canvas".into()],
        operations: vec!["ligar".into(), "atualizar".into()],
    };
    let result = legacy_view::journal(&records, &graph, None, &canvases, &filters);
    assert_eq!(result["resumo"]["total"], 2);
    assert_eq!(result["resumo"]["porDominio"], json!({"a":1,"b":2}));
    assert_eq!(result["eventos"][0]["natureza"], "aresta");
    assert_eq!(result["eventos"][1]["natureza"], "canvas");
}

async fn request(
    app: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> axum::response::Response {
    let mut r = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        r = r.header(*k, *v);
    }
    app.clone()
        .oneshot(r.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn secured_app() -> Router {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    kg.create_project("demo", None, None).await.unwrap();
    router_with(kg, None, None, Policy::from_list("kg.example.com"))
}

#[tokio::test]
async fn external_origins_get_no_cors_headers_and_local_ones_do() {
    let app = secured_app().await;
    let acao = |res: &axum::response::Response| {
        res.headers()
            .get("access-control-allow-origin")
            .map(|v| v.to_str().unwrap().to_string())
    };
    for origin in ["https://evil.example", "http://localhost.evil.com", "null"] {
        let res = request(
            &app,
            "GET",
            "/api/projects",
            &[("host", "localhost:7420"), ("origin", origin)],
        )
        .await;
        assert_eq!(
            res.status(),
            StatusCode::OK,
            "the request itself is not blocked, the browser is"
        );
        assert_eq!(acao(&res), None, "{origin}");
    }
    for origin in [
        "http://localhost:5173",
        "http://127.0.0.1:7420",
        "http://[::1]:5173",
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ] {
        let res = request(
            &app,
            "GET",
            "/api/projects",
            &[("host", "127.0.0.1:7420"), ("origin", origin)],
        )
        .await;
        assert_eq!(acao(&res).as_deref(), Some(origin));
    }
    // preflight: only GET and HEAD are offered, and nothing to an outside origin
    let pre = request(
        &app,
        "OPTIONS",
        "/api/projects",
        &[
            ("host", "localhost"),
            ("origin", "http://localhost:5173"),
            ("access-control-request-method", "POST"),
        ],
    )
    .await;
    let methods = pre.headers()["access-control-allow-methods"]
        .to_str()
        .unwrap()
        .to_ascii_uppercase();
    assert!(
        methods.contains("GET") && methods.contains("HEAD"),
        "{methods}"
    );
    assert!(
        !methods.contains("POST") && !methods.contains("PUT") && !methods.contains("DELETE"),
        "{methods}"
    );
    let pre = request(
        &app,
        "OPTIONS",
        "/api/projects",
        &[
            ("host", "localhost"),
            ("origin", "https://evil.example"),
            ("access-control-request-method", "GET"),
        ],
    )
    .await;
    assert_eq!(acao(&pre), None);
}

#[tokio::test]
async fn foreign_host_is_refused_against_dns_rebinding() {
    let app = secured_app().await;
    for host in [
        "evil.example",
        "evil.example:7420",
        "localhost.evil.example",
        "192.168.0.5:7420",
    ] {
        let res = request(
            &app,
            "GET",
            "/api/projects",
            &[("host", host), ("origin", "http://localhost:5173")],
        )
        .await;
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "{host}");
        assert!(
            res.headers().get("access-control-allow-origin").is_none(),
            "{host}"
        );
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], "HOST_NOT_ALLOWED");
    }
    // every route is behind the check, not only /api
    assert_eq!(
        request(
            &app,
            "GET",
            "/live/demo/graph.json",
            &[("host", "evil.example")]
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    // loopback names pass, with or without a port
    for host in [
        "localhost",
        "localhost:7420",
        "127.0.0.1:1",
        "[::1]:7420",
        "LOCALHOST",
    ] {
        let res = request(&app, "GET", "/api/health", &[("host", host)]).await;
        assert_eq!(res.status(), StatusCode::OK, "{host}");
    }
    // a name allowed by configuration (a tunnel) passes; the same name is refused by default
    let res = request(&app, "GET", "/api/health", &[("host", "kg.example.com")]).await;
    assert_eq!(res.status(), StatusCode::OK);
    let default_app = {
        let store = kg_store::open(":memory:", Default::default())
            .await
            .unwrap();
        router(Kg::new(store), None, None)
    };
    let res = request(
        &default_app,
        "GET",
        "/api/health",
        &[("host", "kg.example.com")],
    )
    .await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    // a request without Host (not a browser) still works
    assert_eq!(
        request(&app, "GET", "/api/health", &[]).await.status(),
        StatusCode::OK
    );
}
