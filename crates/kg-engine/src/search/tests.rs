//! Cases of the legacy `test_kg_busca_motor.py` plus the Rust-only parts (index cache, canvases
//! through the store, filters on authors, repositories and tasks).

use super::corpus::{CanvasSection, CanvasText, tokens};
use super::ranking::{distance, round4};
use super::*;
use kg_core::time::parse;
use serde_json::{Value, json};

fn cycle(status: &str, level: u32) -> Value {
    json!({"createdAt": "2026-01-01T00:00:00Z", "validatedAt": "2026-01-01T00:00:00Z",
           "nextReviewAt": "2026-02-01T00:00:00Z", "level": level, "stableStreak": 0, "reviews": 0,
           "status": status, "history": []})
}

#[allow(clippy::too_many_arguments)]
fn node(
    id: &str,
    title: &str,
    summary: &str,
    tags: &[&str],
    aliases: &[&str],
    level: u32,
    status: &str,
    domain: Option<&str>,
) -> Node {
    let kind = id.split(':').next().unwrap();
    let mut v = json!({"id": id, "type": kind, "title": title, "summary": summary, "tags": tags,
                       "aliases": aliases, "cycle": cycle(status, level),
                       "sources": [{"kind": "conversation", "reference": "t"}]});
    if let Some(d) = domain {
        v["domain"] = json!(d);
    }
    serde_json::from_value(v).unwrap()
}

fn edge(from: &str, to: &str, description: &str, status: &str) -> kg_core::Edge {
    serde_json::from_value(json!({"id": format!("{from}|depends-on|{to}"), "from": from, "to": to,
        "type": "depends-on", "description": description, "proximity": 0.5, "cycle": cycle(status, 0)})).unwrap()
}

fn graph() -> Graph {
    Graph {
        nodes: vec![
            node(
                "service:enginex-wallet",
                "enginex-wallet",
                "Ledger financeiro; saldos no TigerBeetle.",
                &["servico", "ledger"],
                &["Carteira digital"],
                3,
                "active",
                Some("carteira"),
            ),
            node(
                "concept:benchmark-testes-wallet",
                "Benchmark de testes do wallet",
                "Benchmark dos testes do wallet e do payment.",
                &["benchmark"],
                &[],
                0,
                "active",
                None,
            ),
            node(
                "concept:notificacoes-push",
                "Notificações push",
                "Envio de notificações para o jogador.",
                &[],
                &[],
                0,
                "active",
                None,
            ),
            node(
                "business-rule:saque-exige-kyc",
                "Saque exige KYC",
                "Saque só é permitido com KYC aprovado.",
                &["saque", "kyc"],
                &[],
                2,
                "active",
                None,
            ),
            node(
                "concept:antigo",
                "Fluxo antigo de saque",
                "Obsoleto.",
                &[],
                &[],
                0,
                "obsolete",
                None,
            ),
            node(
                "concept:emoji",
                "Emoji",
                "Texto com emoji 😀 e a palavra rollover no meio de uma frase longa que precisa ser cortada porque passa do limite de cento e sessenta caracteres do trecho, sim, passa bastante desse limite para o teste.",
                &[],
                &[],
                0,
                "active",
                None,
            ),
        ],
        edges: vec![
            edge(
                "concept:benchmark-testes-wallet",
                "service:enginex-wallet",
                "Mede a suíte do wallet.",
                "active",
            ),
            edge(
                "business-rule:saque-exige-kyc",
                "service:enginex-wallet",
                "O wallet valida o KYC antes de debitar.",
                "active",
            ),
            edge(
                "concept:notificacoes-push",
                "service:enginex-wallet",
                "Avisa o débito por push.",
                "obsolete",
            ),
        ],
        tasks: Default::default(),
    }
}

fn canvas() -> CanvasText {
    CanvasText {
        id: "fluxo-de-saque".into(),
        title: "Fluxo de saque".into(),
        description: "Como o saque passa pela carteira.".into(),
        tags: vec!["saque".into(), "tarefa-ie-1".into()],
        state: "atual".into(),
        nodes: vec!["service:enginex-wallet".into()],
        text: "Visão geral do fluxo.".into(),
        sections: vec![
            CanvasSection {
                id: "validacao".into(),
                title: "Validação".into(),
                text: "O rollback acontece quando o KYC falha.".into(),
            },
            CanvasSection {
                id: "liquidacao".into(),
                title: "Liquidação".into(),
                text: "O PIX liquida o saque em segundos.".into(),
            },
        ],
        authors: ["claude".to_string()].into(),
    }
}

async fn find(query: &str, o: SearchOptions) -> SearchReport {
    find_with(query, o, &[]).await
}

