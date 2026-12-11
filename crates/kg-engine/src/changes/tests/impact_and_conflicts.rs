//! `ImpactoTest` and `ConflitoTest`.

use super::*;

impl W {
    /// Endpoint exposed by the wallet and consumed by the payment service, which publishes an event.
    async fn impact_graph(&self) {
        self.node("endpoint:saque", "endpoint", "saque").await;
        self.node("service:enginex-payment", "service", "enginex-payment")
            .await;
        self.node("event:saque-pago", "event", "saque-pago").await;
        self.node("service:enginex-notify", "service", "enginex-notify")
            .await;
        self.node("concept:antifraude", "concept", "antifraude")
            .await;
        for (a, k, b) in [
            (SERVICE, "exposes", "endpoint:saque"),
            ("service:enginex-payment", "consumes", "endpoint:saque"),
            ("service:enginex-payment", "publishes", "event:saque-pago"),
            ("service:enginex-notify", "consumes", "event:saque-pago"),
            ("concept:antifraude", "related-to", "endpoint:saque"),
        ] {
            self.link(a, k, b).await;
        }
    }

    async fn change_on(&self, nodes: &[&str]) {
        let mut c = base();
        c["deltas"][0]["conteudo"]["nos"] = json!(nodes);
        self.create(c).await.unwrap();
    }

    async fn impact(&self, depth: Option<i64>) -> Value {
        self.kg
            .changes_read("demo", |tx| tx.impact("limite-saque", depth))
            .await
            .unwrap()
    }

    async fn conflicts(&self, cid: &str) -> Value {
        self.kg
            .changes_read("demo", |tx| tx.conflicts(cid))
            .await
            .unwrap()
    }
}

fn by_id(r: &Value) -> std::collections::HashMap<String, Value> {
    r["entidades"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["id"].as_str().unwrap().to_string(), e.clone()))
        .collect()
}

