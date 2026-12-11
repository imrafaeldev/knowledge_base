//! `DominioTest`, `BaselineEDeltasTest` and `CicloDeVidaTest`.

use super::*;

fn paths(e: &KgError) -> Vec<String> {
    e.errors
        .iter()
        .flat_map(|l| l.iter())
        .map(|x| x["path"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[tokio::test]
async fn missing_required_fields_point_at_paths_and_nothing_is_published() {
    let w = W::new().await;
    let e = w
        .expect_err(
            w.create(json!({"id": "x", "titulo": "X"})).await,
            "CONTRATO_INVALIDO",
        )
        .await;
    let p = paths(&e);
    for want in ["objetivo", "escopo", "deltas", "tarefas"] {
        assert!(p.iter().any(|x| x == want), "{want} in {p:?}");
    }
    assert!(
        w.kg.changes_read("demo", |tx| Ok(tx.change_ids()))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn truncated_toon_is_not_published() {
    let w = W::new().await;
    let text =
        model::serialize_contract(&model::normalize_contract(&base(), true).unwrap()).unwrap();
    let at_tasks = text.find("tarefas[1]").unwrap() + 12;
    for cut in [text.len() / 4, text.len() / 2, at_tasks] {
        let cut = (0..=cut).rev().find(|i| text.is_char_boundary(*i)).unwrap();
        let e = w.create(json!(text[..cut])).await.expect_err("truncated");
        assert!(e.path.is_some() || e.errors.is_some(), "{e:?}");
    }
    assert!(
        w.kg.changes_read("demo", |tx| Ok(tx.change_ids()))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn requirement_needs_normative_word_scenario_and_when_then() {
    let w = W::new().await;
    for (bad, want) in [
        (content("Recusa saques.", None), "ENUNCIADO_NAO_NORMATIVO"),
        (
            json!({"enunciado": "O sistema DEVE x.", "cenarios": []}),
            "CENARIO_AUSENTE",
        ),
        (
            content(
                DAILY,
                Some(vec![
                    json!({"id": "c", "nome": "C", "passos": ["algo acontece"]}),
                ]),
            ),
            "CENARIO_INVALIDO",
        ),
    ] {
        let mut c = base();
        c["deltas"][0]["conteudo"] = bad;
        let e = w.create(c).await.expect_err(want);
        assert!(
            code(&e) == want
                || e.errors
                    .iter()
                    .flat_map(|l| l.iter())
                    .any(|x| x["code"] == want),
            "{want}: {e:?}"
        );
    }
}

#[tokio::test]
async fn tasks_are_acyclic_and_references_valid() {
    let w = W::new().await;
    let cyc = json!([{"id": "a", "titulo": "A", "depende": ["b"]}, {"id": "b", "titulo": "B", "depende": ["a"]}]);
    let e = w
        .create_with(with(base(), "tarefas", cyc), Some(json!({})))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("DEPENDENCIA_CICLICA"), "{e:?}");
    let bad = json!([{"id": "a", "titulo": "A", "depende": ["z"]}]);
    let e = w
        .create_with(with(base(), "tarefas", bad), Some(json!({})))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("REFERENCIA_INVALIDA"), "{e:?}");
    let mut c = base();
    c["deltas"][0]["conteudo"]["nos"] = json!(["service:nao-existe"]);
    let e = w.create(c).await.unwrap_err();
    assert!(format!("{e:?}").contains("REFERENCIA_INVALIDA"), "{e:?}");
}

#[tokio::test]
async fn unsafe_paths_are_refused() {
    let w = W::new().await;
    for cap in ["../x", "a/../../b", "/abs", "A", "a//b"] {
        let mut c = base();
        c["deltas"][0]["capacidade"] = cap.into();
        let e = w.create(c).await.unwrap_err();
        assert!(
            format!("{e:?}").contains("CAPACIDADE_INVALIDA"),
            "{cap}: {e:?}"
        );
    }
    let e =
        w.kg.changes_read("demo", |tx| tx.read_change("../../etc"))
            .await
            .unwrap_err();
    assert_eq!(code(&e), "CHANGE_ID_INVALIDO");
    let t = json!([{"id": "a", "titulo": "A", "escopo": ["../fora"]}]);
    let e = w
        .create_with(with(base(), "tarefas", t), Some(json!({})))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("CAMINHO_INVALIDO"), "{e:?}");
}

#[tokio::test]
async fn secrets_are_refused_and_authorship_required() {
    let w = W::new().await;
    let token = format!("ghp_{}", "abcdefghijklmnopqrstuvwxyz0123456789");
    let c = with(
        base(),
        "design",
        json!(format!("senha: SuperSecreta123 token={token}")),
    );
    let e = w.create(c).await.unwrap_err();
    assert_eq!(code(&e), "SEGREDO_DETECTADO");
    assert!(!format!("{e:?}").contains("ghp_abcdefghij"));
    let i = ChangeInput {
        contract: base(),
        classifications: json!({"1.1": class()}),
        ..Default::default()
    };
    let e =
        w.kg.changes_write("demo", &WriteMeta::default(), false, |tx| {
            tx.create(&i, false)
        })
        .await
        .unwrap_err();
    assert_eq!(code(&e), "AUTHOR_MISSING");
}

// ------------------------------------------------------------------ baseline and deltas

#[tokio::test]
async fn proposal_leaves_the_baseline_and_shows_the_difference() {
    let w = W::new().await;
    w.complete(base()).await;
    let before = w.spec().await;
    w.create(with(
        contract("endurecer"),
        "deltas",
        json!([modify_default()]),
    ))
    .await
    .unwrap();
    w.propose("endurecer", 1).await.unwrap();
    assert_eq!(w.spec().await, before);
    assert!(
        before["requisitos"][0]["enunciado"]
            .as_str()
            .unwrap()
            .contains("acima do limite diário")
    );
    let v = w.kg.change_view("demo", "endurecer", None).await.unwrap();
    let text = serde_json::to_string(&v["canvas"]).unwrap();
    assert!(
        text.contains("recusar saques acima do limite diário"),
        "{text}"
    );
    assert!(text.contains("recusar e registrar o saque"), "{text}");
}

#[tokio::test]
async fn after_archiving_the_before_is_the_previous_one() {
    let w = W::new().await;
    let columns = |v: Value| -> Vec<Value> {
        v["canvas"]["secoes"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["blocos"].as_array().unwrap().clone())
            .find(|b| b["tipo"] == "comparacao")
            .unwrap()["colunas"]
            .as_array()
            .unwrap()
            .clone()
    };
    w.complete(base()).await;
    // the first Change added the requirement: the "before" column says it did not exist
    let first = columns(
        w.kg.change_view("demo", "limite-saque", None)
            .await
            .unwrap(),
    );
    assert!(
        first[0]["texto"]
            .as_str()
            .unwrap()
            .contains("Não existe na especificação vigente"),
        "{first:?}"
    );
    w.complete(with(
        contract("endurecer"),
        "deltas",
        json!([modify_default()]),
    ))
    .await;
    let second = columns(w.kg.change_view("demo", "endurecer", None).await.unwrap());
    assert!(
        !second[0]["texto"]
            .as_str()
            .unwrap()
            .contains("registrar o saque")
    );
    assert!(
        second[1]["texto"]
            .as_str()
            .unwrap()
            .contains("registrar o saque")
    );
    let r =
        w.kg.changes_read("demo", |tx| tx.conflicts("endurecer"))
            .await
            .unwrap();
    assert_eq!(r["conflicts"], json!([]));
}

#[tokio::test]
async fn delta_on_unknown_requirement_is_refused_with_diagnosis() {
    let w = W::new().await;
    let mut d = modify_default();
    d["requisito"] = "fantasma".into();
    let e = w
        .create(with(base(), "deltas", json!([d])))
        .await
        .unwrap_err();
    let all = format!("{e:?}");
    assert!(all.contains("REQUISITO_INEXISTENTE"), "{all}");
    assert!(all.contains("deltas[0].requisito"), "{all}");
    assert!(!w.has_spec().await);
}

fn rename_delta() -> Value {
    json!({"id": "d1", "capacidade": CAP, "operacao": "renomear", "requisito": "limite-diario", "novoNome": "Teto diário"})
}

#[tokio::test]
async fn rename_keeps_identity_history_and_traceability() {
    let w = W::new().await;
    w.complete(base()).await;
    let trace =
        w.kg.changes_read("demo", |tx| tx.read_registry("rastreabilidade"))
            .await
            .unwrap();
    w.complete(with(
        contract("renomear"),
        "deltas",
        json!([rename_delta()]),
    ))
    .await;
    let r =
        w.kg.spec_view("demo", CAP, Some("limite-diario"), false)
            .await
            .unwrap();
    assert_eq!(
        (r["nome"].as_str().unwrap(), r["revisao"].as_i64().unwrap()),
        ("Teto diário", 2)
    );
    let changes: Vec<&str> = r["historico"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["change"].as_str().unwrap())
        .collect();
    assert_eq!(changes, ["limite-saque", "renomear"]);
    assert_eq!(
        r["rastreio"]["fontes"],
        trace["saque/limite#limite-diario"]["fontes"]
    );
}

#[tokio::test]
async fn removal_keeps_history_and_the_identity_does_not_come_back() {
    let w = W::new().await;
    w.complete(base()).await;
    let rm = json!({"id": "d1", "capacidade": CAP, "operacao": "remover", "requisito": "limite-diario", "motivo": "limite saiu do produto"});
    w.complete(with(contract("remover"), "deltas", json!([rm])))
        .await;
    let s = w.spec().await;
    assert_eq!(s["requisitos"], json!([]));
    assert_eq!(s["removidos"][0]["snapshot"]["nome"], "Limite diário");
    let e = w.create(contract("voltar")).await.unwrap_err();
    assert!(format!("{e:?}").contains("ID_DUPLICADO"), "{e:?}");
}

#[tokio::test]
async fn modify_cannot_forget_a_scenario() {
    let w = W::new().await;
    w.complete(base()).await;
    let mut d = modify_default();
    d["conteudo"] = content(
        "O sistema DEVE recusar e registrar o saque.",
        Some(vec![scenario("outro", "Outro")]),
    );
    let e = w
        .create(with(contract("m"), "deltas", json!([d.clone()])))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("CENARIO_OMITIDO"), "{e:?}");
    d["cenariosRemovidos"] = json!(["acima-do-limite"]);
    w.create(with(contract("m"), "deltas", json!([d])))
        .await
        .unwrap();
}

#[tokio::test]
async fn requirement_names_and_dependencies() {
    let w = W::new().await;
    w.complete(base()).await;
    let dup = json!({"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "outro", "nome": "limite DIARIO", "conteudo": content(DAILY, None)});
    let e = w
        .create(with(contract("dup"), "deltas", json!([dup])))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("NOME_DUPLICADO"), "{e:?}");
    let mut cont = content(DAILY, None);
    cont["depende"] = json!([format!("{CAP}#limite-diario")]);
    let dep = json!({"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso", "nome": "Aviso", "conteudo": cont});
    w.complete(with(contract("dep"), "deltas", json!([dep])))
        .await;
    let rm = json!({"id": "d1", "capacidade": CAP, "operacao": "remover", "requisito": "limite-diario", "motivo": "x"});
    let e = w
        .create(with(contract("rem"), "deltas", json!([rm])))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("DEPENDENCIA_REMOVIDA"), "{e:?}");
}

#[tokio::test]
async fn a_change_can_depend_on_another_changes_requirement() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let child = with(
        with(contract("filha"), "deltas", json!([modify_default()])),
        "dependencias",
        json!(["limite-saque"]),
    );
    w.create(child).await.unwrap();
    w.start("limite-saque").await;
    w.finish("limite-saque").await;
    w.propose("filha", 1).await.unwrap();
    w.approve_by("filha", 1, "Rafael", "sim", "teste")
        .await
        .unwrap();
    let r =
        w.kg.changes_write("demo", &meta("teste"), false, |tx| {
            tx.start("filha", Some(1))
        })
        .await;
    w.expect_err(r, "DEPENDENCIA_PENDENTE").await;
    w.archive("limite-saque").await;
    w.kg.changes_write("demo", &meta("teste"), false, |tx| {
        tx.start("filha", Some(1))
    })
    .await
    .unwrap();
}

// ------------------------------------------------------------------ life cycle

#[tokio::test]
async fn approval_needs_a_person_and_records_who_session_revision_and_instant() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.propose("limite-saque", 1).await.unwrap();
    for name in ["teste", "claude", "Codex", "kg-orquestrador", "gpt-6"] {
        let r = w.approve_by("limite-saque", 1, name, "ok", "teste").await;
        w.expect_err(r, "APROVACAO_NAO_HUMANA").await;
    }
    let r = w.approve_by("limite-saque", 1, "", "ok", "teste").await;
    w.expect_err(r, "APROVACAO_HUMANA_AUSENTE").await;
    let r = w.approve_by("limite-saque", 1, "Rafael", "", "teste").await;
    w.expect_err(r, "APROVACAO_SEM_CONFIRMACAO").await;
    w.approve_by("limite-saque", 1, "Rafael", "aprovado", "claude")
        .await
        .unwrap();
    let a = w.state("limite-saque").await["aprovacao"].clone();
    assert_eq!(a["aprovadoPor"], "Rafael");
    assert_eq!(a["registradoPor"], "claude");
    assert_eq!(a["sessao"], "s-teste");
    assert_eq!(a["revisao"], 1);
    assert!(a["em"].as_str().unwrap().ends_with('Z'));
}

#[tokio::test]
async fn invalid_transitions() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let k = &w.kg;
    let r = w
        .approve_by("limite-saque", 1, "Rafael", "ok", "teste")
        .await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
    let r = k
        .changes_write("demo", &meta("t"), false, |tx| {
            tx.start("limite-saque", Some(1))
        })
        .await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
    let r = w.archive_at("limite-saque", 1).await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
    let r = w.task("limite-saque", "1.1", "concluida", 1).await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
}

