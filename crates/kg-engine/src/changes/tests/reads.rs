//! `ApresentacaoTest`, `FaseTest` and the read functions of the viewer, MCP and CLI.

use super::*;

#[tokio::test]
async fn roadmap_empty_project_has_no_phases() {
    let w = W::new().await;
    let result = w.kg.roadmap("demo", false).await.unwrap();
    assert_eq!(result["phases"], json!([]));
    assert_eq!(result["totals"]["changes"], 0);
}

#[tokio::test]
async fn roadmap_only_marks_unstarted_unblocked_changes_ready() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let result = w.kg.roadmap("demo", false).await.unwrap();
    let changes = result["phases"][0]["changes"].as_array().unwrap();
    assert_eq!(result["phases"][0]["id"], "sem-fase");
    assert_eq!(changes[0]["id"], "limite-saque");
    assert_eq!(changes[0]["ready"], true);
    assert_eq!(changes[0]["tasks"]["total"], 1);
}

#[test]
fn roadmap_phase_ids_sort_naturally() {
    let mut phases = ["F10", "F2", "F1"];
    phases.sort_by_key(|phase| natural_key(phase));
    assert_eq!(phases, ["F1", "F2", "F10"]);
}

#[tokio::test]
async fn home_summarizes_graph_and_recent_activity() {
    let w = W::new().await;
    let home = w.kg.home("demo", 14).await.unwrap();
    assert_eq!(home["days"], 14);
    assert_eq!(home["totals"]["nodes"], 2);
    assert_eq!(home["byDay"].as_array().unwrap().len(), 14);
    assert_eq!(home["week"]["events"], 2);
    assert_eq!(home["recent"].as_array().unwrap().len(), 2);
    let node = home["recent"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == SERVICE)
        .unwrap();
    assert_eq!(node["link"], "index.html#sel=service%3Aenginex-wallet");
    assert_eq!(node["removed"], false);
    assert!(w.kg.home("demo", 0).await.is_err());
}

#[tokio::test]
async fn multi_project_report_combines_tasks_and_marks_origins() {
    let w = W::new().await;
    w.kg.create_project("outro", Some(w.dir.path().to_str().unwrap()), None)
        .await
        .unwrap();
    let meta = WriteMeta {
        task: Some("IE-1".into()),
        ..meta("agente")
    };
    for project in ["demo", "outro"] {
        w.kg.add_node(
            project,
            NewNode {
                kind: "concept".into(),
                title: format!("Conceito {project}"),
                summary: "Conhecimento da tarefa.".into(),
                sources: vec![parse_short("conversa:teste").unwrap()],
                no_domain: true,
                ..Default::default()
            },
            &meta,
        )
        .await
        .unwrap();
    }
    let projects = vec!["demo".into(), "outro".into()];
    let report =
        w.kg.task_report_multi(&projects, "ie-1", None)
            .await
            .unwrap();
    assert_eq!(report["data"]["counts"]["nodes"], 2);
    assert_eq!(report["data"]["projects"], json!(["demo", "outro"]));
    assert_eq!(report["data"]["knowledge"].as_array().unwrap().len(), 2);
    assert!(
        report["markdown"]
            .as_str()
            .unwrap()
            .starts_with("# Tarefa ie-1\n")
    );
    let index = w.kg.tasks_multi(&projects).await.unwrap();
    assert_eq!(index.len(), 1);
    assert_eq!(index[0]["projects"], json!(["demo", "outro"]));
    let duplicate_projects = vec!["demo".into(), "demo".into(), "outro".into()];
    let report =
        w.kg.task_report_multi(&duplicate_projects, "ie-1", None)
            .await
            .unwrap();
    assert_eq!(report["data"]["counts"]["nodes"], 2);
    assert_eq!(
        w.kg.task_report_multi(&projects, "desconhecida", None)
            .await
            .unwrap_err()
            .code,
        "TASK_UNKNOWN"
    );
}

