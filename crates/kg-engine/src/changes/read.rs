//! Reads of Changes and specs shared by MCP, CLI and the viewer HTTP routes (port of the read half of
//! `normas/servico.py`).
//!
//! The shapes here are the ones the legacy viewer pages (`changes.js`, `roadmap.js`) consume, so they keep the
//! persisted Portuguese vocabulary (`estado`, `revisao`, `tarefas`…); only messages are English. Reads never write.

use std::collections::BTreeSet;

use kg_core::norms::model::{self, arr, s, strs};
use kg_core::norms::{conformance, impact, presentation};
use kg_core::toon;
use serde_json::{Value, json};

use super::{FINAL, Tx, err, presentation_state};
use crate::{Kg, Result, WriteMeta};

/// Sections `kg_change_get` can return.
pub const SECTIONS: &[&str] = &[
    "motivacao",
    "objetivo",
    "escopo",
    "naoObjetivos",
    "design",
    "dependencias",
    "decisoes",
    "deltas",
    "tarefas",
    "estado",
    "progresso",
    "aprovacao",
    "verificacao",
    "consolidacao",
    "evidencias",
    "historico",
];

/// How much of a Change to read: everything (compact), some `sections`, some `items` (`delta:<id>`,
/// `requisito:<cap>#<req>`, `cenario:<cap>#<req>#<scn>`, `tarefa:<id>`, `decisao:<id>`), as TOON or JSON,
/// optionally from a past `revision`.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    pub id: String,
    pub sections: Vec<String>,
    pub items: Vec<String>,
    pub revision: Option<i64>,
    pub toon: bool,
}

fn done(c: &Value, contract: &Value) -> usize {
    arr(contract, "tarefas")
        .iter()
        .filter(|t| {
            c["estado"]["tarefas"]
                .get(s(t, "id"))
                .map(|x| s(x, "status"))
                == Some("concluida")
        })
        .count()
}

fn blocking(conflicts: &[Value]) -> usize {
    conflicts.iter().filter(|x| x["bloqueia"] == true).count()
}

impl Tx {
    /// True when the Change is `verificada` but today's matrix no longer supports the verification.
    pub fn verification_outdated(&self, c: &Value) -> bool {
        s(&c["estado"], "estado") == "verificada"
            && conformance::matrix(&self.root, &c["contrato"], &c["estado"])["verificavel"] != true
    }

    /// Every Change with revision, progress, presentation and blocking conflicts; `states` filters. Ordered with the
    /// open ones first, then by update time and id.
    pub fn index(&self, states: &[String]) -> Result<Vec<Value>> {
        self.index_for(&self.all_changes()?, states)
    }

    pub(super) fn index_for(&self, all: &[Value], states: &[String]) -> Result<Vec<Value>> {
        let specs = self.read_specs()?;
        let resolutions = self.read_registry("conflitos")?;
        let mut out: Vec<(bool, String, String, Value)> = Vec::new();
        for c in all {
            let (contract, st) = (&c["contrato"], &c["estado"]);
            if !states.is_empty() && !states.iter().any(|x| x == s(st, "estado")) {
                continue;
            }
            let caps: BTreeSet<&str> = arr(contract, "deltas")
                .iter()
                .map(|d| s(d, "capacidade"))
                .collect();
            let row = json!({
                "id": contract["id"], "titulo": contract["titulo"], "objetivo": contract["objetivo"],
                "estado": st["estado"], "revisao": st["revisao"], "apresentacao": presentation_state(c),
                "fase": st.get("fase").cloned().unwrap_or(Value::Null),
                "tarefas": {"total": arr(contract, "tarefas").len(), "concluidas": done(c, contract)},
                "capacidades": caps,
                "conflitosBloqueantes": blocking(&impact::conflicts(c, all, &specs, &resolutions)),
                "atualizadoEm": st.get("atualizadoEm").cloned().unwrap_or(Value::Null),
                "importada": model::truthy(st.get("importada")),
                "verificacaoDesatualizada": self.verification_outdated(c),
            });
            out.push((
                FINAL.contains(&s(st, "estado")),
                s(st, "atualizadoEm").to_string(),
                s(contract, "id").to_string(),
                row,
            ));
        }
        out.sort_by(|a, b| (a.0, &a.1, &a.2).cmp(&(b.0, &b.1, &b.2)));
        Ok(out.into_iter().map(|x| x.3).collect())
    }