#[tokio::test]
async fn proposing_requires_classification() {
    let w = W::new().await;
    w.create_with(base(), Some(json!({}))).await.unwrap();
    let e = w.propose("limite-saque", 1).await.unwrap_err();
    assert_eq!(code(&e), "TAREFA_SEM_CLASSIFICACAO");
    assert!(e.message.contains("1.1"), "{e:?}");
}

#[tokio::test]
async fn progress_does_not_change_revision_or_invalidate_approval() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.start("limite-saque").await;
    let before = w.state("limite-saque").await;
    w.task("limite-saque", "1.1", "concluida", 1).await.unwrap();
    let after = w.state("limite-saque").await;
    for k in ["revisao", "hash", "aprovacao"] {
        assert_eq!(before[k], after[k], "{k}");
    }
}

#[tokio::test]
async fn changing_an_approved_requirement_invalidates_approval_and_verification() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.start("limite-saque").await;
    w.finish("limite-saque").await;
    w.verify("limite-saque", 1).await.unwrap();
    let mut novo = base();
    novo["deltas"][0]["conteudo"] =
        content("O sistema DEVE recusar saques acima de dois mil.", None);
    let r = w.revise("limite-saque", novo, 1).await.unwrap();
    let e = w.state("limite-saque").await;
    assert_eq!(
        (
            r["revision"].as_i64(),
            r["presentation"].as_str(),
            e["estado"].as_str()
        ),
        (Some(2), Some("desatualizada"), Some("rascunho"))
    );
    assert!(e["aprovacao"].is_null() && e["verificacao"].is_null());
    let r = w.archive_at("limite-saque", 2).await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
    let r =
        w.kg.changes_write("demo", &meta("t"), false, |tx| {
            tx.start("limite-saque", Some(2))
        })
        .await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
    let r = w.propose("limite-saque", 2).await;
    w.expect_err(r, "APRESENTACAO_DESATUALIZADA").await;
}

