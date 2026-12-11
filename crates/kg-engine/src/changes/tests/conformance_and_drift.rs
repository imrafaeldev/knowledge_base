//! `ConformidadeTest` and `DriftTest`.

use super::*;

async fn prepare(w: &W, finish: bool) {
    w.create(base()).await.unwrap();
    w.start("limite-saque").await;
    if finish {
        w.task("limite-saque", "1.1", "concluida", 1).await.unwrap();
    }
}

async fn row(w: &W) -> Value {
    w.kg.changes_read("demo", |tx| tx.conformance("limite-saque"))
        .await
        .unwrap()["cenarios"][0]
        .clone()
}

#[tokio::test]
async fn done_task_without_evidence_is_unverified() {
    let w = W::new().await;
    prepare(&w, true).await;
    assert_eq!(row(&w).await["estado"], "nao-verificado");
    let e = w.verify("limite-saque", 1).await.unwrap_err();
    assert_eq!(code(&e), "VERIFICACAO_REPROVADA");
}

#[tokio::test]
async fn failing_test_blocks_verifying_and_archiving_until_it_passes() {
    let w = W::new().await;
    prepare(&w, true).await;
    w.evidence("limite-saque", REF, "falhou", "local")
        .await
        .unwrap();
    assert_eq!(row(&w).await["estado"], "falhou");
    assert_eq!(
        w.verify("limite-saque", 1).await.unwrap_err().code,
        "VERIFICACAO_REPROVADA"
    );
    let r = w.archive_at("limite-saque", 1).await;
    w.expect_err(r, "TRANSICAO_INVALIDA").await;
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    w.archive("limite-saque").await;
}

#[tokio::test]
async fn another_environment_does_not_erase_the_failure() {
    let w = W::new().await;
    prepare(&w, true).await;
    w.evidence("limite-saque", REF, "falhou", "ci")
        .await
        .unwrap();
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    assert_eq!(row(&w).await["estado"], "falhou");
}

