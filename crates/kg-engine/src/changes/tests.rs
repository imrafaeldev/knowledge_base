//! Specs and Changes end to end through the engine (port of `tests/test_kg_normas.py`, `test_kg_impacto.py`).
//!
//! The Python tests that interrupt the file transaction (`TransacaoTest`) have no counterpart: a Change write here is
//! one store transaction, so there is no half-applied state to recover. The CLI flow is covered by the CLI crate.

use std::fs;
use std::sync::Arc;

use kg_core::ops::{NewEdge, NewNode};
use kg_core::sources::parse_short;
use kg_core::{KgError, norms::model};
use serde_json::{Value, json};

use super::*;

mod concurrency;
mod conformance_and_drift;
mod differential;
mod impact_and_conflicts;
mod lifecycle;
mod reads;

pub const CAP: &str = "saque/limite";
pub const FONTE: &str = "codigo:enginex-wallet:internal/withdraw/service.go:4-8";
pub const CODIGO: &str = "enginex-projects/enginex-wallet/internal/withdraw/service.go";
pub const SERVICE: &str = "service:enginex-wallet";
pub const RULE: &str = "business-rule:saque-exige-kyc-aprovado";
pub const REF: &str = "saque/limite#limite-diario#acima-do-limite";
const GO: &str = "package withdraw\n\n// Saque só é permitido com KYC aprovado.\nfunc (s *Service) Validar(u User) error {\n\tif u.KYC != Aprovado {\n\t\treturn ErrKYCPendente\n\t}\n\treturn nil\n}\n";

pub fn class() -> Value {
    json!({"criterios": {"risco": 1, "alcance": 0}, "justificativa": "localized and testable change"})
}

pub fn scenario(id: &str, name: &str) -> Value {
    json!({"id": id, "nome": name, "passos": ["WHEN o saque passa do limite diário", "THEN o saque é recusado"]})
}

pub fn content(text: &str, scenarios: Option<Vec<Value>>) -> Value {
    json!({"enunciado": text, "cenarios": scenarios.unwrap_or_else(|| vec![scenario("acima-do-limite", "Acima do limite")])})
}

pub const DAILY: &str = "O sistema DEVE recusar saques acima do limite diário.";

pub fn contract(id: &str) -> Value {
    json!({"id": id, "titulo": "Limite de saque", "objetivo": "Recusar saques acima do limite diário.",
        "escopo": ["serviço de saque"], "naoObjetivos": ["limite mensal"], "design": "Validar antes do débito.",
        "decisoes": [{"id": "dec1", "titulo": "Validar no serviço", "texto": "A regra fica no domínio."}],
        "deltas": [{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "limite-diario", "nome": "Limite diário",
                    "conteudo": content(DAILY, None)}],
        "tarefas": [{"id": "1.1", "titulo": "Validar o limite no serviço", "escopo": ["enginex-projects/enginex-wallet/internal"]}]})
}

pub fn base() -> Value {
    contract("limite-saque")
}

pub fn modify(text: &str) -> Value {
    json!({"id": "d1", "capacidade": CAP, "operacao": "modificar", "requisito": "limite-diario", "conteudo": content(text, None)})
}

pub fn modify_default() -> Value {
    modify("O sistema DEVE recusar e registrar o saque.")
}

pub fn with(mut c: Value, k: &str, v: Value) -> Value {
    c[k] = v;
    c
}

pub fn code(e: &KgError) -> &str {
    &e.code
}

pub fn meta(by: &str) -> WriteMeta {
    WriteMeta {
        by: Some(by.into()),
        session: Some("s-teste".into()),
        ..Default::default()
    }
}

/// A project with a workspace (a wallet source file) and the graph nodes the contracts cite.
pub struct W {
    pub kg: Arc<Kg>,
    pub dir: tempfile::TempDir,
    pub url: String,
}

