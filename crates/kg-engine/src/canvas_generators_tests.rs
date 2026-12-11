//! Ports of `tests/test_kg_canvas_geradores.py` (the generators run over a project built through the
//! engine; the graph vocabulary is the English one the import produces).

use kg_core::ops::{NewEdge, NewNode};
use kg_core::sources::parse_short;
use kg_core::{KgError, ReviewResult};
use serde_json::{Value, json};

use super::*;
use crate::WriteMeta;

fn meta() -> WriteMeta {
    WriteMeta {
        by: Some("tester".into()),
        session: Some("s-test".into()),
        ..Default::default()
    }
}

async fn base() -> (Kg, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    kg.create_project("demo", Some(dir.path().to_str().unwrap()), None)
        .await
        .unwrap();
    add(
        &kg,
        "service",
        "enginex-wallet",
        "Wallet",
        "Ledger financeiro da plataforma.",
        None,
    )
    .await;
    add(
        &kg,
        "business-rule",
        "saque-exige-kyc-aprovado",
        "Saque exige KYC aprovado",
        "Saque so com KYC.",
        None,
    )
    .await;
    kg.link(
        "demo",
        NewEdge {
            from: "service:enginex-wallet".into(),
            kind: "applies-rule".into(),
            to: "business-rule:saque-exige-kyc-aprovado".into(),
            description: "O serviço de saque valida o KYC antes de debitar o ledger.".into(),
            ..Default::default()
        },
        &meta(),
    )
    .await
    .unwrap();
    (kg, dir)
}

async fn add(kg: &Kg, kind: &str, slug: &str, title: &str, summary: &str, task: Option<&str>) {
    let mut m = meta();
    m.task = task.map(str::to_string);
    kg.add_node(
        "demo",
        NewNode {
            id: Some(format!("{kind}:{slug}")),
            kind: kind.into(),
            title: title.into(),
            summary: summary.into(),
            sources: vec![parse_short("conversation:test").unwrap()],
            ..Default::default()
        },
        &m,
    )
    .await
    .unwrap();
}

async fn gen_ok(kg: &Kg, p: Value) -> Value {
    kg.canvas_generate("demo", &p)
        .await
        .unwrap_or_else(|e| panic!("{e:?}"))
}

async fn gen_err(kg: &Kg, p: Value) -> KgError {
    kg.canvas_generate("demo", &p)
        .await
        .expect_err("should fail")
}

fn at(e: &KgError) -> (&str, &str) {
    (e.code.as_str(), e.path.as_deref().unwrap_or_default())
}

const WALLET: &str = "service:enginex-wallet";
const RULE: &str = "business-rule:saque-exige-kyc-aprovado";

/// The generated blocks make a document the canvas writer accepts.
async fn creates(kg: &Kg, blocks: &Value, nodes: &Value, cid: &str) {
    let doc = json!({"versao": 1, "titulo": "Com blocos gerados", "blocos": blocks, "nos": nodes});
    kg.canvas_create("demo", &doc, Some(cid), &meta(), false)
        .await
        .unwrap_or_else(|e| panic!("{e:?}"));
}

#[tokio::test]
async fn nodes_table_and_graph_block() {
    let (kg, _d) = base().await;
    let r = gen_ok(&kg, json!({"gerador": "nos", "nos": [WALLET, RULE]})).await;
    let [table, graph] = &r["blocos"].as_array().unwrap()[..] else {
        panic!("two blocks")
    };
    assert_eq!(
        (table["id"].as_str(), table["tipo"].as_str()),
        (Some("nos-tabela"), Some("tabela"))
    );
    assert_eq!(
        (graph["id"].as_str(), graph["tipo"].as_str()),
        (Some("nos-grafo"), Some("grafo"))
    );
    assert_eq!(
        table["colunas"],
        json!(["Título", "Tipo", "Resumo", "Status"])
    );
    assert_eq!(table["linhas"][0][0], "Wallet");
    assert_eq!(table["linhas"][1][1], "business-rule");
    assert!(
        table["linhas"][0][2]
            .as_str()
            .unwrap()
            .contains("Ledger financeiro")
    );
    assert_eq!(graph["nos"], json!([WALLET, RULE]));
    assert_eq!(r["nos"], json!([WALLET, RULE]));
    assert_eq!(r["warnings"], json!([]));
    assert_eq!(
        (r["generator"].as_str(), r["prefix"].as_str()),
        (Some("nos"), Some("nos"))
    );
    creates(&kg, &r["blocos"], &r["nos"], "com-gerado").await;
}