#[tokio::test]
async fn changed_source_outdates_the_verification_and_blocks_archiving() {
    let w = W::new().await;
    prepare(&w, true).await;
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    w.verify("limite-saque", 1).await.unwrap();
    let file = w.workspace_file(CODIGO);
    fs::write(
        &file,
        fs::read_to_string(&file)
            .unwrap()
            .replace("ErrKYCPendente", "ErrOutro"),
    )
    .unwrap();
    let r = row(&w).await;
    assert_eq!(r["estado"], "desatualizado");
    assert!(r["motivo"].as_str().unwrap().contains("alterada"), "{r}");
    let idx = w.kg.changes_index("demo", &[]).await.unwrap();
    assert_eq!(idx[0]["verificacaoDesatualizada"], true);
    let get =
        w.kg.change_read(
            "demo",
            &ReadOptions {
                id: "limite-saque".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(get["verificacaoDesatualizada"], true);
    let view =
        w.kg.change_view("demo", "limite-saque", None)
            .await
            .unwrap();
    assert_eq!(view["verificacaoDesatualizada"], true);
    assert_eq!(
        w.archive_at("limite-saque", 1).await.unwrap_err().code,
        "VERIFICACAO_REPROVADA"
    );
    assert_eq!(w.state("limite-saque").await["estado"], "em-implementacao");
    assert!(!w.has_spec().await);
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    w.archive("limite-saque").await;
}

#[tokio::test]
async fn evidence_of_a_previous_revision_is_outdated() {
    let w = W::new().await;
    prepare(&w, true).await;
    w.evidence("limite-saque", REF, "aprovado", "local")
        .await
        .unwrap();
    w.revise(
        "limite-saque",
        with(base(), "objetivo", json!("Objetivo novo.")),
        1,
    )
    .await
    .unwrap();
    assert_eq!(row(&w).await["estado"], "desatualizado");
}

#[tokio::test]
async fn exception_needs_justification_and_a_person_and_is_not_proof() {
    let w = W::new().await;
    prepare(&w, true).await;
    let base_ev = json!({"cenario": REF, "tipo": "excecao"});
    let with_ev = |extra: Value| {
        let mut b = base_ev.clone();
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };
    for (data, want) in [
        (base_ev.clone(), "EVIDENCIA_INCOMPLETA"),
        (
            with_ev(json!({"justificativa": "sem ambiente"})),
            "APROVACAO_HUMANA_AUSENTE",
        ),
        (
            with_ev(json!({"justificativa": "x", "aprovadoPor": "claude", "confirmacao": "ok"})),
            "APROVACAO_NAO_HUMANA",
        ),
    ] {
        let r = w.evidence_data("limite-saque", data).await;
        w.expect_err(r, want).await;
    }
    w.evidence_data("limite-saque", with_ev(json!({"justificativa": "depende do banco de produção", "aprovadoPor": "Rafael", "confirmacao": "aceito sem teste"})))
        .await
        .unwrap();
    let r = row(&w).await;
    assert_eq!(r["estado"], "nao-verificado");
    assert_eq!(r["excecao"]["aprovadoPor"], "Rafael");
    let v = w.verify("limite-saque", 1).await;
    // a scenario with only an exception does not become proof: the summary still says so
    let m = match v {
        Ok(r) => r["matrix"].clone(),
        Err(e) => e.extra.as_ref().unwrap()["matrix"].clone(),
    };
    assert_eq!(
        (
            m["resumo"]["excecoes"].as_i64(),
            m["resumo"]["aprovado"].as_i64()
        ),
        (Some(1), Some(0)),
        "{m}"
    );
}

#[tokio::test]
async fn exception_does_not_hide_a_failure() {
    let w = W::new().await;
    prepare(&w, true).await;
    w.evidence("limite-saque", REF, "falhou", "local")
        .await
        .unwrap();
    w.evidence_data("limite-saque", json!({"cenario": REF, "tipo": "excecao", "justificativa": "x", "aprovadoPor": "Rafael", "confirmacao": "ok"})).await.unwrap();
    assert_eq!(
        w.verify("limite-saque", 1).await.unwrap_err().code,
        "VERIFICACAO_REPROVADA"
    );
}

#[tokio::test]
async fn incomplete_or_out_of_scenario_evidence() {
    let w = W::new().await;
    prepare(&w, true).await;
    let good = json!({"cenario": REF, "tipo": "teste", "resultado": "aprovado", "ambiente": "local", "comando": "x", "fontes": [FONTE]});
    let cases: [(&str, Value, &str); 7] = [
        ("comando", Value::Null, "EVIDENCIA_INCOMPLETA"),
        ("ambiente", Value::Null, "EVIDENCIA_INCOMPLETA"),
        ("fontes", json!([]), "EVIDENCIA_INCOMPLETA"),
        ("cenario", json!("x#y#z"), "CENARIO_NAO_APLICAVEL"),
        (
            "fontes",
            json!(["codigo:enginex-wallet:nao-existe.go"]),
            "EVIDENCIA_FONTE_INVALIDA",
        ),
        ("tipo", json!("inspecao"), "EVIDENCIA_INCOMPLETA"),
        ("resultado", json!("talvez"), "EVIDENCIA_INVALIDA"),
    ];
    for (field, value, want) in cases {
        let mut data = good.clone();
        if value.is_null() {
            data.as_object_mut().unwrap().remove(field);
        } else {
            data[field] = value;
        }
        let r = w.evidence_data("limite-saque", data).await;
        w.expect_err(r, want).await;
    }
    let ev = w.evidence_data("limite-saque", good).await.unwrap()["evidence"].clone();
    assert_eq!(
        (ev["revisao"].as_i64(), ev["origem"].as_str()),
        (Some(1), Some("declarado"))
    );
    assert!(
        ev["fontes"][0]["hash"]
            .as_str()
            .is_some_and(|h| !h.is_empty())
    );
}

// ------------------------------------------------------------------ drift

#[tokio::test]
async fn change_outside_a_change_is_flagged_and_the_requirement_is_kept() {
    let w = W::new().await;
    let mut c = base();
    c["deltas"][0]["conteudo"]["nos"] = json!([RULE]);
    c["deltas"][0]["conteudo"]["fontes"] = json!([FONTE]);
    w.complete(c).await;
    assert_eq!(
        w.kg.drift_report("demo", &meta("teste"), false)
            .await
            .unwrap()["achados"],
        json!([])
    );
    let spec = w.spec().await;
    let file = w.workspace_file(CODIGO);
    fs::write(
        &file,
        fs::read_to_string(&file)
            .unwrap()
            .replace("Aprovado", "Liberado"),
    )
    .unwrap();
    let r =
        w.kg.drift_report("demo", &meta("teste"), true)
            .await
            .unwrap();
    let found = r["achados"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["tipo"] == "divergencia")
        .unwrap()
        .clone();
    assert_eq!(
        (found["requisito"].as_str(), found["situacao"].as_str()),
        (Some("saque/limite#limite-diario"), Some("alterada"))
    );
    assert!(
        found["contexto"].as_str().unwrap().contains("limite-saque"),
        "{found}"
    );
    assert!(found["acao"].as_str().unwrap().contains("Change"));
    assert_eq!(r["registrado"], true);
    assert_eq!(w.spec().await, spec);
    let kept =
        w.kg.changes_read("demo", |tx| tx.read_registry("drift"))
            .await
            .unwrap();
    assert!(!kept["achados"].as_array().unwrap().is_empty());
    assert_eq!(kept["por"], "teste");
}

#[tokio::test]
async fn requirement_without_traceability_is_listed() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.start("limite-saque").await;
    w.task("limite-saque", "1.1", "concluida", 1).await.unwrap();
    w.evidence_data("limite-saque", json!({"cenario": REF, "tipo": "excecao", "justificativa": "x", "aprovadoPor": "Rafael", "confirmacao": "ok"})).await.unwrap();
    w.archive("limite-saque").await;
    let r =
        w.kg.drift_report("demo", &meta("teste"), false)
            .await
            .unwrap();
    assert_eq!(r["semRastreio"], json!(["saque/limite#limite-diario"]));
}