    fn item(&self, c: &Value, specs: &model::Specs, reference: &str) -> Result<Value> {
        let (contract, st) = (&c["contrato"], &c["estado"]);
        let (kind, id) = reference.split_once(':').unwrap_or((reference, ""));
        let found = match kind {
            "delta" => arr(contract, "deltas")
                .iter()
                .find(|d| s(d, "id") == id)
                .cloned(),
            "tarefa" => arr(contract, "tarefas")
                .iter()
                .find(|t| s(t, "id") == id)
                .map(|t| {
                    let mut t = t.clone();
                    t["execucao"] = st["tarefas"].get(id).cloned().unwrap_or(Value::Null);
                    t
                }),
            "decisao" => arr(contract, "decisoes")
                .iter()
                .find(|d| s(d, "id") == id)
                .cloned(),
            "cenario" => model::applicable_scenarios(contract)
                .into_iter()
                .find(|x| s(x, "ref") == id)
                .map(|x| x["cenario"].clone()),
            "requisito" if id.contains('#') => {
                let (cap, rid) = id.split_once('#').unwrap_or_default();
                let deltas: Vec<Value> = arr(contract, "deltas")
                    .iter()
                    .filter(|d| s(d, "capacidade") == cap && s(d, "requisito") == rid)
                    .cloned()
                    .collect();
                (!deltas.is_empty()).then(|| {
                    json!({"vigente": model::requirement_of(specs.get(cap), rid).cloned(), "deltas": deltas})
                })
            }
            _ => None,
        };
        found.ok_or_else(|| {
            err(
                "ITEM_INEXISTENTE",
                format!("item not found in the current revision: {reference}"),
                "itens",
                "Use delta:<id>, requisito:<cap>#<req>, cenario:<cap>#<req>#<scn>, tarefa:<id> or decisao:<id>",
            )
        })
    }

    /// One Change read whole (compact), by `sections`, by `items` or as TOON. `past` is the contract of the asked
    /// revision when it is not the current one (read from the history by the caller).
    pub fn read(&self, opts: &ReadOptions, past: Option<Value>) -> Result<Value> {
        let cid = opts.id.as_str();
        let mut c = self.read_change(cid)?;
        let specs = self.effective_specs(&c["contrato"])?;
        let current = c["estado"]["revisao"].as_i64().unwrap_or(0);
        if let Some(contract) = past
            && opts.revision.is_some_and(|r| r != current)
        {
            c["contrato"] = contract;
        }
        let (st, contract) = (&c["estado"], &c["contrato"]);
        let read = opts.revision.filter(|r| *r != 0).unwrap_or(current);
        let mut head = json!({
            "id": cid, "titulo": contract["titulo"], "estado": st["estado"], "revisao": read, "revisaoAtual": current,
            "apresentacao": presentation_state(&c),
        });
        if model::truthy(st.get("fase")) {
            head["fase"] = st["fase"].clone();
        }
        if read == current {
            if self.verification_outdated(&c) {
                head["verificacaoDesatualizada"] = true.into();
            }
            head["hash"] = st["hash"].clone();
            head["canvasHash"] = c["manifesto"]
                .get("canvas")
                .and_then(|x| x.get("conteudo"))
                .cloned()
                .unwrap_or(Value::Null);
        }
        let attach = |mut head: Value, data: Value, as_toon: bool| -> Result<Value> {
            if as_toon {
                head["toon"] = toon::encode(&data)?.into();
            } else if let (Some(h), Some(d)) = (head.as_object_mut(), data.as_object()) {
                h.extend(d.clone());
            }
            Ok(head)
        };
        if !opts.items.is_empty() {
            let mut data = serde_json::Map::new();
            for r in &opts.items {
                data.insert(r.clone(), self.item(&c, &specs, r)?);
            }
            return if opts.toon {
                attach(head, Value::Object(data), true)
            } else {
                head["itens"] = Value::Object(data);
                Ok(head)
            };
        }
        let progress: serde_json::Map<String, Value> = arr(contract, "tarefas")
            .iter()
            .map(|t| {
                let mut o = serde_json::Map::new();
                if let Some(x) = st["tarefas"].get(s(t, "id")).and_then(Value::as_object) {
                    for k in [
                        "status",
                        "nivel",
                        "justificativa",
                        "origemNivel",
                        "nota",
                        "resumo",
                    ] {
                        if let Some(v) = x.get(k) {
                            o.insert(k.into(), v.clone());
                        }
                    }
                }
                (s(t, "id").to_string(), Value::Object(o))
            })
            .collect();
        if !opts.sections.is_empty() {
            let unknown: Vec<&str> = opts
                .sections
                .iter()
                .filter(|x| !SECTIONS.contains(&x.as_str()))
                .map(String::as_str)
                .collect();
            if !unknown.is_empty() {
                return Err(err(
                    "SECAO_INEXISTENTE",
                    format!("unknown section: {}", unknown.join(", ")),
                    "secao",
                    &format!("Sections: {}", SECTIONS.join(", ")),
                ));
            }
            let mut data = serde_json::Map::new();
            for sec in &opts.sections {
                let v = match sec.as_str() {
                    "estado" => st["estado"].clone(),
                    "progresso" => Value::Object(progress.clone()),
                    "aprovacao" | "verificacao" | "consolidacao" => {
                        st.get(sec).cloned().unwrap_or(Value::Null)
                    }
                    "evidencias" | "historico" => st.get(sec).cloned().unwrap_or(json!([])),
                    other => contract.get(other).cloned().unwrap_or(Value::Null),
                };
                data.insert(sec.clone(), v);
            }
            return attach(head, Value::Object(data), opts.toon);
        }
        if opts.toon {
            head["toon"] = model::serialize_contract(contract)?.into();
            return Ok(head);
        }
        head["contrato"] = contract.clone();
        head["progresso"] = Value::Object(progress);
        for k in ["aprovacao", "verificacao", "consolidacao"] {
            head[k] = st.get(k).cloned().unwrap_or(Value::Null);
        }
        Ok(head)
    }