async fn find_with(query: &str, o: SearchOptions, synonyms: &[&[&str]]) -> SearchReport {
    let schema = Schema {
        synonyms: synonyms
            .iter()
            .map(|g| g.iter().map(|s| s.to_string()).collect())
            .collect(),
        ..Default::default()
    };
    let o = SearchOptions {
        now: Some(parse("2026-01-10T00:00:00Z").unwrap()),
        ..o
    };
    search_texts(&graph(), &schema, &[canvas()], query, &o, "t").await
}

fn ids(r: &SearchReport) -> Vec<&str> {
    r.results.iter().map(|h| h.id.as_str()).collect()
}

#[test]
fn distance_counts_transpositions_and_stops_at_the_limit() {
    assert_eq!(distance(b"walet", b"wallet", 1), 1);
    assert_eq!(distance(b"wlalet", b"wallet", 2), 1);
    assert_eq!(distance(b"wxllxt", b"wallet", 2), 2);
    assert_eq!(distance(b"abcd", b"badc", 2), 2);
    assert_eq!(distance(b"abc", b"xyz", 1), 2);
    assert_eq!(distance(b"wallet", b"wallet", 1), 0);
}

#[test]
fn rounding_and_terms() {
    assert_eq!(round4(1.23455), 1.2346);
    assert_eq!(round4(2.00004), 2.0);
    assert_eq!(
        tokens("Notificações: AÇÃO-rápida_x"),
        ["notificacoes", "acao", "rapida", "x"]
    );
    for (term, stem) in [
        ("wallets", "wallet"),
        ("notificacoes", "notificacao"),
        ("padroes", "padrao"),
        ("canais", "canal"),
        ("reais", "real"),
        ("niveis", "nivel"),
        ("policies", "policy"),
        ("mensagens", "mensagem"),
        ("operadores", "operador"),
        ("lugares", "lugar"),
        ("processes", "process"),
        ("status", "status"),
        ("bonus", "bonus"),
        ("mais", "mais"),
        ("seis", "seis"),
        ("kyc", "kyc"),
        ("dados", "dado"),
        ("classes", "class"),
    ] {
        assert_eq!(text::radical(term), stem, "{term}");
    }
}

#[test]
fn canvas_text_keeps_sections_apart_and_leaves_metadata_out() {
    let doc = json!({"id": "c", "titulo": "Título X", "descricao": "Descrição Y", "tags": ["tag-z"], "nos": ["servico:a"],
        "versao": 1, "revisao": 3, "estado": "atual", "fontes": [{"tipo": "doc", "caminho": "segredo.md"}],
        "criadoPor": "ana", "historico": [{"por": "bia"}],
        "blocos": [{"id": "b1", "tipo": "texto", "texto": "Texto solto"}],
        "secoes": [{"id": "s1", "titulo": "Seção um", "pergunta": "Por quê?", "lead": "Lead da seção",
                    "blocos": [{"id": "b2", "tipo": "texto", "texto": "Corpo da seção"}]}]});
    let t = CanvasText::from_document(&doc, "x").unwrap();
    assert_eq!(t.text, "Texto solto");
    assert_eq!(t.sections.len(), 1);
    assert_eq!(
        (
            t.sections[0].id.as_str(),
            t.sections[0].title.as_str(),
            t.sections[0].text.as_str()
        ),
        ("s1", "Seção um", "Por quê? Lead da seção Corpo da seção")
    );
    for outside in [
        "Título X",
        "Descrição Y",
        "tag-z",
        "servico:a",
        "segredo.md",
    ] {
        assert!(!t.text.contains(outside));
    }
    assert_eq!(
        (t.title.as_str(), t.description.as_str(), t.state.as_str()),
        ("Título X", "Descrição Y", "atual")
    );
    assert_eq!(
        t.authors.iter().map(String::as_str).collect::<Vec<_>>(),
        ["ana", "bia"]
    );
}

#[tokio::test]
async fn plural_prefix_typo_alias_and_synonym() {
    let wallets = find("wallets", Default::default()).await;
    assert_eq!(
        ids(&wallets),
        ids(&find("wallet", Default::default()).await)
    );
    assert!(
        ids(&find("notificação", Default::default()).await).contains(&"concept:notificacoes-push")
    );
    assert!(ids(&find("notif", Default::default()).await).contains(&"concept:notificacoes-push"));
    let typo = find("walet", Default::default()).await;
    assert!(ids(&typo).contains(&"service:enginex-wallet"));
    assert!(find("wallet", Default::default()).await.results[0].score > typo.results[0].score);
    assert_eq!(
        ids(&find("wallet", Default::default()).await)[0],
        "service:enginex-wallet"
    );
    assert_eq!(
        ids(&find("carteira digital", Default::default()).await)[0],
        "service:enginex-wallet"
    );
    assert!(!ids(&find("ewallet", Default::default()).await).contains(&"service:enginex-wallet"));
    let synonym = find_with("ewallet", Default::default(), &[&["ewallet", "ledger"]]).await;
    assert_eq!(ids(&synonym)[0], "service:enginex-wallet");
}