#[tokio::test]
async fn transitive_dependency_with_path_and_reason() {
    let w = W::new().await;
    w.impact_graph().await;
    w.change_on(&["endpoint:saque"]).await;
    let r = w.impact(None).await;
    let e = by_id(&r);
    assert_eq!(r["revisao"], 1);
    assert_eq!(e["endpoint:saque"]["grau"], "direto");
    let consumer = &e["service:enginex-payment"];
    assert_eq!(consumer["grau"], "transitivo");
    let path = consumer["caminho"].as_array().unwrap();
    assert_eq!(
        &path[path.len() - 2..],
        [json!("consumes"), json!("service:enginex-payment")]
    );
    assert!(
        consumer["motivo"]
            .as_str()
            .unwrap()
            .contains("consumes endpoint:saque"),
        "{consumer}"
    );
    assert_eq!(e["concept:antifraude"]["grau"], "inferido");
    assert!(!consumer["fontes"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn depth_limits_and_declares_the_cut() {
    let w = W::new().await;
    w.impact_graph().await;
    w.change_on(&["endpoint:saque"]).await;
    let r = w.impact(Some(1)).await;
    let e = by_id(&r);
    assert!(e.contains_key("service:enginex-payment"));
    assert!(!e.contains_key("service:enginex-notify"));
    assert_eq!(r["truncado"], true);
    assert_eq!(r["completo"], false);
    let zero = w.impact(Some(0)).await;
    let ids: Vec<&str> = zero["entidades"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["endpoint:saque"]);
}

#[tokio::test]
async fn incomplete_graph_exposes_the_gap_without_inventing_entities() {
    let w = W::new().await;
    w.change_on(&[]).await;
    let r = w.impact(None).await;
    assert_eq!(r["entidades"], json!([]));
    assert!(
        r["lacunas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["item"] == "saque/limite#limite-diario"
                && x["motivo"]
                    .as_str()
                    .unwrap()
                    .contains("sem vínculo de implementação")),
        "{r}"
    );
    assert_ne!(r["completo"], json!(true));
}

#[tokio::test]
async fn missing_source_is_a_gap_and_shared_file_is_an_inference() {
    let w = W::new().await;
    w.impact_graph().await;
    let mut c = base();
    c["deltas"][0]["conteudo"]["fontes"] = json!([
        "codigo:enginex-wallet:internal/futuro.go",
        "codigo:enginex-wallet:CLAUDE.md"
    ]);
    w.create(c).await.unwrap();
    let r = w.impact(None).await;
    assert!(
        r["lacunas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["motivo"].as_str().unwrap().contains("fonte ausente")),
        "{r}"
    );
    let degrees: std::collections::HashSet<String> = r["entidades"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["grau"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(degrees, ["inferido".to_string()].into());
}

async fn snapshot(w: &W) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for kind in [
        "legacy/specs",
        "legacy/changes",
        "legacy/normativo",
        "legacy",
    ] {
        for m in
            w.kg.store()
                .list_documents("demo", Some(kind))
                .await
                .unwrap()
        {
            let d =
                w.kg.store()
                    .get_document("demo", kind, &m.id)
                    .await
                    .unwrap()
                    .unwrap();
            out.push((kind.to_string(), m.id, d.body));
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn reading_impact_conflicts_conformance_and_drift_changes_nothing() {
    let w = W::new().await;
    w.impact_graph().await;
    w.change_on(&["endpoint:saque"]).await;
    let (_, rev) = w.kg.graph("demo").await.unwrap();
    let docs = snapshot(&w).await;
    w.impact(None).await;
    w.conflicts("limite-saque").await;
    w.kg.changes_read("demo", |tx| tx.conformance("limite-saque"))
        .await
        .unwrap();
    w.kg.drift_report("demo", &meta("teste"), false)
        .await
        .unwrap();
    w.kg.changes_index("demo", &[]).await.unwrap();
    w.kg.change_view("demo", "limite-saque", None)
        .await
        .unwrap();
    assert_eq!(snapshot(&w).await, docs);
    assert_eq!(w.kg.graph("demo").await.unwrap().1, rev);
}

// ------------------------------------------------------------------ conflicts

fn remove_delta() -> Value {
    json!({"id": "d1", "capacidade": CAP, "operacao": "remover", "requisito": "limite-diario", "motivo": "fim"})
}

fn kinds(r: &Value) -> Vec<(String, Vec<String>)> {
    r["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["tipo"].as_str().unwrap().to_string(),
                x["outras"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| o.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect()
}

#[tokio::test]
async fn removal_against_modification_flags_both_and_blocks_consolidation() {
    let w = W::new().await;
    w.complete(base()).await;
    w.create(with(
        contract("altera"),
        "deltas",
        json!([modify_default()]),
    ))
    .await
    .unwrap();
    w.create(with(contract("remove"), "deltas", json!([remove_delta()])))
        .await
        .unwrap();
    for cid in ["altera", "remove"] {
        w.propose(cid, 1).await.unwrap();
    }
    for (cid, other) in [("altera", "remove"), ("remove", "altera")] {
        let r = w.conflicts(cid).await;
        assert_eq!(r["blocked"], true, "{r}");
        assert!(
            kinds(&r).contains(&("remocao-incompativel".to_string(), vec![other.to_string()])),
            "{r}"
        );
        let a = w.approve_by(cid, 1, "Rafael", "ok", "teste").await;
        w.expect_err(a, "CONFLITO_BLOQUEANTE").await;
    }
    let idx =
        w.kg.changes_index("demo", &["proposta".to_string()])
            .await
            .unwrap();
    let blocking: std::collections::BTreeMap<String, i64> = idx
        .iter()
        .map(|c| {
            (
                c["id"].as_str().unwrap().to_string(),
                c["conflitosBloqueantes"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        blocking,
        [("altera".to_string(), 1), ("remove".to_string(), 1)].into()
    );
}

#[tokio::test]
async fn same_file_and_different_requirements_is_only_a_warning() {
    let w = W::new().await;
    let a = contract("a");
    let b = with(
        contract("b"),
        "deltas",
        json!([{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso", "nome": "Aviso",
        "conteudo": content("O sistema DEVE avisar o usuário por email.", None)}]),
    );
    for mut c in [a, b] {
        c["deltas"][0]["conteudo"]["fontes"] = json!([FONTE]);
        let cid = c["id"].as_str().unwrap().to_string();
        w.create(c).await.unwrap();
        w.propose(&cid, 1).await.unwrap();
    }
    let r = w.conflicts("a").await;
    assert_eq!(r["blocked"], false, "{r}");
    let t: std::collections::HashMap<String, String> = r["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                x["tipo"].as_str().unwrap().into(),
                x["gravidade"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(t["sobreposicao-arquivos"], "aviso");
    assert!(!t.contains_key("requisito-concorrente"));
    w.approve_by("a", 1, "Rafael", "ok", "teste").await.unwrap();
}

#[tokio::test]
async fn duplicate_identity_and_removed_dependency() {
    let w = W::new().await;
    w.complete(base()).await;
    let add = |cont: Value| json!([{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso", "nome": "Aviso", "conteudo": cont}]);
    let mut with_dep = content(DAILY, None);
    with_dep["depende"] = json!([format!("{CAP}#limite-diario")]);
    w.create(with(contract("a"), "deltas", add(with_dep)))
        .await
        .unwrap();
    w.create(with(contract("b"), "deltas", add(content(DAILY, None))))
        .await
        .unwrap();
    w.create(with(contract("c"), "deltas", json!([remove_delta()])))
        .await
        .unwrap();
    for cid in ["a", "b", "c"] {
        w.propose(cid, 1).await.unwrap();
    }
    let r = w.conflicts("a").await;
    let blocking: std::collections::BTreeSet<&str> = r["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["bloqueia"] == true)
        .map(|x| x["tipo"].as_str().unwrap())
        .collect();
    assert_eq!(
        blocking,
        ["dependencia-removida", "identidade-duplicada"].into()
    );
}

#[tokio::test]
async fn someone_elses_draft_only_warns() {
    let w = W::new().await;
    w.complete(base()).await;
    w.create(with(contract("a"), "deltas", json!([modify_default()])))
        .await
        .unwrap();
    w.create(with(
        contract("rascunho"),
        "deltas",
        json!([modify("O sistema DEVE outra coisa.")]),
    ))
    .await
    .unwrap();
    w.propose("a", 1).await.unwrap();
    assert_eq!(w.conflicts("a").await["blocked"], false);
    w.approve_by("a", 1, "Rafael", "ok", "teste").await.unwrap();
}

#[tokio::test]
async fn resolution_records_the_actor_and_holds_only_for_the_evaluated_revisions() {
    let w = W::new().await;
    w.complete(base()).await;
    w.create(with(contract("a"), "deltas", json!([modify_default()])))
        .await
        .unwrap();
    w.create(with(
        contract("b"),
        "deltas",
        json!([modify("O sistema DEVE outra coisa.")]),
    ))
    .await
    .unwrap();
    for cid in ["a", "b"] {
        w.propose(cid, 1).await.unwrap();
    }
    let id = w.conflicts("a").await["conflicts"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    w.kg.changes_write("demo", &meta("claude"), false, |tx| {
        tx.resolve_conflict(
            "a",
            &id,
            "a",
            "a primeiro",
            Some("Rafael"),
            Some("pode ir a primeira"),
        )
    })
    .await
    .unwrap();
    let r = w.conflicts("a").await;
    let res = &r["conflicts"][0]["resolucao"];
    assert_eq!(
        (
            res["por"].as_str(),
            res["aprovadoPor"].as_str(),
            res["precedente"].as_str()
        ),
        (Some("claude"), Some("Rafael"), Some("a"))
    );
    assert_eq!(r["blocked"], false);
    assert_eq!(w.conflicts("b").await["blocked"], true);
    let novo = with(
        contract("b"),
        "deltas",
        json!([modify("O sistema DEVE ainda outra coisa.")]),
    );
    w.revise("b", novo, 1).await.unwrap();
    w.kg.changes_write("demo", &meta("teste"), false, |tx| {
        tx.publish_canvas("b", Some(2), None, None)
    })
    .await
    .unwrap();
    w.propose("b", 2).await.unwrap();
    assert_eq!(
        w.conflicts("a").await["blocked"],
        true,
        "the new revision asks for a new resolution"
    );
}
