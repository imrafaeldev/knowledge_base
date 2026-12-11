//! `ConcorrenciaTest`: concurrent writes from the same base, competing Changes and the rebase.

use super::*;

fn revise_objective(i: usize) -> Value {
    with(base(), "objetivo", json!(format!("Objetivo {i}")))
}

#[tokio::test]
async fn writes_from_the_same_base_second_gets_the_diff() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.revise("limite-saque", revise_objective(1), 1)
        .await
        .unwrap();
    let e = w
        .revise("limite-saque", revise_objective(2), 1)
        .await
        .unwrap_err();
    assert_eq!(code(&e), "REVISAO_CONFLITANTE");
    let extra = e.extra.as_ref().unwrap();
    assert_eq!(extra["currentRevision"], 2);
    assert_eq!(extra["diff"][0]["secao"], "objetivo");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_writers_only_one_wins() {
    for round in 0..4 {
        let w = W::new().await;
        w.create(base()).await.unwrap();
        let engines = [w.kg.clone(), w.second().await, w.second().await];
        let mut handles = Vec::new();
        for i in 0..6 {
            let kg = engines[i % 3].clone();
            handles.push(tokio::spawn(async move {
                let input = ChangeInput {
                    contract: revise_objective(i),
                    classifications: json!({"1.1": class()}),
                    ..Default::default()
                };
                kg.changes_write("demo", &meta(&format!("agente{i}")), false, |tx| {
                    tx.revise("limite-saque", &input, Some(1))
                })
                .await
            }));
        }
        let mut results = Vec::new();
        for h in handles {
            results.push(match h.await.unwrap() {
                Ok(_) => "ok".to_string(),
                Err(e) => e.code,
            });
        }
        results.sort();
        let mut want = vec!["REVISAO_CONFLITANTE".to_string(); 5];
        want.push("ok".into());
        want.sort();
        assert_eq!(results, want, "round {round}");
        assert_eq!(w.revision("limite-saque").await, 2);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn writers_on_different_changes_both_commit() {
    for round in 0..4 {
        let w = W::new().await;
        let other = w.second().await;
        let a = {
            let kg = w.kg.clone();
            tokio::spawn(async move {
                let i = ChangeInput {
                    contract: contract("a"),
                    classifications: json!({"1.1": class()}),
                    ..Default::default()
                };
                kg.changes_write("demo", &meta("a"), false, |tx| tx.create(&i, false))
                    .await
            })
        };
        let b = tokio::spawn(async move {
            let c = with(
                contract("b"),
                "deltas",
                json!([{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso", "nome": "Aviso", "conteudo": content(DAILY, None)}]),
            );
            let i = ChangeInput {
                contract: c,
                classifications: json!({"1.1": class()}),
                ..Default::default()
            };
            other
                .changes_write("demo", &meta("b"), false, |tx| tx.create(&i, false))
                .await
        });
        a.await.unwrap().unwrap();
        b.await.unwrap().unwrap();
        let ids =
            w.kg.changes_read("demo", |tx| Ok(tx.change_ids()))
                .await
                .unwrap();
        assert_eq!(ids, ["a", "b"], "round {round}");
    }
}

async fn competing() -> W {
    let w = W::new().await;
    w.complete(base()).await;
    let a = with(
        contract("a"),
        "deltas",
        json!([modify("O sistema DEVE fazer A.")]),
    );
    let b = with(
        contract("b"),
        "deltas",
        json!([modify("O sistema DEVE fazer B.")]),
    );
    w.create(a).await.unwrap();
    w.create(b).await.unwrap();
    w
}

#[tokio::test]
async fn two_changes_on_one_requirement_the_second_needs_a_rebase() {
    let w = competing().await;
    w.propose("a", 1).await.unwrap();
    w.propose("b", 1).await.unwrap();
    let r = w.approve_by("a", 1, "Rafael", "ok", "teste").await;
    let e = w.expect_err(r, "CONFLITO_BLOQUEANTE").await;
    let conflict = e.errors.as_ref().unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    w.kg.changes_write("demo", &meta("teste"), false, |tx| {
        tx.resolve_conflict("a", &conflict, "a", "A é urgente", None, None)
    })
    .await
    .unwrap();
    w.start("a").await;
    let r = w.approve_by("b", 1, "Rafael", "ok", "teste").await;
    w.expect_err(r, "CONFLITO_BLOQUEANTE").await;
    w.finish("a").await;
    w.archive("a").await;
    let r = w.approve_by("b", 1, "Rafael", "ok", "teste").await;
    w.expect_err(r, "BASELINE_DIVERGENTE").await;
    let c =
        w.kg.changes_read("demo", |tx| tx.conflicts("b"))
            .await
            .unwrap();
    let divergent = c["conflicts"][0].clone();
    assert_eq!(
        (divergent["tipo"].as_str(), divergent["bloqueia"].as_bool()),
        (Some("baseline-divergente"), Some(true))
    );
    let id = divergent["id"].as_str().unwrap().to_string();
    let r =
        w.kg.changes_write("demo", &meta("teste"), false, |tx| {
            tx.resolve_conflict("b", &id, "b", "x", None, None)
        })
        .await;
    w.expect_err(r, "CONFLITO_EXIGE_REBASE").await;
    let r =
        w.kg.changes_write("demo", &meta("teste"), false, |tx| {
            tx.rebase("b", Some(1), &json!({}), None)
        })
        .await;
    w.expect_err(r, "REBASE_SEM_RESOLUCAO").await;
    let res = json!({"d1": {"acao": "manter", "justificativa": "B sobrepõe A"}});
    let r =
        w.kg.changes_write("demo", &meta("teste"), false, |tx| {
            tx.rebase("b", Some(1), &res, None)
        })
        .await
        .unwrap();
    assert_eq!(
        (r["revision"].as_i64(), r["presentation"].as_str()),
        (Some(2), Some("atual"))
    );
    w.start("b").await;
    w.finish("b").await;
    w.archive("b").await;
    let s = w.spec().await;
    assert!(
        s["requisitos"][0]["enunciado"]
            .as_str()
            .unwrap()
            .contains("fazer B")
    );
    assert_eq!(s["requisitos"][0]["revisao"], 3);
}

#[tokio::test]
async fn archiving_revalidates_the_baseline_even_when_verified() {
    let w = competing().await;
    for cid in ["a", "b"] {
        w.propose(cid, 1).await.unwrap();
    }
    let c =
        w.kg.changes_read("demo", |tx| tx.conflicts("b"))
            .await
            .unwrap();
    let id = c["conflicts"][0]["id"].as_str().unwrap().to_string();
    w.kg.changes_write("demo", &meta("teste"), false, |tx| {
        tx.resolve_conflict("b", &id, "b", "B primeiro", None, None)
    })
    .await
    .unwrap();
    w.start("b").await;
    w.finish("b").await;
    w.archive("b").await;
    let r = w.approve_by("a", 1, "Rafael", "ok", "teste").await;
    w.expect_err(r, "BASELINE_DIVERGENTE").await;
}

#[tokio::test]
async fn disjoint_changes_coexist() {
    let w = W::new().await;
    w.create(contract("a")).await.unwrap();
    let b = json!({"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso", "nome": "Aviso",
        "conteudo": content(DAILY, Some(vec![scenario("c2", "C2")]))});
    let tasks = json!([{"id": "1.1", "titulo": "Avisar", "escopo": ["docs/aviso.md"]}]);
    w.create(with(
        with(contract("b"), "deltas", json!([b])),
        "tarefas",
        tasks,
    ))
    .await
    .unwrap();
    for cid in ["a", "b"] {
        w.start(cid).await;
        w.finish(cid).await;
    }
    w.archive("a").await;
    w.archive("b").await;
    let ids: Vec<String> = w.spec().await["requisitos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, ["aviso", "limite-diario"]);
}
