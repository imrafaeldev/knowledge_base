//! Protocol, resources, subscriptions and prompts (the Python `test_kg_mcp.py` cases, ported).

use std::sync::Arc;
use std::time::Duration;

use kg_store::Store;

use super::*;

const SRC: &str = "conversation:test";

struct Fixture {
    server: Server,
    store: Arc<dyn Store>,
    _dir: tempfile::TempDir,
}

fn node(title: &str, summary: &str) -> kg_core::ops::NewNode {
    kg_core::ops::NewNode {
        kind: "concept".into(),
        title: title.into(),
        summary: summary.into(),
        sources: vec![kg_core::sources::parse_short(SRC).unwrap()],
        ..Default::default()
    }
}

fn author() -> WriteMeta {
    WriteMeta {
        by: Some("tester".into()),
        ..Default::default()
    }
}

/// Project `demo` with two linked nodes and a canvas with two sections.
async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store.clone());
    kg.create_project("demo", Some(dir.path().to_str().unwrap()), None)
        .await
        .unwrap();
    for (t, s) in [("Wallet", "Holds balances"), ("Ledger", "Posts entries")] {
        kg.add_node("demo", node(t, s), &author()).await.unwrap();
    }
    kg.link(
        "demo",
        kg_core::ops::NewEdge {
            from: "concept:wallet".into(),
            kind: "depends-on".into(),
            to: "concept:ledger".into(),
            description: "posts entries".into(),
            ..Default::default()
        },
        &author(),
    )
    .await
    .unwrap();
    let doc = json!({"versao": 1, "titulo": "Withdraw flow", "nos": ["concept:wallet"], "secoes": [
        {"id": "riscos", "titulo": "Riscos", "blocos": [{"id": "b1", "tipo": "markdown", "texto": "Risco alto."}]},
        {"id": "fluxo", "titulo": "Fluxo", "blocos": [{"id": "b2", "tipo": "markdown", "texto": "Saque exige KYC."}]}]});
    kg.canvas_create("demo", &doc, Some("fluxo"), &author(), false)
        .await
        .unwrap();
    let cwd = dir.path().join("sub");
    std::fs::create_dir_all(&cwd).unwrap();
    Fixture {
        server: Server::with_env(kg, cwd, Env::default()),
        store,
        _dir: dir,
    }
}

async fn rpc(s: &Server, method: &str, params: Value) -> Value {
    s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
        .await
        .unwrap()
}

#[tokio::test]
async fn initialize_announces_resources_and_prompts_and_negotiates_the_version() {
    let f = fixture().await;
    let r = rpc(
        &f.server,
        "initialize",
        json!({"protocolVersion": "2025-03-26"}),
    )
    .await;
    let caps = &r["result"]["capabilities"];
    assert_eq!(
        caps["resources"],
        json!({"subscribe": true, "listChanged": true})
    );
    assert_eq!(caps["prompts"], json!({"listChanged": false}));
    assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(r["result"]["serverInfo"]["name"], "kg");
    // an unknown version is answered with the newest one, never echoed
    let r = rpc(
        &f.server,
        "initialize",
        json!({"protocolVersion": "1999-01-01"}),
    )
    .await;
    assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSION);
    let r = rpc(&f.server, "initialize", json!({})).await;
    assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSION);
}