#[tokio::test]
async fn canvas_found_by_section_content_with_highlighted_snippets() {
    let r = find("rollback", Default::default()).await;
    let c = r
        .results
        .iter()
        .find(|h| h.nature == SearchNature::Canvas)
        .unwrap();
    assert_eq!(c.id, "fluxo-de-saque");
    assert_eq!(
        c.sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["validacao"]
    );
    assert_eq!(c.sections[0].link, "#c=fluxo-de-saque&secao=validacao");
    assert_eq!(
        c.sections[0].snippet,
        "O «rollback» acontece quando o KYC falha."
    );
    assert_eq!(c.link, "#c=fluxo-de-saque");
}

#[tokio::test]
async fn edge_descriptions_count_unless_the_edge_is_obsolete() {
    assert!(ids(&find("debitar", Default::default()).await).contains(&"service:enginex-wallet"));
    let only_nodes = SearchOptions {
        natures: vec![SearchNature::Node],
        ..Default::default()
    };
    assert_eq!(
        ids(&find("push", only_nodes).await),
        ["concept:notificacoes-push"]
    );
}

#[tokio::test]
async fn partial_results_and_missing_terms() {
    let r = find("notificacao xyzinexistente", Default::default()).await;
    assert!(r.partial);
    assert_eq!(r.missing_terms, ["xyzinexistente"]);
    assert_eq!(ids(&r), ["concept:notificacoes-push"]);
    let r = find("saque kyc", Default::default()).await;
    assert!(!r.partial);
    assert_eq!(ids(&r)[0], "business-rule:saque-exige-kyc");
    assert!(!ids(&r).contains(&"concept:benchmark-testes-wallet"));
    let r = find("xyzinexistente qwertyuiop", Default::default()).await;
    assert_eq!(
        (r.results.len(), r.missing_terms, r.total),
        (
            0,
            vec!["xyzinexistente".to_string(), "qwertyuiop".to_string()],
            0
        )
    );
}