    /// Everything a Change page shows, with the contract and canvas of the same revision. `past` is
    /// `(contract, canvas)` of the asked revision when it is not the current one.
    pub fn view(
        &self,
        cid: &str,
        revision: Option<i64>,
        past: Option<(Value, Value)>,
    ) -> Result<Value> {
        let c = self.read_change(cid)?;
        let current = c["estado"]["revisao"].as_i64().unwrap_or(0);
        let read = revision.filter(|r| *r > 0).unwrap_or(current);
        let mut warning: Option<String> = None;
        let mut situation = presentation_state(&c).to_string();
        let hist = if read != current {
            let (contract, canvas) = past.ok_or_else(|| {
                err(
                    "REVISAO_INEXISTENTE",
                    format!("revision {read} of {cid} does not exist"),
                    "revisao",
                    "",
                )
            })?;
            let entry = arr(&c["manifesto"], "revisoes")
                .iter()
                .find(|r| r["revisao"].as_i64() == Some(read))
                .ok_or_else(|| {
                    err(
                        "REVISAO_INEXISTENTE",
                        format!("revision {read} of {cid} is not in the manifest"),
                        "revisao",
                        "",
                    )
                })?;
            let mut st = c["estado"].clone();
            st["revisao"] = read.into();
            st["hash"] = entry["hash"].clone();
            situation = if canvas.is_null() {
                "ausente"
            } else {
                "historica"
            }
            .into();
            warning = Some(format!(
                "Revisão {read} (histórica). A atual é a {current}; progresso e aprovação mostrados são os de hoje."
            ));
            json!({"contrato": contract, "canvas": canvas, "estado": st, "manifesto": c["manifesto"]})
        } else {
            if situation == "desatualizada" {
                warning = Some(format!(
                    "O canvas publicado cita a revisão {}: está desatualizado e bloqueia a aprovação. Abaixo, a visão da revisão atual gerada na hora.",
                    c["canvas"]["mudanca"]["revisao"]
                ));
            }
            c.clone()
        };
        let hash = s(&hist["estado"], "hash").to_string();
        let (specs, _, conf, matrix) = self.reports(&hist, true)?;
        let imp = Some(self.presentation_impact(&hist, &specs, None)?);
        let conflicts = conf.clone().unwrap_or_default();
        let verifiable = matrix.as_ref().is_none_or(|m| m["verificavel"] == true);
        let ctx = presentation::Context {
            contract: &hist["contrato"],
            state: &hist["estado"],
            revision: read,
            hash: &hash,
            specs: &specs,
            nodes: &self.nodes,
            impact: imp,
            conflicts: conf,
            conformance: matrix,
        };
        let doc = match hist.get("canvas").filter(|d| !d.is_null()) {
            Some(d) if presentation::situation(Some(d), read, &hash) == "atual" => d.clone(),
            _ => {
                warning = warning.or(Some(
                    "Sem canvas publicado para esta revisão: visão gerada na hora (não vale para aprovação)."
                        .into(),
                ));
                presentation::generate(&hist["contrato"], read, &hash, &self.nodes, None)
            }
        };
        let mut resolved = presentation::resolve(&doc, &ctx);
        resolved["id"] = cid.into();
        resolved["revisao"] = read.into();
        let (st, contract) = (&c["estado"], &hist["contrato"]);
        let history: Vec<Value> = {
            let h = arr(st, "historico");
            h[h.len().saturating_sub(50)..].to_vec()
        };
        Ok(json!({
            "id": cid, "titulo": contract["titulo"], "objetivo": contract["objetivo"], "escopo": contract["escopo"],
            "estado": st["estado"], "revisao": read, "revisaoAtual": current,
            "revisoes": c["manifesto"]["revisoes"], "apresentacao": situation, "aviso": warning, "canvas": resolved,
            "tarefas": {"total": arr(contract, "tarefas").len(), "concluidas": done(&c, contract)},
            "aprovacao": st.get("aprovacao").cloned().unwrap_or(Value::Null),
            "verificacao": st.get("verificacao").cloned().unwrap_or(Value::Null),
            "verificacaoDesatualizada": s(st, "estado") == "verificada" && !verifiable,
            "bloqueios": blocking(&conflicts),
            "historico": history,
        }))
    }