impl W {
    pub async fn new() -> W {
        let dir = tempfile::tempdir().unwrap();
        let code = dir.path().join(CODIGO);
        fs::create_dir_all(code.parent().unwrap()).unwrap();
        fs::write(&code, GO).unwrap();
        fs::write(
            dir.path().join("enginex-projects/enginex-wallet/CLAUDE.md"),
            "# Wallet\n\nLedger financeiro da plataforma.\n",
        )
        .unwrap();
        let url = format!("sqlite:{}", dir.path().join("kg.db").display());
        let store = kg_store::open(&url, Default::default()).await.unwrap();
        let kg = Arc::new(Kg::new(store));
        kg.create_project("demo", Some(dir.path().to_str().unwrap()), None)
            .await
            .unwrap();
        let w = W { kg, dir, url };
        w.node(SERVICE, "service", "enginex-wallet").await;
        w.node(RULE, "business-rule", "saque-exige-kyc-aprovado")
            .await;
        w
    }

    /// Another engine over the same database (a second agent).
    pub async fn second(&self) -> Arc<Kg> {
        Arc::new(Kg::new(
            kg_store::open(&self.url, Default::default()).await.unwrap(),
        ))
    }

    pub async fn node(&self, id: &str, kind: &str, title: &str) {
        self.kg
            .add_node(
                "demo",
                NewNode {
                    id: Some(id.into()),
                    kind: kind.into(),
                    title: title.into(),
                    summary: format!("{id} do cenário de impacto."),
                    sources: vec![parse_short("codigo:enginex-wallet:CLAUDE.md").unwrap()],
                    no_domain: true,
                    ..Default::default()
                },
                &meta("teste"),
            )
            .await
            .unwrap();
    }

    pub async fn link(&self, from: &str, kind: &str, to: &str) {
        self.kg
            .link(
                "demo",
                NewEdge {
                    from: from.into(),
                    kind: kind.into(),
                    to: to.into(),
                    description: format!("{from} {kind} {to}"),
                    proximity: None,
                    sources: vec![],
                    note: None,
                },
                &meta("teste"),
            )
            .await
            .unwrap();
    }

    fn input(c: &Value, classes: Option<Value>) -> ChangeInput {
        let classes = classes.unwrap_or_else(|| {
            Value::Object(
                c["tarefas"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|t| (t["id"].as_str().unwrap().to_string(), class()))
                    .collect(),
            )
        });
        ChangeInput {
            contract: c.clone(),
            classifications: classes,
            ..Default::default()
        }
    }

    pub async fn create(&self, c: Value) -> Result<Value> {
        self.create_with(c, None).await
    }