#[tokio::test]
async fn multi_project_report_includes_canvas_only_task() {
    let w = W::new().await;
    let doc = json!({"versao": 1, "titulo": "Somente canvas", "tags": ["tarefa-ie-9"],
        "blocos": [{"id": "texto", "tipo": "markdown", "texto": "Explicação."}]});
    w.kg.canvas_create("demo", &doc, Some("somente-canvas"), &meta("autor"), false)
        .await
        .unwrap();
    let report =
        w.kg.task_report_multi(&["demo".into()], "ie-9", None)
            .await
            .unwrap();
    assert_eq!(report["data"]["counts"]["nodes"], 0);
    assert_eq!(report["data"]["counts"]["canvases"], 1);
    assert!(
        report["markdown"]
            .as_str()
            .unwrap()
            .contains("[Somente canvas](http://127.0.0.1:8765/demo/index.html#c=somente-canvas)")
    );
}

impl W {
    async fn canvas(&self, cid: &str) -> Value {
        self.kg
            .changes_read("demo", |tx| Ok(tx.read_change(cid)?["canvas"].clone()))
            .await
            .unwrap()
    }

    async fn canvas_hash(&self, cid: &str) -> String {
        self.change(cid).await["manifesto"]["canvas"]["conteudo"]
            .as_str()
            .unwrap()
            .to_string()
    }

    async fn publish(
        &self,
        cid: &str,
        rev: i64,
        canvas: Option<Value>,
        narrative: Option<Value>,
        base: Option<String>,
    ) -> Result<Value> {
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.publish(
                    cid,
                    Some(rev),
                    canvas.clone(),
                    narrative.as_ref(),
                    base.clone(),
                )
            })
            .await
    }

    async fn read(&self, opts: ReadOptions) -> Result<Value> {
        self.kg.change_read("demo", &opts).await
    }
}

fn opts(items: &[&str], sections: &[&str]) -> ReadOptions {
    ReadOptions {
        id: "limite-saque".into(),
        items: items.iter().map(|s| s.to_string()).collect(),
        sections: sections.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

fn norm_blocks(doc: &Value) -> Vec<Value> {
    kg_core::norms::presentation::norm_blocks(doc)
        .into_iter()
        .map(|(_, b)| b)
        .collect()
}

// ------------------------------------------------------------------ presentation

#[tokio::test]
async fn generated_canvas_covers_everything_and_renders() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let doc = w.canvas("limite-saque").await;
    let refs: std::collections::HashSet<String> = norm_blocks(&doc)
        .iter()
        .flat_map(|b| {
            b["itens"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_str().unwrap().to_string())
        })
        .collect();
    let contract = model::normalize_contract(&base(), true).unwrap();
    for (item, _, _) in model::normative_items(&contract) {
        assert!(refs.contains(&item), "{item} not covered");
    }
    assert_eq!(
        doc["mudanca"],
        json!({"id": "limite-saque", "revisao": 1, "hash": w.state("limite-saque").await["hash"]})
    );
    let resolved =
        w.kg.changes_read("demo", |tx| tx.resolved_canvas("limite-saque"))
            .await
            .unwrap();
    let text = serde_json::to_string(&resolved["canvas"]).unwrap();
    assert!(!text.contains("\"norma\""), "{text}");
    assert!(text.contains("Acima do limite"));
}

#[tokio::test]
async fn omitted_scenario_is_pointed_out_and_the_previous_valid_canvas_stays() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let before = w.change("limite-saque").await;
    let mut doc = w.canvas("limite-saque").await;
    let reference = format!("cenario:{REF}");
    for sec in doc["secoes"].as_array_mut().unwrap() {
        for b in sec["blocos"].as_array_mut().unwrap() {
            if b["tipo"] == "norma" {
                b["itens"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|i| i != &json!(reference));
            }
        }
    }
    let base_hash = w.canvas_hash("limite-saque").await;
    let e = w
        .publish("limite-saque", 1, Some(doc), None, Some(base_hash))
        .await
        .unwrap_err();
    let all = format!("{e:?}");
    assert!(all.contains("COBERTURA_INCOMPLETA"), "{all}");
    assert!(all.contains(&reference), "{all}");
    let after = w.change("limite-saque").await;
    assert_eq!(
        (&after["canvas"], &after["estado"]["hash"]),
        (&before["canvas"], &before["estado"]["hash"])
    );
}

#[tokio::test]
async fn invented_reference_is_refused() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let mut doc = w.canvas("limite-saque").await;
    doc["secoes"].as_array_mut().unwrap().push(json!({"id": "x", "titulo": "X", "blocos": [
        {"id": "z", "tipo": "norma", "visao": "requisitos", "itens": ["requisito:inventado#novo"]}]}));
    let base_hash = w.canvas_hash("limite-saque").await;
    let e = w
        .publish("limite-saque", 1, Some(doc), None, Some(base_hash))
        .await
        .unwrap_err();
    assert!(
        format!("{e:?}").contains("REFERENCIA_NORMATIVA_INVALIDA"),
        "{e:?}"
    );
}