#[tokio::test]
async fn protocol_errors_notifications_and_batches() {
    let f = fixture().await;
    let s = &f.server;
    // invalid JSON: -32700 with a null id, the server keeps going
    let r = s.answer_line("this is not json").await.unwrap();
    assert_eq!(
        (r["error"]["code"].as_i64(), r["id"].clone()),
        (Some(-32700), Value::Null)
    );
    // not a request: -32600 (no jsonrpc 2.0, no method, not an object)
    for bad in [
        json!({"id": 3, "method": "ping"}),
        json!({"jsonrpc": "2.0", "id": 4}),
        json!(7),
        json!("x"),
    ] {
        let r = s.handle(bad.clone()).await.unwrap();
        assert_eq!(r["error"]["code"], -32600, "{bad}");
    }
    assert_eq!(
        s.handle(json!({"jsonrpc": "2.0", "id": 4})).await.unwrap()["id"],
        4
    );
    // unknown method, also inside the resources and prompts namespaces
    for m in ["nope", "resources/foo", "prompts/foo"] {
        assert_eq!(rpc(s, m, json!({})).await["error"]["code"], -32601, "{m}");
    }
    // notifications and cancellations get no reply, even for unknown methods
    for n in [
        "notifications/initialized",
        "notifications/cancelled",
        "whatever",
    ] {
        assert!(
            s.handle(json!({"jsonrpc": "2.0", "method": n}))
                .await
                .is_none(),
            "{n}"
        );
    }
    assert!(
        s.handle(json!({"jsonrpc": "2.0", "id": null, "method": "ping"}))
            .await
            .is_none()
    );
    // batch: replies for the requests only; a batch of notifications has no reply at all
    let r = s
        .answer_line(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":2,"method":"nope"}]"#)
        .await
        .unwrap();
    assert_eq!(r.as_array().unwrap().len(), 2);
    assert_eq!(r[0]["result"], json!({}));
    assert_eq!(r[1]["error"]["code"], -32601);
    assert!(
        s.answer_line(r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#)
            .await
            .is_none()
    );
    assert!(s.answer_line("[]").await.is_none());
}

#[tokio::test]
async fn resources_list_templates_and_read() {
    let f = fixture().await;
    let s = &f.server;
    let r = rpc(s, "resources/list", json!({})).await;
    let uris: Vec<&str> = r["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["uri"].as_str().unwrap())
        .collect();
    assert_eq!(
        uris,
        [
            "kg://demo/canvas/fluxo",
            "kg://demo/node/concept:ledger",
            "kg://demo/node/concept:wallet"
        ]
    );
    assert!(r["result"].get("nextCursor").is_none());
    // an obsolete node is not listed
    Kg::new(f.store.clone())
        .revalidate(
            "demo",
            "concept:ledger",
            kg_core::ReviewResult::Invalid,
            &author(),
        )
        .await
        .unwrap();
    let r = rpc(s, "resources/list", json!({})).await;
    assert_eq!(r["result"]["resources"].as_array().unwrap().len(), 2);

    let r = rpc(
        s,
        "resources/read",
        json!({"uri": "kg://demo/node/concept:wallet"}),
    )
    .await;
    let c = &r["result"]["contents"][0];
    assert_eq!(c["mimeType"], "text/markdown");
    for part in [
        "# Wallet",
        "## Sources",
        "## Relations",
        "effective status",
        "→ **depends-on** concept:ledger",
    ] {
        assert!(c["text"].as_str().unwrap().contains(part), "{part}: {c}");
    }
    let r = rpc(
        s,
        "resources/read",
        json!({"uri": "kg://demo/edge/concept:wallet|depends-on|concept:ledger"}),
    )
    .await;
    let text = r["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("# concept:wallet → depends-on → concept:ledger")
            && text.contains("- concept:ledger: Ledger"),
        "{text}"
    );
    // legacy words are accepted
    let r = rpc(
        s,
        "resources/read",
        json!({"uri": "kg://demo/no/concept:wallet"}),
    )
    .await;
    assert!(
        r["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("# Wallet")
    );
    // canvas whole and by section
    let r = rpc(
        s,
        "resources/read",
        json!({"uri": "kg://demo/canvas/fluxo/section/riscos"}),
    )
    .await;
    let doc: Value =
        serde_json::from_str(r["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(doc["revisao"], 1);
    assert_eq!(doc["secoes"].as_array().unwrap().len(), 1);
    assert_eq!(doc["secoes"][0]["id"], "riscos");
    let r = rpc(
        s,
        "resources/read",
        json!({"uri": "kg://demo/canvas/fluxo/section/nope"}),
    )
    .await;
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("riscos, fluxo"),
        "{r}"
    );
    let r = rpc(s, "resources/read", json!({"uri": "kg://demo/health"})).await;
    let health: Value =
        serde_json::from_str(r["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(health["nodes"], 2);
    // errors: bad URI (lists the formats), other project, missing item, missing uri
    let r = rpc(s, "resources/read", json!({"uri": "kg://demo/thing/x"})).await;
    assert_eq!(r["error"]["code"], -32602);
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Accepted formats")
    );
    let r = rpc(s, "resources/read", json!({"uri": "kg://other/node/x"})).await;
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does not exist"),
        "{r}"
    );
    let r = rpc(
        s,
        "resources/read",
        json!({"uri": "kg://demo/node/concept:nope"}),
    )
    .await;
    assert_eq!(r["error"]["data"]["code"], "NOT_FOUND");
    assert_eq!(
        rpc(s, "resources/read", json!({})).await["error"]["code"],
        -32602
    );
    let r = rpc(s, "resources/templates/list", json!({})).await;
    assert_eq!(
        r["result"]["resourceTemplates"].as_array().unwrap().len(),
        5
    );
    assert_eq!(r["result"]["templates"], r["result"]["resourceTemplates"]);
}

#[tokio::test]
async fn resources_list_is_paged() {
    let f = fixture().await;
    let kg = Kg::new(f.store.clone());
    let items: Vec<kg_core::ops::NewNode> = (0..230)
        .map(|i| node(&format!("Bulk {i:03}"), "bulk"))
        .collect();
    for chunk in items.chunks(50) {
        let ops: Vec<kg_engine::BatchOperation> = chunk
            .iter()
            .map(|n| {
                serde_json::from_value(json!({"op": "create_node", "type": "concept", "title": n.title, "summary": "bulk",
                    "sources": [{"kind": "conversation", "reference": "x"}], "isolatedAllowed": "bulk"}))
                .unwrap()
            })
            .collect();
        kg.record("demo", ops, &author(), false)
            .await
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    let first = rpc(&f.server, "resources/list", json!({})).await;
    assert_eq!(
        first["result"]["resources"].as_array().unwrap().len(),
        resources::PAGE
    );
    let cursor = first["result"]["nextCursor"].as_str().unwrap().to_string();
    let second = rpc(&f.server, "resources/list", json!({"cursor": cursor})).await;
    let rest = second["result"]["resources"].as_array().unwrap().len();
    assert_eq!(resources::PAGE + rest, 233); // 2 + 230 nodes + 1 canvas
    assert!(second["result"].get("nextCursor").is_none());
    let bad = rpc(&f.server, "resources/list", json!({"cursor": "abc"})).await;
    assert_eq!(bad["error"]["code"], -32602);
}

async fn next_notification(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Value>) -> Option<Value> {
    tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .ok()
        .flatten()
}

#[tokio::test]
async fn subscription_notifies_a_write_of_another_writer() {
    let f = fixture().await;
    let server = fixture_server(&f).with_poll_interval(Duration::from_millis(50));
    let mut rx = server.notifications();
    let uri = "kg://demo/canvas/fluxo";
    assert_eq!(
        rpc(&server, "resources/subscribe", json!({"uri": uri})).await["result"],
        json!({})
    );
    // another handle on the same store (as another process would be) updates the canvas
    let other = Kg::new(f.store.clone());
    other
        .canvas_update(
            "demo",
            "fluxo",
            &json!({"titulo": "Withdraw flow v2"}),
            Some(1),
            false,
            &author(),
            false,
        )
        .await
        .unwrap();
    let n = next_notification(&mut rx).await.expect("a notification");
    assert_eq!(n["method"], "notifications/resources/updated");
    assert_eq!(n["params"]["uri"], uri);
    assert_eq!(n["jsonrpc"], "2.0");
    // a write that leaves the subscribed content alone (but adds a node) is only list_changed
    other
        .add_node("demo", node("Fresh", "Another process wrote it"), &author())
        .await
        .unwrap();
    let n = next_notification(&mut rx).await.expect("list_changed");
    assert_eq!(n["method"], "notifications/resources/list_changed");
    // after unsubscribing, nothing more is announced
    assert_eq!(
        rpc(&server, "resources/unsubscribe", json!({"uri": uri})).await["result"],
        json!({})
    );
    other
        .canvas_update(
            "demo",
            "fluxo",
            &json!({"titulo": "Withdraw flow v3"}),
            Some(2),
            false,
            &author(),
            false,
        )
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(400), rx.recv())
            .await
            .is_err()
    );
}

/// A second server over the same store (the fixture's `server` field is not `Clone`).
fn fixture_server(f: &Fixture) -> Server {
    Server::with_env(
        Kg::new(f.store.clone()),
        f._dir.path().join("sub"),
        Env::default(),
    )
}

#[tokio::test]
async fn subscription_limit_refresh_and_errors() {
    let f = fixture().await;
    let s = &f.server;
    let uri = "kg://demo/node/concept:wallet";
    // subscribing to the same URI again is a refresh, never the 101st
    for _ in 0..120 {
        assert!(
            rpc(s, "resources/subscribe", json!({"uri": uri}))
                .await
                .get("error")
                .is_none()
        );
    }
    // every kind of URI is subscribable while it is readable
    let readable = [
        "kg://demo/node/concept:ledger",
        "kg://demo/health",
        "kg://demo/canvas/fluxo",
        "kg://demo/canvas/fluxo/section/riscos",
        "kg://demo/canvas/fluxo/section/fluxo",
        "kg://demo/edge/concept:wallet|depends-on|concept:ledger",
    ];
    for u in readable {
        assert!(
            rpc(s, "resources/subscribe", json!({"uri": u}))
                .await
                .get("error")
                .is_none(),
            "{u}"
        );
    }
    assert!(
        rpc(
            s,
            "resources/subscribe",
            json!({"uri": "kg://demo/node/concept:missing"})
        )
        .await
        .get("error")
        .is_some()
    );
    assert!(
        rpc(s, "resources/subscribe", json!({}))
            .await
            .get("error")
            .is_some()
    );
    s.hub.stop();
}

#[tokio::test]
async fn hub_refuses_the_subscription_over_the_limit() {
    let f = fixture().await;
    let kg = Kg::new(f.store.clone());
    let hub = resources::Hub::new();
    // fill the table with distinct readable URIs: one node per subscription
    let ops: Vec<kg_engine::BatchOperation> = (0..resources::MAX_SUBSCRIPTIONS)
        .map(|i| serde_json::from_value(json!({"op": "create_node", "type": "concept", "title": format!("Sub {i:03}"), "summary": "s",
            "sources": [{"kind": "conversation", "reference": "x"}], "isolatedAllowed": "x"})).unwrap())
        .collect();
    for chunk in ops.chunks(50) {
        kg.record("demo", chunk.to_vec(), &author(), false)
            .await
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    for i in 0..resources::MAX_SUBSCRIPTIONS {
        hub.subscribe(&kg, &format!("kg://demo/node/concept:sub-{i:03}"))
            .await
            .unwrap();
    }
    let e = hub
        .subscribe(&kg, "kg://demo/node/concept:wallet")
        .await
        .unwrap_err();
    assert!(e.message.contains("limit of 100 subscriptions"), "{e:?}");
    // refreshing one that exists is not a new subscription
    hub.subscribe(&kg, "kg://demo/node/concept:sub-000")
        .await
        .unwrap();
    // unsubscribing frees a slot
    hub.unsubscribe("kg://demo/node/concept:sub-000");
    hub.subscribe(&kg, "kg://demo/node/concept:wallet")
        .await
        .unwrap();
    hub.stop();
}

#[tokio::test]
async fn prompts_list_and_get() {
    let f = fixture().await;
    let s = &f.server;
    let r = rpc(s, "prompts/list", json!({})).await;
    let names: Vec<&str> = r["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "kg-comecar",
            "kg-registrar",
            "kg-explicar",
            "kg-revisar-canvas",
            "kg-explore",
            "kg-propose",
            "kg-apply",
            "kg-verify",
            "kg-archive"
        ]
    );
    let required: Vec<&str> = r["result"]["prompts"][0]["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["required"] == true)
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(required, ["descricao"]);

    let r = rpc(
        s,
        "prompts/get",
        json!({"name": "kg-comecar", "arguments": {"descricao": "wallet balances"}}),
    )
    .await;
    let m = r["result"]["messages"].as_array().unwrap();
    assert!(
        m[0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Começar uma tarefa")
    );
    assert!(
        m[0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Tarefa: wallet balances")
    );
    let attached: Vec<&Value> = m[1..]
        .iter()
        .filter(|x| x["content"]["type"] == "resource")
        .collect();
    assert!(!attached.is_empty(), "search results attached as resources");
    assert!(attached.iter().all(|x| {
        x["content"]["resource"]["uri"]
            .as_str()
            .unwrap()
            .starts_with("kg://demo/node/")
    }));
    // the tool names of the text exist on this server
    assert!(
        m[0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("kg_context")
    );

    let r = rpc(
        s,
        "prompts/get",
        json!({"name": "kg-revisar-canvas", "arguments": {"id": "fluxo"}}),
    )
    .await;
    let m = r["result"]["messages"].as_array().unwrap();
    assert!(
        m[0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Estado: atual")
    );
    assert_eq!(m[1]["content"]["resource"]["uri"], "kg://demo/canvas/fluxo");

    let r = rpc(
        s,
        "prompts/get",
        json!({"name": "kg-explicar", "arguments": {"assunto": "wallet", "nos": "concept:wallet"}}),
    )
    .await;
    let m = r["result"]["messages"].as_array().unwrap();
    assert!(
        m[0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Canvases que já citam o assunto: 1")
    );
    assert_eq!(
        m[1]["content"]["resource"]["uri"],
        "kg://demo/node/concept:wallet"
    );
    assert_eq!(m[2]["content"]["resource"]["uri"], "kg://demo/canvas/fluxo");

    let r = rpc(
        s,
        "prompts/get",
        json!({"name": "kg-registrar", "arguments": {"tarefa": "t1"}}),
    )
    .await;
    assert!(
        r["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Itens já gravados na tarefa t1: 0.")
    );

    let r = rpc(
        s,
        "prompts/get",
        json!({"name": "kg-verify", "arguments": {"pedido": "daily-limit", "harness": "codex"}}),
    )
    .await;
    let text = r["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(text.contains("Pedido do usuário: daily-limit") && !text.contains("{{harness}}"));

    for name in [
        "kg-comecar",
        "kg-registrar",
        "kg-explicar",
        "kg-revisar-canvas",
    ] {
        let r = rpc(s, "prompts/get", json!({"name": name, "arguments": {}})).await;
        assert!(
            r["error"]["message"]
                .as_str()
                .unwrap()
                .contains("required argument missing"),
            "{name}"
        );
    }
    assert_eq!(
        rpc(s, "prompts/get", json!({"name": "kg-nope"})).await["error"]["code"],
        -32602
    );
}

#[tokio::test]
async fn comecar_calls_out_expired_and_suspect_items() {
    let f = fixture().await;
    Kg::new(f.store.clone())
        .revalidate(
            "demo",
            "concept:ledger",
            kg_core::ReviewResult::Changed,
            &author(),
        )
        .await
        .unwrap();
    let r = rpc(
        &f.server,
        "prompts/get",
        json!({"name": "kg-comecar", "arguments": {"descricao": "wallet balances"}}),
    )
    .await;
    let text = r["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(
        text.contains("Atenção") && text.contains("concept:wallet (suspect)"),
        "{text}"
    );
}