    /// Current capabilities with purpose and requirements, and who holds the authority over the specs.
    pub fn spec_index(&self) -> Result<Value> {
        let specs = self.read_specs()?;
        let authority = self.read_registry("autoridade")?;
        let who = if model::truthy(authority.get("ativo")) {
            "kg"
        } else if !specs.is_empty() {
            "em-transicao"
        } else {
            "nenhuma"
        };
        let list: Vec<Value> = specs
            .iter()
            .map(|(cap, sp)| {
                json!({
                    "capacidade": cap, "revisao": sp["revisao"], "proposito": sp.get("proposito").cloned().unwrap_or(json!("")),
                    "requisitos": arr(sp, "requisitos").iter()
                        .map(|r| json!({"id": r["id"], "nome": r["nome"], "revisao": r["revisao"]})).collect::<Vec<_>>(),
                    "removidos": arr(sp, "removidos").len(),
                })
            })
            .collect();
        Ok(json!({"autoridade": who, "specs": list}))
    }

    /// A capability spec, or one of its requirements with traceability and history; `as_toon` adds the TOON text
    /// instead of the structure.
    pub fn spec_view(&self, cap: &str, requirement: Option<&str>, as_toon: bool) -> Result<Value> {
        model::check_capability(&Value::from(cap), "capacidade")?;
        let Some(spec) = self.read_spec(cap)? else {
            return Err(err(
                "SPEC_INEXISTENTE",
                format!("there is no current spec for {cap}"),
                "capacidade",
                "List them with kg_spec_list",
            ));
        };
        let Some(rid) = requirement.filter(|r| !r.is_empty()) else {
            return Ok(if as_toon {
                json!({"capacidade": cap, "revisao": spec["revisao"], "toon": toon::encode(&spec)?})
            } else {
                spec
            });
        };
        let Some(r) = model::requirement_of(Some(&spec), rid) else {
            let ids: Vec<&str> = arr(&spec, "requisitos")
                .iter()
                .take(20)
                .map(|x| s(x, "id"))
                .collect();
            return Err(err(
                "REQUISITO_INEXISTENTE",
                format!("unknown requirement: {cap}#{rid}"),
                "requisito",
                &format!("Requirements: {}", ids.join(", ")),
            ));
        };
        let trace = self.read_registry("rastreabilidade")?;
        let history: Vec<Value> = arr(&spec, "historico")
            .iter()
            .filter_map(|h| {
                let ops: Vec<Value> = arr(h, "operacoes")
                    .iter()
                    .filter(|o| s(o, "requisito") == rid)
                    .cloned()
                    .collect();
                (!ops.is_empty()).then(|| {
                    let mut h = h.clone();
                    h["operacoes"] = ops.into();
                    h
                })
            })
            .collect();
        let mut data = r.clone();
        data["capacidade"] = cap.into();
        data["rastreio"] = trace
            .get(model::requirement_ref(cap, rid))
            .cloned()
            .unwrap_or(Value::Null);
        data["historico"] = history.into();
        Ok(if as_toon {
            json!({"capacidade": cap, "toon": toon::encode(&data)?})
        } else {
            data
        })
    }