#[tokio::test]
async fn changed_toon_makes_the_old_canvas_block_approval_until_regenerated() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.revise(
        "limite-saque",
        with(base(), "objetivo", json!("Outro objetivo.")),
        1,
    )
    .await
    .unwrap();
    assert_eq!(
        w.kg.changes_index("demo", &[]).await.unwrap()[0]["apresentacao"],
        "desatualizada"
    );
    let v =
        w.kg.change_view("demo", "limite-saque", None)
            .await
            .unwrap();
    assert!(
        v["aviso"].as_str().unwrap().contains("desatualizado"),
        "{v}"
    );
    let r = w.propose("limite-saque", 2).await;
    w.expect_err(r, "APRESENTACAO_DESATUALIZADA").await;
    w.publish("limite-saque", 2, None, None, None)
        .await
        .unwrap();
    w.approve("limite-saque").await;
}

#[tokio::test]
async fn narrative_is_kept_and_regenerating_does_not_change_the_semantics() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.approve("limite-saque").await;
    let before = w.state("limite-saque").await;
    w.publish(
        "limite-saque",
        1,
        None,
        Some(json!([{"id": "n1", "tipo": "markdown", "texto": "Explicação para quem aprova."}])),
        None,
    )
    .await
    .unwrap();
    let after = w.state("limite-saque").await;
    for k in ["revisao", "hash", "aprovacao"] {
        assert_eq!(before[k], after[k], "{k}");
    }
    let doc = w.canvas("limite-saque").await;
    let ids: Vec<&str> = doc["secoes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"narrativa"), "{ids:?}");
    let r = w.publish("limite-saque", 1, None, Some(json!([{"id": "n2", "tipo": "markdown", "texto": "O sistema DEVE fazer algo novo."}])), None).await.unwrap();
    let warning = r["warnings"][0]["mensagem"]
        .as_str()
        .or(r["warnings"][0]["message"].as_str())
        .unwrap();
    assert!(
        warning.contains("obligation") || warning.contains("obrigação"),
        "{r}"
    );
}

#[tokio::test]
async fn replacing_the_current_presentation_needs_the_base() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let mut doc = w.canvas("limite-saque").await;
    doc["titulo"] = "Outro título".into();
    let e = w
        .publish("limite-saque", 1, Some(doc.clone()), None, None)
        .await
        .unwrap_err();
    assert_eq!(code(&e), "APRESENTACAO_CONFLITANTE");
    let hash = e.extra.as_ref().unwrap()["canvasHash"]
        .as_str()
        .unwrap()
        .to_string();
    w.publish(
        "limite-saque",
        1,
        Some(doc.clone()),
        None,
        Some(hash.clone()),
    )
    .await
    .unwrap();
    let again = w
        .publish("limite-saque", 1, Some(doc), None, Some(hash))
        .await;
    w.expect_err(again, "APRESENTACAO_CONFLITANTE").await;
}