    pub async fn create_with(&self, c: Value, classes: Option<Value>) -> Result<Value> {
        let i = Self::input(&c, classes);
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| tx.create(&i, false))
            .await
    }

    pub async fn revise(&self, cid: &str, c: Value, revision: i64) -> Result<Value> {
        let i = Self::input(&c, None);
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.revise(cid, &i, Some(revision))
            })
            .await
    }

    pub async fn change(&self, cid: &str) -> Value {
        self.kg
            .changes_read("demo", |tx| tx.read_change(cid))
            .await
            .unwrap()
    }

    pub async fn state(&self, cid: &str) -> Value {
        self.change(cid).await["estado"].clone()
    }

    pub async fn revision(&self, cid: &str) -> i64 {
        self.state(cid).await["revisao"].as_i64().unwrap()
    }

    pub async fn spec(&self) -> Value {
        self.kg
            .changes_read("demo", |tx| tx.read_spec(CAP))
            .await
            .unwrap()
            .unwrap()
    }

    pub async fn has_spec(&self) -> bool {
        self.kg
            .changes_read("demo", |tx| tx.read_spec(CAP))
            .await
            .unwrap()
            .is_some()
    }

    pub async fn propose(&self, cid: &str, rev: i64) -> Result<Value> {
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.propose(cid, Some(rev))
            })
            .await
    }

    pub async fn approve_by(
        &self,
        cid: &str,
        rev: i64,
        by: &str,
        conf: &str,
        actor: &str,
    ) -> Result<Value> {
        self.kg
            .changes_write("demo", &meta(actor), false, |tx| {
                tx.approve(cid, Some(rev), Some(by), Some(conf))
            })
            .await
    }

    pub async fn approve(&self, cid: &str) {
        let rev = self.revision(cid).await;
        self.propose(cid, rev).await.unwrap();
        self.approve_by(cid, rev, "Rafael", "sim, aprovo a revisão", "teste")
            .await
            .unwrap();
    }

    pub async fn start(&self, cid: &str) {
        self.approve(cid).await;
        let rev = self.revision(cid).await;
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| tx.start(cid, Some(rev)))
            .await
            .unwrap();
    }

    pub async fn task(&self, cid: &str, tid: &str, status: &str, rev: i64) -> Result<Value> {
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.update_task(cid, tid, status, Some(rev), None)
            })
            .await
    }

    pub async fn evidence_data(&self, cid: &str, data: Value) -> Result<Value> {
        let rev = self.revision(cid).await;
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.record_evidence(cid, Some(rev), &data, None)
            })
            .await
    }

    pub async fn evidence(
        &self,
        cid: &str,
        reference: &str,
        result: &str,
        env: &str,
    ) -> Result<Value> {
        self.evidence_data(
            cid,
            json!({"cenario": reference, "tipo": "teste", "resultado": result, "ambiente": env,
                "comando": "go test ./...", "fontes": [FONTE]}),
        )
        .await
    }

    pub async fn verify(&self, cid: &str, rev: i64) -> Result<Value> {
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.verify(cid, Some(rev))
            })
            .await?
    }

    pub async fn archive_at(&self, cid: &str, rev: i64) -> Result<Value> {
        self.kg
            .changes_write("demo", &meta("teste"), false, |tx| {
                tx.archive(cid, Some(rev))
            })
            .await?
    }

    /// Completes every task (in dependency order) and proves every scenario.
    pub async fn finish(&self, cid: &str) {
        let c = self.change(cid).await;
        let tasks = c["contrato"]["tarefas"].as_array().unwrap().clone();
        let mut done: Vec<String> = Vec::new();
        while done.len() < tasks.len() {
            for t in &tasks {
                let id = t["id"].as_str().unwrap();
                let deps: Vec<&str> = t["depende"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d.as_str().unwrap())
                    .collect();
                if !done.iter().any(|d| d == id) && deps.iter().all(|d| done.iter().any(|x| x == d))
                {
                    let rev = self.revision(cid).await;
                    self.task(cid, id, "concluida", rev).await.unwrap();
                    done.push(id.into());
                }
            }
        }
        for d in c["contrato"]["deltas"].as_array().unwrap() {
            for s in d["conteudo"]["cenarios"].as_array().into_iter().flatten() {
                let r = format!(
                    "{}#{}#{}",
                    d["capacidade"].as_str().unwrap(),
                    d["requisito"].as_str().unwrap(),
                    s["id"].as_str().unwrap()
                );
                self.evidence(cid, &r, "aprovado", "local").await.unwrap();
            }
        }
    }

    pub async fn archive(&self, cid: &str) -> Value {
        let rev = self.revision(cid).await;
        self.verify(cid, rev).await.unwrap();
        self.archive_at(cid, rev).await.unwrap()
    }

    /// Creates, approves, implements and archives a Change.
    pub async fn complete(&self, c: Value) {
        let cid = c["id"].as_str().unwrap().to_string();
        self.create(c).await.unwrap();
        self.start(&cid).await;
        self.finish(&cid).await;
        self.archive(&cid).await;
    }

    pub async fn expect_err<T: std::fmt::Debug>(&self, r: Result<T>, want: &str) -> KgError {
        let e = r.expect_err(&format!("expected {want}"));
        assert_eq!(code(&e), want, "{e:?}");
        e
    }

    pub fn workspace_file(&self, rel: &str) -> std::path::PathBuf {
        self.dir.path().join(rel)
    }
}

#[allow(dead_code)]
fn _uses(_: &dyn Fn(&Value) -> Value) {
    let _ = model::SCHEMA;
}