#[tokio::test]
async fn filters_narrow_without_changing_scores() {
    let all = find("saque", Default::default()).await;
    let nodes = find(
        "saque",
        SearchOptions {
            natures: vec![SearchNature::Node],
            ..Default::default()
        },
    )
    .await;
    assert!(nodes.results.iter().all(|h| h.nature == SearchNature::Node));
    for h in &nodes.results {
        assert_eq!(
            h.score,
            all.results.iter().find(|a| a.id == h.id).unwrap().score
        );
    }
    let by_type = find(
        "saque",
        SearchOptions {
            types: vec!["business-rule".into()],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ids(&by_type), ["business-rule:saque-exige-kyc"]);
    let legacy_type = find(
        "saque",
        SearchOptions {
            types: vec!["regra-negocio".into()],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ids(&legacy_type), ["business-rule:saque-exige-kyc"]);
    let by_tag = find(
        "saque",
        SearchOptions {
            tags: vec!["tarefa-ie-1".into()],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ids(&by_tag), ["fluxo-de-saque"]);
    let by_task = find(
        "saque",
        SearchOptions {
            task: Some("ie-1".into()),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ids(&by_task), ["fluxo-de-saque"]);
    assert!(!ids(&find("fluxo antigo", Default::default()).await).contains(&"concept:antigo"));
    let with = find(
        "fluxo antigo",
        SearchOptions {
            include_obsolete: true,
            ..Default::default()
        },
    )
    .await;
    assert!(ids(&with).contains(&"concept:antigo"));
    let status = find(
        "fluxo antigo",
        SearchOptions {
            statuses: vec!["obsoleto".into()],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ids(&status), ["concept:antigo"]);
    let domain = find(
        "wallet",
        SearchOptions {
            domains: vec!["carteira".into()],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(ids(&domain), ["service:enginex-wallet"]);
    let repo = find(
        "wallet",
        SearchOptions {
            repos: vec!["nenhum".into()],
            ..Default::default()
        },
    )
    .await;
    assert!(repo.results.is_empty());
    let author = find(
        "saque",
        SearchOptions {
            authors: vec!["claude".into()],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(
        ids(&author),
        ["fluxo-de-saque"],
        "the canvas author matches; nodes of an unknown author do not"
    );
}

#[tokio::test]
async fn blank_query_lists_everything_by_level() {
    let r = find(
        "",
        SearchOptions {
            limit: usize::MAX,
            ..Default::default()
        },
    )
    .await;
    assert_eq!(r.total, 6);
    assert_eq!(ids(&r)[0], "service:enginex-wallet");
    assert_eq!(
        r.results[0].snippet,
        "Ledger financeiro; saldos no TigerBeetle."
    );
}

#[tokio::test]
async fn snippet_cuts_around_the_match_and_keeps_emoji() {
    let r = find("passa limite", Default::default()).await;
    assert_eq!(r.results[0].id, "concept:emoji");
    assert!(r.results[0].snippet.starts_with('…'));
    assert!(r.results[0].snippet.contains("«passa»"));
    assert!(r.results[0].snippet.chars().count() <= 162);
    let y = find("emoji rollover", Default::default()).await;
    assert!(y.results[0].snippet.contains('😀'));
    assert!(y.results[0].snippet.ends_with('…'));
    let accent = find("saque", Default::default()).await;
    let h = accent
        .results
        .iter()
        .find(|h| h.id == "business-rule:saque-exige-kyc")
        .unwrap();
    assert_eq!(
        (h.snippet.as_str(), h.snippet_field.as_str()),
        ("«Saque» só é permitido com KYC aprovado.", "summary")
    );
}

#[tokio::test]
async fn without_cutoff_keeps_partial_matches_and_reports_coverage() {
    let o = SearchOptions {
        without_cutoff: true,
        ..Default::default()
    };
    let r = find("saque wallet", o).await;
    assert_eq!(r.n_terms, Some(2));
    assert!(r.results.iter().any(|h| h.coverage == Some(1)));
    assert!(r.results.iter().any(|h| h.coverage == Some(2)));
    let strict = find("saque wallet", Default::default()).await;
    assert!(strict.results.iter().all(|h| h.coverage.is_none()));
    assert!(strict.total < r.total);
}

#[tokio::test]
async fn output_is_stable() {
    let a = serde_json::to_value(find("saque wallet", Default::default()).await.results).unwrap();
    let b = serde_json::to_value(find("saque wallet", Default::default()).await.results).unwrap();
    assert_eq!(a, b);
}

#[tokio::test]
async fn the_index_follows_the_graph_and_the_canvases_of_the_store() {
    let store = kg_store::open(":memory:", Default::default())
        .await
        .unwrap();
    let kg = Kg::new(store);
    kg.create_project("demo", None, None).await.unwrap();
    let meta = crate::WriteMeta {
        by: Some("t".into()),
        session: Some("s".into()),
        task: Some("t1".into()),
        ..Default::default()
    };
    let node = |title: &str, summary: &str| kg_core::ops::NewNode {
        kind: "concept".into(),
        title: title.into(),
        summary: summary.into(),
        sources: vec![kg_core::sources::parse_short("conversation:x").unwrap()],
        ..Default::default()
    };
    kg.add_node("demo", node("Payment gateway", "Routes payments"), &meta)
        .await
        .unwrap();
    let first = kg.search_corpus("demo", false).await.unwrap();
    assert!(
        Arc::ptr_eq(&first, &kg.search_corpus("demo", false).await.unwrap()),
        "same revision, same index"
    );
    kg.add_node("demo", node("Ledger book", "Double-entry balances"), &meta)
        .await
        .unwrap();
    let report = kg
        .search_report("demo", "ledger", &Default::default())
        .await
        .unwrap();
    assert_eq!(report.results.len(), 1, "a new revision builds a new index");
    // canvases are written outside the project revision: the index still follows them
    kg.put_canvas_document_for_tests("demo", "flow", json!({"id": "flow", "titulo": "Reconciliation flow", "descricao": "How ledger entries reconcile"})).await;
    let report = kg
        .search_report("demo", "reconcile", &Default::default())
        .await
        .unwrap();
    assert_eq!(
        report
            .results
            .iter()
            .map(|h| h.id.as_str())
            .collect::<Vec<_>>(),
        ["flow"],
        "{report:?}"
    );
    kg.put_canvas_document_for_tests(
        "demo",
        "flow",
        json!({"id": "flow", "titulo": "Reconciliation flow", "descricao": "Now about settlement"}),
    )
    .await;
    assert!(
        kg.search_report("demo", "reconcile", &Default::default())
            .await
            .unwrap()
            .results
            .is_empty()
    );
    let report = kg
        .search_report("demo", "settlement", &Default::default())
        .await
        .unwrap();
    assert_eq!(report.results[0].id, "flow");
}