#[tokio::test]
async fn history_by_revision_and_the_view_navigates_within_one_revision() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.revise(
        "limite-saque",
        with(base(), "objetivo", json!("Objetivo da revisão dois.")),
        1,
    )
    .await
    .unwrap();
    w.publish("limite-saque", 2, None, None, None)
        .await
        .unwrap();
    let v1 = serde_json::to_string(
        &w.kg
            .change_view("demo", "limite-saque", Some(1))
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(v1.contains("Recusar saques acima do limite diário."));
    assert!(!v1.contains("Objetivo da revisão dois."));
    assert!(
        serde_json::to_string(
            &w.kg
                .change_view("demo", "limite-saque", None)
                .await
                .unwrap()
        )
        .unwrap()
        .contains("Objetivo da revisão dois.")
    );
    let d =
        w.kg.change_diff_view("demo", "limite-saque", None, None)
            .await
            .unwrap();
    let sections: Vec<&str> = d["mudancas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["secao"].as_str().unwrap())
        .collect();
    assert_eq!(sections, ["objetivo"]);
    assert_eq!((d["de"].as_i64(), d["para"].as_i64()), (Some(1), Some(2)));
}

// ------------------------------------------------------------------ phase

#[tokio::test]
async fn phase_on_an_approved_change_makes_no_revision_and_keeps_the_approval() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.approve("limite-saque").await;
    let before = w.state("limite-saque").await;
    let set = |p: Value| {
        let kg = w.kg.clone();
        async move {
            kg.changes_write("demo", &meta("teste"), false, |tx| {
                tx.set_phase("limite-saque", &p)
            })
            .await
        }
    };
    let r = set(json!({"id": "F2", "nome": "Operação universal"}))
        .await
        .unwrap();
    assert_eq!(r["changed"], true);
    let after = w.state("limite-saque").await;
    assert_eq!(
        after["fase"],
        json!({"id": "F2", "nome": "Operação universal"})
    );
    for k in ["revisao", "hash", "aprovacao"] {
        assert_eq!(before[k], after[k], "{k}");
    }
    assert_eq!(after["estado"], "aprovada");
    let last = after["historico"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        (last["operacao"].as_str(), last["fase"].as_str()),
        (Some("fase"), Some("F2"))
    );
    w.kg.changes_write("demo", &meta("teste"), false, |tx| {
        tx.start("limite-saque", Some(1))
    })
    .await
    .unwrap();
    assert_eq!(
        set(json!({"id": "F2", "nome": "Operação universal"}))
            .await
            .unwrap()["changed"],
        false
    );
    let got = w.kg.change_read("demo", &opts(&[], &[])).await.unwrap();
    assert_eq!(got["fase"]["id"], "F2");
    assert_eq!(
        w.kg.changes_index("demo", &[]).await.unwrap()[0]["fase"]["id"],
        "F2"
    );
}

#[tokio::test]
async fn invalid_phase_is_refused_with_path_and_hint() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    for (bad, path) in [
        (json!({"id": "fase dois"}), "fase.id"),
        (json!({"id": "F2", "nome": "a\nb"}), "fase.nome"),
        (json!({"id": "F2", "extra": 1}), "fase"),
    ] {
        let e =
            w.kg.changes_write("demo", &meta("teste"), false, |tx| {
                tx.set_phase("limite-saque", &bad)
            })
            .await
            .unwrap_err();
        assert_eq!(code(&e), "FASE_INVALIDA");
        assert_eq!(e.path.as_deref(), Some(path));
        assert!(e.hint.is_some());
    }
    assert!(w.state("limite-saque").await.get("fase").is_none());
}

#[tokio::test]
async fn phase_on_an_archived_change_and_removal() {
    let w = W::new().await;
    w.complete(base()).await;
    let set = |p: Value| {
        let kg = w.kg.clone();
        async move {
            kg.changes_write("demo", &meta("teste"), false, |tx| {
                tx.set_phase("limite-saque", &p)
            })
            .await
        }
    };
    set(json!({"id": "F0"})).await.unwrap();
    let e = w.state("limite-saque").await;
    assert_eq!(
        (e["estado"].as_str(), &e["fase"]),
        (Some("arquivada"), &json!({"id": "F0"}))
    );
    set(Value::Null).await.unwrap();
    assert!(w.state("limite-saque").await.get("fase").is_none());
}

#[tokio::test]
async fn phase_in_the_contract_goes_to_the_state_outside_the_hash() {
    let w = W::new().await;
    let r = w
        .create(with(base(), "fase", json!({"id": "F1"})))
        .await
        .unwrap();
    let without = model::contract_hash(&model::normalize_contract(&base(), true).unwrap()).unwrap();
    assert_eq!(r["hash"], without);
    assert_eq!(w.state("limite-saque").await["fase"], json!({"id": "F1"}));
    let toon =
        w.kg.store()
            .get_document("demo", "legacy/changes", "changes/limite-saque/change.toon")
            .await
            .unwrap()
            .unwrap()
            .body;
    assert!(!toon.contains("fase"));
    let r = w
        .revise("limite-saque", with(base(), "fase", json!("F3")), 1)
        .await
        .unwrap();
    assert_eq!(
        (
            r["revision"].as_i64(),
            w.state("limite-saque").await["fase"].clone()
        ),
        (Some(1), json!({"id": "F3"}))
    );
}

// ------------------------------------------------------------------ viewer, MCP and CLI reads