#[tokio::test]
async fn five_ids_five_rows_and_english_parameter_names() {
    let (kg, _d) = base().await;
    let mut ids = vec![WALLET.to_string(), RULE.to_string()];
    for i in 0..3 {
        add(
            &kg,
            "concept",
            &format!("n{i}"),
            &format!("N{i}"),
            "r",
            None,
        )
        .await;
        ids.push(format!("concept:n{i}"));
    }
    let r = gen_ok(
        &kg,
        json!({"generator": "nos", "nodes": ids, "prefix": "q"}),
    )
    .await;
    assert_eq!(r["blocos"][0]["linhas"].as_array().unwrap().len(), 5);
    assert_eq!(r["blocos"][1]["nos"], json!(ids));
    assert_eq!(r["blocos"][0]["id"], "q-tabela");
    creates(&kg, &r["blocos"], &json!(ids), "cinco").await;
}

#[tokio::test]
async fn obsolete_node_warns_and_is_not_verified() {
    let (kg, _d) = base().await;
    kg.revalidate("demo", WALLET, ReviewResult::Invalid, &meta())
        .await
        .unwrap();
    let (g, _) = kg.graph("demo").await.unwrap();
    assert_eq!(
        g.node(WALLET).unwrap().cycle.status,
        kg_core::Status::Obsolete
    );
    let r = gen_ok(&kg, json!({"gerador": "nos", "nos": [WALLET, RULE]})).await;
    assert_eq!(r["warnings"][0]["level"], "generator");
    let m = r["warnings"][0]["message"].as_str().unwrap();
    assert!(m.contains(&format!("{WALLET} (obsolete)")), "{m}");
    assert!(!m.contains(RULE));
    assert_eq!(r["blocos"][0]["linhas"][0][3], "obsoleto");
    let rel = gen_ok(&kg, json!({"gerador": "relacoes", "no": WALLET})).await;
    let centre = rel["blocos"][0]["nos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["no"] == WALLET)
        .unwrap();
    assert_eq!(centre["procedencia"], "inferido");
    assert!(
        rel["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["message"].as_str().unwrap().contains("obsolete"))
    );
}

#[tokio::test]
async fn prefix_avoids_collisions_cards_and_title() {
    let (kg, _d) = base().await;
    let a = gen_ok(
        &kg,
        json!({"gerador": "nos", "nos": [WALLET], "prefixo": "a"}),
    )
    .await;
    let b = gen_ok(&kg, json!({"gerador": "nos", "nos": [RULE], "prefixo": "b", "cartoes": true, "titulo": "Regras"})).await;
    let ids: Vec<&str> = b["blocos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["b-tabela", "b-cartoes", "b-grafo"]);
    assert_eq!(b["blocos"][0]["titulo"], "Regras");
    assert_eq!(b["blocos"][1]["itens"][0]["no"], RULE);
    let both: Vec<Value> = a["blocos"]
        .as_array()
        .unwrap()
        .iter()
        .chain(b["blocos"].as_array().unwrap())
        .cloned()
        .collect();
    creates(&kg, &json!(both), &json!([WALLET, RULE]), "dois").await;
    let e = gen_err(
        &kg,
        json!({"gerador": "nos", "nos": [WALLET], "prefixo": "Inválido!"}),
    )
    .await;
    assert_eq!(at(&e), ("DSL_ESQUEMA_INVALIDO", "prefixo"));
}

#[tokio::test]
async fn missing_node_points_at_the_item() {
    let (kg, _d) = base().await;
    let e = gen_err(
        &kg,
        json!({"gerador": "nos", "nos": [WALLET, "service:nao-existe"]}),
    )
    .await;
    assert_eq!(at(&e), ("DSL_REFERENCIA_INVALIDA", "nos[1]"));
    assert!(e.hint.is_some());
    assert_eq!(
        gen_err(&kg, json!({"gerador": "nos", "nos": []}))
            .await
            .path
            .as_deref(),
        Some("nos")
    );
    assert_eq!(
        gen_err(&kg, json!({"gerador": "nos", "nos": ["sem-formato"]}))
            .await
            .path
            .as_deref(),
        Some("nos[0]")
    );
}

#[tokio::test]
async fn unknown_generator_and_parameters() {
    let (kg, _d) = base().await;
    let e = gen_err(&kg, json!({"gerador": "nada"})).await;
    assert_eq!(at(&e), ("DSL_ESQUEMA_INVALIDO", "gerador"));
    assert!(e.hint.unwrap().contains("nos"));
    let e = gen_err(
        &kg,
        json!({"gerador": "nos", "nos": [WALLET], "tarefa": "x"}),
    )
    .await;
    assert_eq!(e.path.as_deref(), Some("tarefa"));
    assert!(e.hint.unwrap().contains("Accepted parameters"));
    // English spelling of an unknown parameter for the generator is named the canonical way
    let e = gen_err(
        &kg,
        json!({"generator": "nos", "nodes": [WALLET], "task": "x"}),
    )
    .await;
    assert_eq!(e.path.as_deref(), Some("tarefa"));
    let e = gen_err(&kg, json!([1])).await;
    assert_eq!(at(&e), ("DSL_ESQUEMA_INVALIDO", ""));
}

#[tokio::test]
async fn relations_diagram_with_descriptions_and_provenance() {
    let (kg, _d) = base().await;
    let r = gen_ok(&kg, json!({"gerador": "relacoes", "no": WALLET})).await;
    let d = &r["blocos"][0];
    assert_eq!(
        (d["id"].as_str(), d["tipo"].as_str()),
        (Some("relacoes-diagrama"), Some("diagrama"))
    );
    let ids: std::collections::HashSet<&str> = d["nos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["no"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [WALLET, RULE].into());
    let centre = d["nos"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["no"] == WALLET)
        .unwrap();
    assert_eq!(
        (&centre["importancia"], &centre["procedencia"]),
        (&json!("primaria"), &json!("verificado"))
    );
    let edges = d["arestas"].as_array().unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(
        edges[0]["rotulo"],
        "O serviço de saque valida o KYC antes de debitar o ledger."
    );
    assert!(
        edges[0]["detalhes"]
            .as_str()
            .unwrap()
            .contains("applies-rule")
    );
    assert_eq!(edges[0]["procedencia"], "inferido", "edge without a source");
    assert_eq!(r["nos"][0], WALLET);
    creates(&kg, &r["blocos"], &r["nos"], "rel").await;
}

#[tokio::test]
async fn two_hops_and_edge_with_source() {
    let (kg, _d) = base().await;
    add(&kg, "concept", "kyc", "KYC", "Verificação.", None).await;
    kg.link(
        "demo",
        NewEdge {
            from: RULE.into(),
            kind: "related-to".into(),
            to: "concept:kyc".into(),
            description: "A regra depende do KYC.".into(),
            sources: vec![parse_short("conversation:y").unwrap()],
            ..Default::default()
        },
        &meta(),
    )
    .await
    .unwrap();
    let one = gen_ok(&kg, json!({"gerador": "relacoes", "no": WALLET})).await;
    let two = gen_ok(
        &kg,
        json!({"gerador": "relacoes", "no": WALLET, "profundidade": 2, "prefixo": "r2"}),
    )
    .await;
    assert_eq!(one["blocos"][0]["nos"].as_array().unwrap().len(), 2);
    assert_eq!(two["blocos"][0]["nos"].as_array().unwrap().len(), 3);
    let provs: std::collections::HashSet<&str> = two["blocos"][0]["arestas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["procedencia"].as_str().unwrap())
        .collect();
    assert_eq!(provs, ["inferido", "verificado"].into());
    assert!(
        two["blocos"][0]["nos"]
            .as_array()
            .unwrap()
            .iter()
            .chain(two["blocos"][0]["arestas"].as_array().unwrap())
            .all(|i| i["id"].as_str().unwrap().starts_with("r2-"))
    );
    creates(
        &kg,
        &json!([one["blocos"][0], two["blocos"][0]]),
        &json!([WALLET]),
        "dois-diag",
    )
    .await;
}

#[tokio::test]
async fn edge_limit_prefers_specific_kinds_and_warns() {
    let (kg, _d) = base().await;
    for i in 0..3 {
        add(
            &kg,
            "concept",
            &format!("c{i}"),
            &format!("C{i}"),
            "r",
            None,
        )
        .await;
        kg.link(
            "demo",
            NewEdge {
                from: WALLET.into(),
                kind: "related-to".into(),
                to: format!("concept:c{i}"),
                description: format!("liga c{i}"),
                ..Default::default()
            },
            &meta(),
        )
        .await
        .unwrap();
    }
    let r = kg
        .canvas_generate_with(
            "demo",
            &json!({"gerador": "relacoes", "no": WALLET}),
            Limits {
                edges: 2,
                events: EVENT_LIMIT,
            },
            time::now(),
        )
        .await
        .unwrap();
    let d = &r["blocos"][0];
    assert_eq!(d["arestas"].as_array().unwrap().len(), 2);
    let details: String = d["arestas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["detalhes"].as_str().unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        details.contains("applies-rule"),
        "specific kind before related-to"
    );
    assert_eq!(
        d["nos"].as_array().unwrap().len(),
        3,
        "nodes without a kept edge leave the diagram"
    );
    assert_eq!(
        (
            r["warnings"][0]["level"].as_str(),
            r["warnings"][0]["path"].as_str()
        ),
        (Some("generator"), Some("profundidade"))
    );
    let m = r["warnings"][0]["message"].as_str().unwrap();
    assert!(m.contains("4 relations"), "{m}");
}

#[tokio::test]
async fn relations_parameter_errors() {
    let (kg, _d) = base().await;
    assert_eq!(
        gen_err(
            &kg,
            json!({"gerador": "relacoes", "no": "service:nao-existe"})
        )
        .await
        .code,
        "DSL_REFERENCIA_INVALIDA"
    );
    assert_eq!(
        gen_err(
            &kg,
            json!({"gerador": "relacoes", "no": WALLET, "profundidade": 3})
        )
        .await
        .path
        .as_deref(),
        Some("profundidade")
    );
    assert_eq!(
        gen_err(&kg, json!({"gerador": "relacoes"}))
            .await
            .path
            .as_deref(),
        Some("no")
    );
}

fn data() -> Value {
    json!({"gerador": "dados", "colunas": ["Suíte", "Base", "Candidato"],
        "linhas": [["wallet", 312, 298.5], ["user", 140, 150]], "unidade": "s"})
}

fn with(mut base: Value, k: &str, v: Value) -> Value {
    base[k] = v;
    base
}

#[tokio::test]
async fn data_table_and_bar_chart() {
    let (kg, _d) = base().await;
    let r = gen_ok(&kg, with(data(), "titulo", json!("Duração por suíte"))).await;
    let (table, chart) = (&r["blocos"][0], &r["blocos"][1]);
    assert_eq!(
        table["linhas"],
        json!([["wallet", 312, 298.5], ["user", 140, 150]])
    );
    assert_eq!(table["legenda"], "Unidade: s");
    assert_eq!(
        (chart["tipo"].as_str(), chart["padrao"].as_str()),
        (Some("visual"), Some("barras"))
    );
    let d = &chart["dados"];
    assert_eq!(
        (&d["categorias"], &d["unidade"]),
        (&json!(["wallet", "user"]), &json!("s"))
    );
    assert_eq!(d["series"][0]["rotulo"], "Base");
    assert_eq!(d["series"][0]["valores"], json!([312, 140]));
    assert_eq!(d["series"][1]["valores"], json!([298.5, 150]));
    assert_eq!(d["series"][0]["procedencia"], "inferido");
    creates(&kg, &r["blocos"], &json!([]), "dados").await;
}

#[tokio::test]
async fn data_lines_none_and_sources() {
    let (kg, _d) = base().await;
    let r = gen_ok(
        &kg,
        with(
            with(data(), "grafico", json!("linhas")),
            "fontes",
            json!(["doc:README.md"]),
        ),
    )
    .await;
    assert_eq!(r["blocos"][1]["padrao"], "linhas");
    assert_eq!(r["fontes"], json!(["doc:README.md"]));
    assert_eq!(
        r["blocos"][1]["dados"]["series"][0]["procedencia"],
        "verificado"
    );
    let only = gen_ok(&kg, with(data(), "grafico", json!("nenhum"))).await;
    assert_eq!(only["blocos"].as_array().unwrap().len(), 1);
    let hyp = gen_ok(&kg, with(data(), "procedencia", json!("hipotetico"))).await;
    assert_eq!(
        hyp["blocos"][1]["dados"]["series"][0]["procedencia"],
        "hipotetico"
    );
    let en = gen_ok(&kg, json!({"generator": "dados", "columns": ["a", "b"], "rows": [["x", 1]], "unit": "ms", "chart": "barras"})).await;
    assert_eq!(en["blocos"][0]["legenda"], "Unidade: ms");
}

#[tokio::test]
async fn non_numeric_cell_fails_with_hint() {
    let (kg, _d) = base().await;
    let e = gen_err(
        &kg,
        with(
            data(),
            "linhas",
            json!([["wallet", 312, 298], ["user", "312 s", 150]]),
        ),
    )
    .await;
    assert_eq!(at(&e), ("DSL_ESQUEMA_INVALIDO", "linhas[1][1]"));
    assert!(e.hint.unwrap().contains("unit apart"));
    assert_eq!(
        gen_err(&kg, with(data(), "linhas", json!([["a", true, 1]])))
            .await
            .path
            .as_deref(),
        Some("linhas[0][1]")
    );
}

#[tokio::test]
async fn limits_are_checked_before_the_cells() {
    let (kg, _d) = base().await;
    let many: Vec<Value> = (0..13)
        .map(|i| json!([format!("c{i}"), "x", "y"]))
        .collect();
    let e = gen_err(&kg, with(data(), "linhas", json!(many))).await;
    assert_eq!(
        at(&e),
        ("DSL_LIMITE_EXCEDIDO", "linhas"),
        "limit before the invalid value"
    );
    let over: Vec<Value> = (0..101).map(|i| json!([format!("c{i}"), 1, 1])).collect();
    let e = gen_err(
        &kg,
        with(
            with(data(), "grafico", json!("nenhum")),
            "linhas",
            json!(over),
        ),
    )
    .await;
    assert_eq!(at(&e), ("DSL_LIMITE_EXCEDIDO", "linhas"));
    let e = gen_err(&kg, with(data(), "linhas", json!([["a", 1e12, 1]]))).await;
    assert_eq!(at(&e), ("DSL_LIMITE_EXCEDIDO", "linhas[0][1]"));
    assert_eq!(
        gen_err(&kg, with(data(), "linhas", json!([["x".repeat(81), 1, 1]])))
            .await
            .path
            .as_deref(),
        Some("linhas[0][0]")
    );
    let e = gen_err(
        &kg,
        with(data(), "colunas", json!(["a", "b", "c", "d", "e", "f"])),
    )
    .await;
    assert_eq!(at(&e), ("DSL_LIMITE_EXCEDIDO", "colunas"));
}

#[tokio::test]
async fn quality_warnings_of_the_generated_blocks() {
    let (kg, _d) = base().await;
    let rows: Vec<Value> = (0..4)
        .map(|i| json!([format!("c{}", i % 2), i, i]))
        .collect();
    let r = gen_ok(
        &kg,
        with(
            with(data(), "linhas", json!(rows)),
            "grafico",
            json!("nenhum"),
        ),
    )
    .await;
    assert_eq!(r["warnings"], json!([]));
    let r = gen_ok(
        &kg,
        with(data(), "linhas", json!([["a", 1, 2], ["a", 3, 4]])),
    )
    .await;
    assert!(
        r["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["level"] == "quality"),
        "{:?}",
        r["warnings"]
    );
}

#[tokio::test]
async fn data_shape_and_limits() {
    let (kg, _d) = base().await;
    assert_eq!(
        gen_err(&kg, with(data(), "linhas", json!([["a", 1]])))
            .await
            .path
            .as_deref(),
        Some("linhas[0]")
    );
    assert_eq!(
        gen_err(&kg, with(data(), "colunas", json!(["só"])))
            .await
            .path
            .as_deref(),
        Some("colunas")
    );
    assert_eq!(
        gen_err(&kg, with(data(), "grafico", json!("pizza")))
            .await
            .path
            .as_deref(),
        Some("grafico")
    );
    let e = gen_err(
        &kg,
        with(
            with(data(), "grafico", json!("linhas")),
            "linhas",
            json!([["a", 1, 2]]),
        ),
    )
    .await;
    assert_eq!(
        at(&e),
        ("DSL_LIMITE_EXCEDIDO", "linhas"),
        "lines need 2+ points"
    );
}

#[tokio::test]
async fn timeline_creation_and_revalidations_of_the_task() {
    let (kg, _d) = base().await;
    add(&kg, "concept", "a", "A", "r", Some("ie-1")).await;
    add(&kg, "concept", "b", "B", "r", Some("ie-1")).await;
    let mut m = meta();
    m.note = Some("conferido".into());
    kg.revalidate("demo", "concept:a", ReviewResult::Unchanged, &m)
        .await
        .unwrap();
    let r = gen_ok(
        &kg,
        json!({"gerador": "linha-tempo-tarefa", "tarefa": "ie-1"}),
    )
    .await;
    let b = &r["blocos"][0];
    assert_eq!(
        (b["id"].as_str(), b["padrao"].as_str(), r["tag"].as_str()),
        (
            Some("linha-tempo-tarefa-linha-tempo"),
            Some("linha-tempo"),
            Some("task-ie-1")
        )
    );
    let ev = b["dados"]["eventos"].as_array().unwrap();
    let labels: Vec<&str> = ev.iter().map(|e| e["rotulo"].as_str().unwrap()).collect();
    assert_eq!(
        labels,
        ["Criação: A", "Criação: B", "Revalidação (inalterado): A"]
    );
    assert!(ev[0]["quando"].as_str().unwrap().ends_with(" UTC"));
    assert!(ev[0]["detalhes"].as_str().unwrap().contains("por tester"));
    assert!(ev[2]["detalhes"].as_str().unwrap().contains("conferido"));
    assert!(ev[2]["detalhes"].as_str().unwrap().contains("s-test"));
    assert!(ev.iter().all(|e| e["procedencia"] == "verificado"));
    let mut nodes: Vec<&str> = r["nos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    nodes.sort();
    assert_eq!(nodes, ["concept:a", "concept:b"]);
    assert_eq!(b["titulo"], "Registros da tarefa ie-1");
    creates(&kg, &r["blocos"], &r["nos"], "linha").await;
}

#[tokio::test]
async fn timeline_cut_with_more_creations_than_the_limit() {
    let (kg, _d) = base().await;
    for i in 0..3 {
        add(
            &kg,
            "concept",
            &format!("c{i}"),
            &format!("C{i}"),
            "r",
            Some("t"),
        )
        .await;
    }
    let r = kg
        .canvas_generate_with(
            "demo",
            &json!({"gerador": "linha-tempo-tarefa", "tarefa": "t"}),
            Limits {
                edges: EDGE_LIMIT,
                events: 2,
            },
            time::now(),
        )
        .await
        .unwrap();
    assert_eq!(
        r["blocos"][0]["dados"]["eventos"].as_array().unwrap().len(),
        2
    );
    assert!(
        r["warnings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("1 records omitted")
    );
    assert!(
        r["warnings"][0]["hint"]
            .as_str()
            .unwrap()
            .contains("1 oldest creations")
    );
}

#[tokio::test]
async fn timeline_cut_keeps_creations_and_drops_revalidations() {
    let (kg, _d) = base().await;
    add(&kg, "concept", "a", "A", "r", Some("t")).await;
    for _ in 0..3 {
        kg.revalidate("demo", "concept:a", ReviewResult::Unchanged, &meta())
            .await
            .unwrap();
    }
    let r = kg
        .canvas_generate_with(
            "demo",
            &json!({"gerador": "linha-tempo-tarefa", "tarefa": "t"}),
            Limits {
                edges: EDGE_LIMIT,
                events: 2,
            },
            time::now(),
        )
        .await
        .unwrap();
    let ev = r["blocos"][0]["dados"]["eventos"].as_array().unwrap();
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0]["rotulo"], "Criação: A");
    assert!(
        r["warnings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("2 records omitted")
    );
}

#[tokio::test]
async fn timeline_flags_obsolete_nodes() {
    let (kg, _d) = base().await;
    add(&kg, "concept", "a", "A", "r", Some("t")).await;
    for _ in 0..3 {
        kg.revalidate("demo", "concept:a", ReviewResult::Invalid, &meta())
            .await
            .unwrap();
    }
    let r = gen_ok(&kg, json!({"gerador": "linha-tempo-tarefa", "tarefa": "t"})).await;
    assert!(r["warnings"].as_array().unwrap().iter().any(|a| {
        a["message"]
            .as_str()
            .unwrap()
            .contains("concept:a (obsolete)")
    }));
    let ev = r["blocos"][0]["dados"]["eventos"].as_array().unwrap();
    assert!(
        ev.iter()
            .all(|e| e["detalhes"].as_str().unwrap().contains("nó obsoleto")
                && e["procedencia"] == "inferido")
    );
}

#[tokio::test]
async fn timeline_without_nodes() {
    let (kg, _d) = base().await;
    let e = gen_err(
        &kg,
        json!({"gerador": "linha-tempo-tarefa", "tarefa": "inexistente"}),
    )
    .await;
    assert_eq!(at(&e), ("DSL_REFERENCIA_INVALIDA", "tarefa"));
    assert_eq!(
        gen_err(&kg, json!({"gerador": "linha-tempo-tarefa"}))
            .await
            .path
            .as_deref(),
        Some("tarefa")
    );
}

fn model_source() -> Value {
    json!({"versao": 1, "titulo": "Medidas", "nos": [WALLET], "tags": ["x"], "tema": "grafite", "blocos": [
        {"id": "m", "tipo": "metrica", "rotulo": "Duração", "valor": 312, "contexto": "p95", "tendencia": "baixa"},
        {"id": "t", "tipo": "tabela", "colunas": ["Suíte", "s"], "linhas": [["wallet", 312]]},
        {"id": "g", "tipo": "visual", "padrao": "barras", "dados": {"categorias": ["a", "b"], "unidade": "s", "series": [
            {"id": "s1", "rotulo": "Base", "valores": [1, 2], "procedencia": "verificado"}]}},
        {"id": "d", "tipo": "diagrama", "nos": [{"id": "api", "rotulo": "API", "no": WALLET}, {"id": "db", "rotulo": "DB"}],
         "arestas": [{"de": "api", "para": "db", "rotulo": "grava"}]},
        {"id": "ar", "tipo": "arvore", "raiz": {"rotulo": "raiz", "filhos": [{"rotulo": "f"}]}}],
        "roteiro": {"cenas": [{"id": "c", "passos": [{"id": "p1", "explicacao": "A API grava.", "operacoes": [
            {"op": "revelar", "alvo": {"bloco": "d", "no": "api"}}]}]}]}})
}

#[tokio::test]
async fn model_keeps_structure_and_replaces_content_with_markers() {
    let (kg, _d) = base().await;
    kg.canvas_create("demo", &model_source(), Some("medidas"), &meta(), false)
        .await
        .unwrap();
    let r = gen_ok(&kg, json!({"gerador": "modelo", "canvas": "medidas"})).await;
    assert_eq!(
        (r["generator"].as_str(), r["canvas"].as_str()),
        (Some("modelo"), Some("medidas"))
    );
    assert!(r["prefix"].is_null());
    let b: std::collections::HashMap<&str, &Value> = r["blocos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["id"].as_str().unwrap(), x))
        .collect();
    assert!(
        b["m"]["valor"]
            .as_str()
            .unwrap()
            .starts_with("[[preencher: blocos[0].valor — valor numérico (original: 312)")
    );
    assert_eq!(b["m"]["tendencia"], "baixa");
    assert!(b["t"]["colunas"][0].as_str().unwrap().starts_with("[["));
    assert!(
        b["t"]["linhas"][0][1]
            .as_str()
            .unwrap()
            .starts_with("[[preencher: blocos[1].linhas[0][1] — valor numérico")
    );
    assert!(
        b["g"]["dados"]["series"][0]["valores"][1]
            .as_str()
            .unwrap()
            .starts_with("[[preencher")
    );
    assert_eq!(b["g"]["padrao"], "barras");
    assert_eq!(b["g"]["dados"]["series"][0]["id"], "s1");
    assert_eq!(b["g"]["dados"]["series"][0]["procedencia"], "verificado");
    assert_eq!(
        b["d"]["arestas"][0]["de"], "api",
        "internal references are kept"
    );
    assert!(
        b["d"]["nos"][0]["no"]
            .as_str()
            .unwrap()
            .starts_with("[[preencher"),
        "graph node of the source is not inherited"
    );
    assert!(
        b["ar"]["raiz"]["rotulo"]
            .as_str()
            .unwrap()
            .starts_with("[[preencher")
    );
    let step = &r["topo"]["roteiro"]["cenas"][0]["passos"][0];
    assert_eq!(
        step["operacoes"][0]["alvo"],
        json!({"bloco": "d", "no": "api"})
    );
    assert!(
        step["explicacao"]
            .as_str()
            .unwrap()
            .starts_with("[[preencher")
    );
    for f in ["nos", "fontes", "tags"] {
        assert!(r["topo"].get(f).is_none(), "{f}");
    }
    assert_eq!(r["topo"]["tema"], "grafite");
    assert!(
        r["topo"]["titulo"]
            .as_str()
            .unwrap()
            .starts_with("[[preencher: titulo")
    );
    let n = canvas_dsl::markers(&json!({"blocos": r["blocos"], "topo": r["topo"]}), "").len();
    assert_eq!(
        r["marcadores"].as_u64().unwrap() as usize,
        n + canvas_dsl::markers(&json!({"canvas": r["canvas"]}), "").len()
    );
    assert!(
        r["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["path"] == "nos")
    );
    // a document with markers is refused until they are filled
    let skeleton = json!({"versao": 1, "titulo": r["topo"]["titulo"], "blocos": r["blocos"]});
    let e = kg
        .canvas_create("demo", &skeleton, Some("irmao"), &meta(), false)
        .await
        .unwrap_err();
    assert_eq!(e.code, "DSL_MARCADOR_PENDENTE");
}

#[tokio::test]
async fn model_errors() {
    let (kg, _d) = base().await;
    let e = gen_err(&kg, json!({"gerador": "modelo", "canvas": "nao-existe"})).await;
    assert_eq!(at(&e), ("DSL_REFERENCIA_INVALIDA", "canvas"));
    assert_eq!(
        gen_err(&kg, json!({"gerador": "modelo"}))
            .await
            .path
            .as_deref(),
        Some("canvas")
    );
    kg.canvas_create("demo", &model_source(), Some("medidas"), &meta(), false)
        .await
        .unwrap();
    assert_eq!(
        gen_err(
            &kg,
            json!({"gerador": "modelo", "canvas": "medidas", "prefixo": "x"})
        )
        .await
        .path
        .as_deref(),
        Some("prefixo")
    );
}

#[tokio::test]
async fn generate_writes_nothing() {
    let (kg, _d) = base().await;
    let before = kg.project("demo").await.unwrap().revision;
    gen_ok(&kg, json!({"gerador": "nos", "nos": [WALLET]})).await;
    assert_eq!(kg.project("demo").await.unwrap().revision, before);
    assert!(kg.canvases("demo").await.unwrap().is_empty());
}

// ------------------------------------------------------------------ differential against the Python generators

fn repo() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Runs the legacy `canvas_geradores.gerar` for each case in a scratch workspace holding `canvases`
/// (id → document) and an empty graph. Each result is `{"ok": ...}` or `{"error": [code, path]}`.
fn python_generate(cases: &Value, canvases: &[(String, Value)]) -> Vec<Value> {
    let work = tempfile::tempdir().unwrap();
    let data = work.path().join("data/teste");
    std::fs::create_dir_all(data.join("canvas")).unwrap();
    std::fs::copy(
        repo().join("knowledge/schema.json"),
        data.join("schema.json"),
    )
    .unwrap();
    for (id, doc) in canvases {
        std::fs::write(data.join(format!("canvas/{id}.json")), doc.to_string()).unwrap();
    }
    let script = r#"
import json, sys
sys.path.insert(0, sys.argv[1] + "/scripts")
from kglib import armazenamento, canvas_geradores
from kglib.canvas_dsl import ErroDSL
raiz = armazenamento.raiz_workspace()
schema = armazenamento.carregar_schema(raiz)
out = []
for p in json.load(sys.stdin):
    try:
        out.append({"ok": canvas_geradores.gerar(raiz, schema, p)})
    except ErroDSL as e:
        out.append({"error": [e.codigo, e.caminho]})
print(json.dumps(out))
"#;
    let mut child = std::process::Command::new("python3")
        .args(["-I", "-c", script, repo().to_str().unwrap()])
        .env("KG_RAIZ", work.path())
        .env("KG_REPO", work.path())
        .env("KG_PROJETO", "teste")
        .env("KG_AGENTE", "teste")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), cases.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn stored(id: &str, doc: &Value) -> (String, Value) {
    (id.to_string(), doc.clone())
}

#[tokio::test]
async fn differential_data_and_model_generators_match_python() {
    let fixtures = repo().join("tests/fixtures/canvas");
    let mut canvases = Vec::new();
    for name in [
        "benchmark-wallet",
        "nucleo",
        "visuais",
        "graficos",
        "coreografia",
        "leitura",
        "norma",
    ] {
        let doc: Value = serde_json::from_str(
            &std::fs::read_to_string(fixtures.join(format!("{name}.json"))).unwrap(),
        )
        .unwrap();
        canvases.push(stored(name, &doc));
    }
    let mut cases = vec![
        data(),
        with(data(), "grafico", json!("linhas")),
        with(data(), "grafico", json!("nenhum")),
        with(
            with(data(), "fontes", json!(["doc:README.md"])),
            "titulo",
            json!("  Título  "),
        ),
        with(
            data(),
            "linhas",
            json!([["wallet", 312, 298], ["user", "312 s", 150]]),
        ),
        with(data(), "linhas", json!([["a", 1e12, 1]])),
        with(data(), "linhas", json!([["a", 1, 2], ["a", 3, 4]])),
        with(data(), "colunas", json!(["a", "b", "c", "d", "e", "f"])),
        with(data(), "prefixo", json!("dois")),
        json!({"gerador": "dados", "colunas": ["Suíte", "Suíte", "x"], "linhas": [["a", 1, 2]]}),
        json!({"gerador": "dados", "colunas": ["a", "b"], "linhas": [[312, 1], [1.5, 2]]}),
        json!({"gerador": "nada"}),
        json!({"gerador": "dados", "colunas": ["a", "b"], "linhas": [["x", 1]], "tarefa": "x"}),
    ];
    for (id, _) in &canvases {
        cases.push(json!({"gerador": "modelo", "canvas": id}));
    }
    cases.push(json!({"gerador": "modelo", "canvas": "nao-existe"}));
    cases.push(json!({"gerador": "modelo", "canvas": "nucleo", "prefixo": "x"}));
    cases.push(json!({"gerador": "modelo"}));
    let python = python_generate(&json!(cases), &canvases);
    let (kg, _d) = base().await;
    for (id, doc) in &canvases {
        kg.store()
            .put_document(
                "demo",
                "legacy/canvas",
                &format!("canvas/{id}.json"),
                "application/json",
                &doc.to_string(),
            )
            .await
            .unwrap();
    }
    for (case, py) in cases.iter().zip(&python) {
        match (kg.canvas_generate("demo", case).await, py) {
            (Ok(rust), py) => {
                let py = py["ok"]
                    .as_object()
                    .unwrap_or_else(|| panic!("python failed for {case}: {py}"));
                for key in [
                    "blocos",
                    "secoes",
                    "topo",
                    "marcadores",
                    "fontes",
                    "canvas",
                    "nos",
                    "tag",
                ] {
                    assert_eq!(rust.get(key), py.get(key), "{key} of {case}");
                }
                assert_eq!(rust["generator"], py["gerador"], "{case}");
                assert_eq!(rust["prefix"], py["prefixo"], "{case}");
                // warnings: same level (translated) and path, in the same order
                let shape = |w: &Value, level: &str, path: &str| {
                    let l = w[level].as_str().unwrap().to_string();
                    let l = match l.as_str() {
                        "qualidade" => "quality".to_string(),
                        "gerador" => "generator".to_string(),
                        _ => l,
                    };
                    (l, w[path].as_str().unwrap().to_string())
                };
                let rw: Vec<_> = rust["warnings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|w| shape(w, "level", "path"))
                    .collect();
                let pw: Vec<_> = py["avisos"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|w| shape(w, "nivel", "caminho"))
                    .collect();
                assert_eq!(rw, pw, "warnings of {case}");
            }
            (Err(e), py) => {
                let pair = py["error"]
                    .as_array()
                    .unwrap_or_else(|| panic!("rust failed for {case}: {e:?}; python {py}"));
                let (code, path) = (&pair[0], &pair[1]);
                assert_eq!(
                    (e.code.as_str(), e.path.as_deref().unwrap_or_default()),
                    (code.as_str().unwrap(), path.as_str().unwrap()),
                    "{case}"
                );
            }
        }
    }
}