    /// Requirements in force that cite the node (for `kg_show`); empty when the project has no specs.
    pub fn specs_of_node(&self, node: &str) -> Result<Vec<Value>> {
        Ok(self
            .read_specs()?
            .iter()
            .flat_map(|(cap, sp)| {
                arr(sp, "requisitos")
                    .iter()
                    .filter(|r| {
                        strs(r, "nos").iter().any(|n| {
                            n == node || self.id_map.get(n).is_some_and(|new| new == node)
                        })
                    })
                    .map(|r| json!({"requisito": model::requirement_ref(cap, s(r, "id")), "nome": r["nome"], "revisao": r["revisao"]}))
                    .collect::<Vec<_>>()
            })
            .collect())
    }

    /// Drift of the current specs with the report instant. With `record`, keeps the report in
    /// `normativo/drift.json` (the specs never change).
    pub fn drift_report(&mut self, record: bool) -> Result<Value> {
        let mut report = self.drift()?;
        report["em"] = self.now.clone().into();
        if record {
            let mut stored = report.clone();
            stored["por"] = self.by.clone().into();
            stored["sessao"] = self.session.clone().into();
            self.write_registry("drift", &stored);
            report["registrado"] = true.into();
        }
        Ok(report)
    }
}

impl Kg {
    /// `/changes/indice.json`: the Changes of the project (`states` filters).
    pub async fn changes_index(&self, project: &str, states: &[String]) -> Result<Vec<Value>> {
        self.changes_read(project, |tx| tx.index(states)).await
    }

    /// `kg_change_get`: one Change by sections, items, revision or as TOON.
    pub async fn change_read(&self, project: &str, opts: &ReadOptions) -> Result<Value> {
        let past = match opts.revision {
            Some(r) => {
                let cur = self
                    .changes_read(project, |tx| tx.read_change(&opts.id))
                    .await?;
                if cur["estado"]["revisao"].as_i64() == Some(r) {
                    None
                } else {
                    Some(self.change_revision(project, &opts.id, r).await?["contrato"].clone())
                }
            }
            None => None,
        };
        self.changes_read(project, |tx| tx.read(opts, past.clone()))
            .await
    }

    /// `/changes/<id>.json?revisao=`: the page of a Change (contract, resolved canvas, progress, history).
    pub async fn change_view(
        &self,
        project: &str,
        cid: &str,
        revision: Option<i64>,
    ) -> Result<Value> {
        let past = match revision.filter(|r| *r > 0) {
            Some(r) => {
                let cur = self.changes_read(project, |tx| tx.read_change(cid)).await?;
                if cur["estado"]["revisao"].as_i64() == Some(r) {
                    None
                } else {
                    let p = self.change_revision(project, cid, r).await?;
                    Some((p["contrato"].clone(), p["canvas"].clone()))
                }
            }
            None => None,
        };
        self.changes_read(project, |tx| tx.view(cid, revision, past.clone()))
            .await
    }

    /// `/changes/<id>/diff.json?de=&para=`: semantic differences between two revisions (default previous → current).
    pub async fn change_diff_view(
        &self,
        project: &str,
        cid: &str,
        from: Option<i64>,
        to: Option<i64>,
    ) -> Result<Value> {
        let d = self.change_diff(project, cid, from, to).await?;
        Ok(json!({"id": cid, "de": d["from"], "para": d["to"], "mudancas": d["diff"]}))
    }

    /// `/specs/indice.json`.
    pub async fn spec_index(&self, project: &str) -> Result<Value> {
        self.changes_read(project, |tx| tx.spec_index()).await
    }

    /// `/specs/<capability>.json` and `kg_spec_get`.
    pub async fn spec_view(
        &self,
        project: &str,
        cap: &str,
        requirement: Option<&str>,
        as_toon: bool,
    ) -> Result<Value> {
        self.changes_read(project, |tx| tx.spec_view(cap, requirement, as_toon))
            .await
    }

    /// `kg_drift`: divergences of the specs; with `record`, keeps the report (one Change transaction).
    pub async fn drift_report(
        &self,
        project: &str,
        meta: &WriteMeta,
        record: bool,
    ) -> Result<Value> {
        if record {
            self.changes_write(project, meta, false, |tx| tx.drift_report(true))
                .await
        } else {
            self.changes_read(project, |tx| {
                let mut r = tx.drift()?;
                r["em"] = tx.now.clone().into();
                Ok(r)
            })
            .await
        }
    }
}