fn rename_delta() -> Value {
    json!({"id": "d1", "capacidade": CAP, "operacao": "renomear", "requisito": "limite-diario", "novoNome": "Teto diário"})
}

#[tokio::test]
async fn index_lists_revision_progress_presentation_and_conflicts() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    w.create(with(contract("outra"), "deltas", json!([{"id": "d1", "capacidade": "pagamento/x", "operacao": "adicionar", "requisito": "r", "nome": "R", "conteudo": content(DAILY, None)}]))).await.unwrap();
    w.start("outra").await;
    w.finish("outra").await;
    w.archive("outra").await;
    let all = w.kg.changes_index("demo", &[]).await.unwrap();
    // open Changes first, then the archived ones
    assert_eq!(
        all.iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["limite-saque", "outra"]
    );
    let c = &all[0];
    for k in [
        "id",
        "titulo",
        "objetivo",
        "estado",
        "revisao",
        "apresentacao",
        "fase",
        "tarefas",
        "capacidades",
        "conflitosBloqueantes",
        "atualizadoEm",
        "importada",
        "verificacaoDesatualizada",
    ] {
        assert!(c.get(k).is_some(), "missing {k}: {c}");
    }
    assert_eq!(c["tarefas"], json!({"total": 1, "concluidas": 0}));
    assert_eq!(all[1]["tarefas"], json!({"total": 1, "concluidas": 1}));
    assert_eq!(c["capacidades"], json!(["saque/limite"]));
    let only =
        w.kg.changes_index("demo", &["arquivada".to_string()])
            .await
            .unwrap();
    assert_eq!(only.len(), 1);
}

#[tokio::test]
async fn get_by_section_item_toon_and_revision() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let whole = w.read(opts(&[], &[])).await.unwrap();
    assert_eq!(whole["revisao"], 1);
    for k in [
        "contrato",
        "progresso",
        "aprovacao",
        "verificacao",
        "consolidacao",
        "hash",
        "canvasHash",
        "apresentacao",
    ] {
        assert!(whole.get(k).is_some(), "{k}");
    }
    let items = w
        .read(opts(&["delta:d1", "tarefa:1.1"], &[]))
        .await
        .unwrap();
    assert_eq!(
        items["itens"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["delta:d1", "tarefa:1.1"]
    );
    assert!(items["itens"]["tarefa:1.1"].get("execucao").is_some());
    let req = w
        .read(opts(
            &[
                &format!("requisito:{CAP}#limite-diario"),
                &format!("cenario:{REF}"),
                "decisao:dec1",
            ],
            &[],
        ))
        .await
        .unwrap();
    assert!(req["itens"][format!("requisito:{CAP}#limite-diario")]["vigente"].is_null());
    assert_eq!(
        req["itens"][format!("cenario:{REF}")]["id"],
        "acima-do-limite"
    );
    let e = w.read(opts(&["delta:zzz"], &[])).await.unwrap_err();
    assert_eq!(code(&e), "ITEM_INEXISTENTE");
    let toon = w
        .read(ReadOptions {
            toon: true,
            ..opts(&[], &[])
        })
        .await
        .unwrap();
    assert!(
        toon["toon"]
            .as_str()
            .unwrap()
            .starts_with("esquema: 1\nid: limite-saque\n"),
        "{}",
        toon["toon"]
    );
    let sec = w.read(opts(&[], &["objetivo", "progresso"])).await.unwrap();
    assert_eq!(sec["progresso"]["1.1"]["nivel"], "simples");
    assert_eq!(sec["progresso"]["1.1"]["status"], "pendente");
    assert!(sec.get("deltas").is_none() && sec.get("contrato").is_none());
    let e = w.read(opts(&[], &["nada"])).await.unwrap_err();
    assert_eq!(code(&e), "SECAO_INEXISTENTE");
    let st = w
        .read(ReadOptions {
            toon: true,
            ..opts(&[], &["estado"])
        })
        .await
        .unwrap();
    assert!(st["toon"].as_str().unwrap().contains("estado: rascunho"));
    // an older revision: its contract, today's progress
    w.revise(
        "limite-saque",
        with(base(), "objetivo", json!("Objetivo dois.")),
        1,
    )
    .await
    .unwrap();
    let old = w
        .read(ReadOptions {
            revision: Some(1),
            ..opts(&[], &["objetivo"])
        })
        .await
        .unwrap();
    let cur = w.read(opts(&[], &["objetivo"])).await.unwrap();
    assert_eq!(
        (
            old["revisao"].as_i64(),
            old["revisaoAtual"].as_i64(),
            old["objetivo"].as_str()
        ),
        (
            Some(1),
            Some(2),
            Some("Recusar saques acima do limite diário.")
        )
    );
    assert_eq!(cur["objetivo"], "Objetivo dois.");
    assert!(old.get("hash").is_none() && cur.get("hash").is_some());
    let e = w
        .read(ReadOptions {
            revision: Some(9),
            ..opts(&[], &[])
        })
        .await
        .unwrap_err();
    assert_eq!(code(&e), "REVISAO_INEXISTENTE");
}