#[tokio::test]
async fn premature_archiving_is_refused() {
    let w = W::new().await;
    let tasks = json!([{"id": "1.1", "titulo": "A"}, {"id": "1.2", "titulo": "B"}]);
    w.create(with(base(), "tarefas", tasks)).await.unwrap();
    w.start("limite-saque").await;
    w.task("limite-saque", "1.1", "concluida", 1).await.unwrap();
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    let e = w.verify("limite-saque", 1).await.unwrap_err();
    assert_eq!(code(&e), "VERIFICACAO_REPROVADA");
    assert_eq!(
        e.extra.as_ref().unwrap()["matrix"]["tarefasPendentes"],
        json!(["1.2"])
    );
    let r = w.archive_at("limite-saque", 1).await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
}

#[tokio::test]
async fn optional_task_does_not_block_and_dependency_orders() {
    let w = W::new().await;
    let tasks = json!([{"id": "a", "titulo": "A"}, {"id": "b", "titulo": "B", "depende": ["a"]}, {"id": "o", "titulo": "Opcional", "obrigatoria": false}]);
    w.create(with(base(), "tarefas", tasks)).await.unwrap();
    w.start("limite-saque").await;
    let r = w.task("limite-saque", "b", "concluida", 1).await;
    w.expect_err(r, "DEPENDENCIA_PENDENTE").await;
    for t in ["a", "b"] {
        w.task("limite-saque", t, "concluida", 1).await.unwrap();
    }
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    w.archive("limite-saque").await;
}

#[tokio::test]
async fn archiving_is_idempotent() {
    let w = W::new().await;
    w.complete(base()).await;
    let spec = w.spec().await;
    let r = w.archive_at("limite-saque", 1).await.unwrap();
    assert_eq!(r["alreadyArchived"], true, "{r}");
    assert_eq!(w.spec().await, spec);
    assert_eq!(w.spec().await["revisao"], 1);
}

#[tokio::test]
async fn cancelling_keeps_the_history() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.kg.changes_write("demo", &meta("teste"), false, |tx| {
        tx.cancel("limite-saque", "mudou a prioridade")
    })
    .await
    .unwrap();
    let e = w.state("limite-saque").await;
    assert_eq!(e["estado"], "cancelada");
    let ops: Vec<&str> = e["historico"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["operacao"].as_str().unwrap())
        .collect();
    assert_eq!(ops, ["criar", "cancelar"]);
    assert!(
        w.kg.changes_read("demo", |tx| Ok(tx.exists("limite-saque")))
            .await
            .unwrap()
    );
    let r = w.revise("limite-saque", base(), 1).await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
}