#[tokio::test]
async fn specs_index_and_one_requirement_with_traceability_history_and_toon() {
    let w = W::new().await;
    assert_eq!(
        w.kg.spec_index("demo").await.unwrap(),
        json!({"autoridade": "nenhuma", "specs": []})
    );
    w.complete(base()).await;
    w.complete(with(
        contract("renomear"),
        "deltas",
        json!([rename_delta()]),
    ))
    .await;
    let idx = w.kg.spec_index("demo").await.unwrap();
    assert_eq!(idx["autoridade"], "em-transicao");
    assert_eq!(idx["specs"][0]["capacidade"], CAP);
    assert_eq!(idx["specs"][0]["requisitos"][0]["nome"], "Teto diário");
    let whole = w.kg.spec_view("demo", CAP, None, true).await.unwrap();
    assert!(
        whole["toon"]
            .as_str()
            .unwrap()
            .contains("capacidade: saque/limite")
    );
    let req =
        w.kg.spec_view("demo", CAP, Some("limite-diario"), false)
            .await
            .unwrap();
    assert_eq!(req["historico"].as_array().unwrap().len(), 2);
    assert!(
        req["historico"][1]["operacoes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["requisito"] == "limite-diario")
    );
    assert!(req["rastreio"].is_object());
    let t =
        w.kg.spec_view("demo", CAP, Some("limite-diario"), true)
            .await
            .unwrap();
    assert!(t["toon"].as_str().unwrap().contains("Teto diário"));
    let e =
        w.kg.spec_view("demo", CAP, Some("nao-existe"), false)
            .await
            .unwrap_err();
    assert_eq!(code(&e), "REQUISITO_INEXISTENTE");
    let e =
        w.kg.spec_view("demo", "outra/cap", None, false)
            .await
            .unwrap_err();
    assert_eq!(code(&e), "SPEC_INEXISTENTE");
    let e =
        w.kg.spec_view("demo", "../x", None, false)
            .await
            .unwrap_err();
    assert_eq!(code(&e), "CAPACIDADE_INVALIDA");
    // nodes that cite the requirement
    let mut c = contract("com-no");
    c["deltas"] = json!([{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "kyc", "nome": "KYC", "conteudo": {"enunciado": DAILY, "cenarios": [scenario("a", "A")], "nos": [RULE]}}]);
    w.complete(c).await;
    let cites =
        w.kg.changes_read("demo", |tx| tx.specs_of_node(RULE))
            .await
            .unwrap();
    assert_eq!(cites[0]["requisito"], "saque/limite#kyc");
}

#[tokio::test]
async fn view_exposes_everything_the_change_page_uses() {
    let w = W::new().await;
    w.create(base()).await.unwrap();
    let v =
        w.kg.change_view("demo", "limite-saque", None)
            .await
            .unwrap();
    for k in [
        "id",
        "titulo",
        "objetivo",
        "escopo",
        "estado",
        "revisao",
        "revisaoAtual",
        "revisoes",
        "apresentacao",
        "aviso",
        "canvas",
        "tarefas",
        "aprovacao",
        "verificacao",
        "verificacaoDesatualizada",
        "bloqueios",
        "historico",
    ] {
        assert!(v.get(k).is_some(), "missing {k}");
    }
    assert_eq!(v["canvas"]["id"], "limite-saque");
    assert_eq!(v["canvas"]["revisao"], 1);
    let e =
        w.kg.change_view("demo", "limite-saque", Some(7))
            .await
            .unwrap_err();
    assert_eq!(code(&e), "REVISAO_INEXISTENTE");
}
