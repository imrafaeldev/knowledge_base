//! Optional GLM (implements) → Muse (audits) cycle for visual UI tasks (port of the legacy `ui_ciclo.py`).
//!
//! It never conditions the completion of ordinary tasks. For whoever asks for the audit:
//!
//! - [`is_visual`] detects visual tasks (text and/or touched files);
//! - [`UiCycles::open`] registers the cycle and [`UiCycles::record_audit`] validates the Muse report;
//! - [`UiCycles::record_tests`] marks the technical tests and [`UiCycles::can_close`] is the gate: only an approved
//!   audit AND passing tests open it.
//!
//! Hardened rules: the Muse never approves without screenshots of a rendered implementation; a `bloqueado` audit
//! never counts as approval; each correction demands a new audit (a new `ciclo`); the correction limit (default 3)
//! turns the state into `pendente` and closing stays refused; backend-only tasks are exempt.
//!
//! The state is one JSON file per task under `$KG_UI_DIR` (else the runtime dir, else the temp dir), shared by the
//! GLM and Muse sessions, in the legacy layout and key names. Writes are atomic (temporary file + rename) and
//! serialized by a lock, so two sessions cannot lose each other's audit.

use std::fs;
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use kg_core::KgError;
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::Result;

pub const DEFAULT_MAX_CYCLES: i64 = 3;
pub const VERDICTS: [&str; 3] = ["aprovado", "reprovado", "bloqueado"];
pub const SEVERITIES: [&str; 5] = ["bloqueante", "alta", "media", "baixa", "sugestao"];
const BLOCKING_SEVERITIES: [&str; 3] = ["bloqueante", "alta", "media"];

/// Paths that almost always change presentation when touched.
const FILE_PATTERNS: &[&str] = &[
    r"\.css$",
    r"\.scss$",
    r"\.less$",
    r"viewer/",
    r"visualizador",
    r"canvas\.html$",
    r"leitor/",
    r"\.tsx$",
    r"\.jsx$",
    r"\.vue$",
    r"\.svelte$",
    r"templates?/",
    r"static/css",
    r"assets/css",
    r"styles?/",
    r"tema\.js$",
    r"temas\.css$",
    r"app\.css$",
    r"canvas\.css$",
];

/// Signals of visual presentation in the task text (pt-BR and EN).
const TEXT_PATTERNS: &[&str] = &[
    r"layout",
    r"css",
    r"interface",
    r"\bui\b",
    r"usuário",
    r"usuario",
    r"visual",
    r"tela\b",
    r"página",
    r"pagina",
    r"responsiv",
    r"tipografia",
    r"fonte\b",
    r"espaçamento",
    r"espacamento",
    r"alinhamento",
    r"alinhar",
    r"\bcor\b",
    r"cores",
    r"overflow",
    r"quebra de linha",
    r"mobile",
    r"m[oó]vel",
    r"desktop",
    r"viewport",
    r"componente",
    r"botão",
    r"botao",
    r"menu\b",
    r"cabeçalho",
    r"rodapé",
    r"rodape",
    r" vacc? ",
    r"screenshot",
    r"pixel",
    r"tema\b",
    r"temas",
    r"contraste",
    r"acessibilidade visual",
    r"front-?end",
    r"estilo\b",
    r"estilos",
    r"design\b",
    r"rolagem",
    r"corta",
    r"cortad",
    r"affordance",
];

fn compile(patterns: &[&str]) -> Vec<Regex> {
    patterns
        .iter()
        .map(|p| Regex::new(&format!("(?i){p}")).expect("fixed pattern"))
        .collect()
}

fn file_regexes() -> &'static [Regex] {
    static R: OnceLock<Vec<Regex>> = OnceLock::new();
    R.get_or_init(|| compile(FILE_PATTERNS))
}

fn text_regexes() -> &'static [Regex] {
    static R: OnceLock<Vec<Regex>> = OnceLock::new();
    R.get_or_init(|| compile(TEXT_PATTERNS))
}

/// True when the task creates or changes visual presentation: it touches a visual file OR mentions presentation.
/// Backend-only text with no visual signal at all is exempt.
pub fn is_visual(task_text: &str, files: &[String]) -> bool {
    if files
        .iter()
        .any(|f| file_regexes().iter().any(|r| r.is_match(f)))
    {
        return true;
    }
    text_regexes().iter().any(|r| r.is_match(task_text))
}

fn fail(message: impl Into<String>) -> KgError {
    KgError::new("UI_CICLO", message)
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::Bool(true)) => true,
    }
}

/// `value or []` as a list; anything truthy that is not a list is an error with `what`.
fn list_of<'a>(v: Option<&'a Value>, what: &str) -> Result<&'a [Value]> {
    if !truthy(v) {
        return Ok(&[]);
    }
    match v {
        Some(Value::Array(a)) => Ok(a),
        _ => Err(fail(format!("{what} deve ser uma lista"))),
    }
}

/// Task slug used in the state file name.
pub fn task_slug(task: &str) -> String {
    let task = if task.is_empty() { "geral" } else { task };
    let mut out = String::new();
    let mut dash = false;
    for c in task.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    if out.is_empty() { "geral".into() } else { out }
}

/// Validated report: verdict and the lists it carries.
struct Report {
    verdict: String,
    screenshots: Vec<Value>,
    findings: Vec<Value>,
}

fn validate_report(report: &Value) -> Result<Report> {
    let Some(r) = report.as_object() else {
        return Err(fail("relatório de auditoria deve ser um objeto JSON"));
    };
    let verdict = r.get("veredito").and_then(Value::as_str).unwrap_or("");
    if !VERDICTS.contains(&verdict) {
        return Err(fail(format!(
            "veredito deve ser um de {VERDICTS:?}; veio {:?}",
            r.get("veredito").cloned().unwrap_or(Value::Null)
        )));
    }
    let screenshots = list_of(r.get("screenshots"), "screenshots")?;
    for t in screenshots {
        if !t.as_object().is_some_and(|o| truthy(o.get("arquivo"))) {
            return Err(fail("cada screenshot precisa de ao menos 'arquivo'"));
        }
    }
    let findings = list_of(r.get("achados"), "achados")?;
    for a in findings {
        let Some(o) = a.as_object() else {
            return Err(fail("cada achado deve ser um objeto"));
        };
        let severity = o.get("severidade").and_then(Value::as_str).unwrap_or("");
        if !SEVERITIES.contains(&severity) {
            return Err(fail(format!(
                "severidade deve ser uma de {SEVERITIES:?}; veio {:?}",
                o.get("severidade").cloned().unwrap_or(Value::Null)
            )));
        }
        for field in ["localizacao", "evidencia", "correcao"] {
            if !truthy(o.get(field)) {
                return Err(fail(format!("achado sem '{field}': {a}")));
            }
        }
    }
    let serious = findings.iter().any(|a| {
        a.get("severidade")
            .and_then(Value::as_str)
            .is_some_and(|s| BLOCKING_SEVERITIES.contains(&s))
    });
    if verdict == "aprovado" {
        // an approval with missing screenshots or a serious finding is an invented report
        if screenshots.is_empty() {
            return Err(fail(
                "aprovação sem screenshots: o Muse não pode aprovar sem inspecionar implementação renderizada",
            ));
        }
        if serious {
            return Err(fail(
                "aprovação com achado grave pendente: corrija antes de aprovar",
            ));
        }
    }
    if verdict == "bloqueado" && !truthy(r.get("motivo")) {
        return Err(fail(
            "auditoria bloqueada exige 'motivo' (o que falhou: captura, modelo, ambiente)",
        ));
    }
    Ok(Report {
        verdict: verdict.into(),
        screenshots: screenshots.to_vec(),
        findings: findings.to_vec(),
    })
}

/// Exclusive lock on the state directory, released when dropped.
struct DirLock(fs::File);

impl Drop for DirLock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is owned by the file, open for the whole lifetime of the lock.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// The cycles of one state directory.
#[derive(Debug, Clone)]
pub struct UiCycles {
    dir: PathBuf,
}

impl UiCycles {
    /// State under `<base>/kg-ui-ciclos`.
    pub fn new(base: &Path) -> Self {
        Self {
            dir: base.join("kg-ui-ciclos"),
        }
    }

    /// `$KG_UI_DIR`, else `$XDG_RUNTIME_DIR`, else the temporary directory (shared between sessions).
    pub fn from_env() -> Self {
        let base = std::env::var_os("KG_UI_DIR")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self::new(&base)
    }

    fn ensure_dir(&self) -> Result<()> {
        fs::create_dir_all(&self.dir)
            .map_err(|e| fail(format!("não foi possível criar {}: {e}", self.dir.display())))
    }

    pub fn path_of(&self, task: &str) -> PathBuf {
        self.dir.join(format!("{}.json", task_slug(task)))
    }

    fn lock(&self) -> Result<DirLock> {
        self.ensure_dir()?;
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(".lock"))
            .map_err(|e| fail(format!("não foi possível travar {}: {e}", self.dir.display())))?;
        // SAFETY: the descriptor is owned by `file`, which outlives the call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(fail(format!(
                "não foi possível travar {}",
                self.dir.display()
            )));
        }
        Ok(DirLock(file))
    }

    pub fn load(&self, task: &str) -> Result<Value> {
        let path = self.path_of(task);
        if !path.is_file() {
            return Err(fail(format!(
                "sem ciclo aberto para a tarefa {task:?}; rode 'kg ui abrir --tarefa {task}'"
            )));
        }
        let text =
            fs::read_to_string(&path).map_err(|e| fail(format!("{}: {e}", path.display())))?;
        serde_json::from_str(&text)
            .map_err(|e| fail(format!("estado do ciclo de {task:?} corrompido: {e}")))
    }

    fn save(&self, state: &Value) -> Result<()> {
        self.ensure_dir()?;
        let task = state["tarefa"].as_str().unwrap_or("");
        let path = self.path_of(task);
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(state).expect("the state serializes") + "\n";
        let io = |e: std::io::Error| fail(format!("{}: {e}", path.display()));
        let mut file = fs::File::create(&tmp).map_err(io)?;
        file.write_all(text.as_bytes()).map_err(io)?;
        file.sync_all().map_err(io)?;
        fs::rename(&tmp, &path).map_err(io)
    }

    /// Opens the cycle of a visual task; refused for an exempt one.
    pub fn open(
        &self,
        task: &str,
        requirements: &str,
        references: &[String],
        files: &[String],
        max_cycles: i64,
        by: Option<&str>,
    ) -> Result<Value> {
        if !is_visual(&format!("{task} {requirements}"), files) {
            return Err(fail(format!(
                "tarefa {task:?} não parece visual; auditoria de UI não exigida"
            )));
        }
        if max_cycles < 1 {
            return Err(fail("max-ciclos deve ser >= 1"));
        }
        let state = json!({
            "tarefa": task, "requisitos": requirements, "referencias": references, "max_ciclos": max_cycles,
            "ciclo": 1, "status": "em-implementacao", "auditorias": [], "testes_ok": false, "aberto_por": by,
        });
        let _lock = self.lock()?;
        self.save(&state)?;
        Ok(state)
    }

    /// Registers the Muse audit and advances the state; returns the new state.
    pub fn record_audit(&self, task: &str, report: &Value, by: Option<&str>) -> Result<Value> {
        let _lock = self.lock()?;
        let mut state = self.load(task)?;
        let status = state["status"].as_str().unwrap_or("").to_string();
        if status == "aprovado" || status == "pendente" {
            return Err(fail(format!(
                "ciclo de {task:?} já encerrado como {status}; abra nova tarefa para continuar"
            )));
        }
        let checked = validate_report(report)?;
        let mut audit = Map::new();
        audit.insert("ciclo".into(), state["ciclo"].clone());
        audit.insert("veredito".into(), checked.verdict.clone().into());
        audit.insert("screenshots".into(), checked.screenshots.into());
        audit.insert("achados".into(), checked.findings.into());
        audit.insert(
            "resumo".into(),
            report.get("resumo").cloned().unwrap_or_else(|| "".into()),
        );
        audit.insert(
            "motivo".into(),
            report.get("motivo").cloned().unwrap_or_else(|| "".into()),
        );
        audit.insert("por".into(), by.map(Value::from).unwrap_or(Value::Null));
        state["auditorias"]
            .as_array_mut()
            .ok_or_else(|| fail(format!("estado do ciclo de {task:?} corrompido")))?
            .push(Value::Object(audit));
        match checked.verdict.as_str() {
            "aprovado" => state["status"] = "aprovado".into(),
            "bloqueado" => state["status"] = "bloqueado".into(),
            _ => {
                // reprovado: a new correction demands a new audit
                if state["ciclo"].as_i64().unwrap_or(1) >= state["max_ciclos"].as_i64().unwrap_or(1)
                {
                    state["status"] = "pendente".into(); // limit spent: reports the pending items, never approves
                } else {
                    state["ciclo"] = (state["ciclo"].as_i64().unwrap_or(1) + 1).into();
                    state["status"] = "em-correcao".into();
                }
            }
        }
        self.save(&state)?;
        Ok(state)
    }

    /// Marks the technical tests result (the closing gate).
    pub fn record_tests(&self, task: &str, ok: bool) -> Result<Value> {
        let _lock = self.lock()?;
        let mut state = self.load(task)?;
        state["testes_ok"] = ok.into();
        self.save(&state)?;
        Ok(state)
    }

    /// `(ok, reason)`: the real gate. `ok` only with an approved audit AND passing tests.
    pub fn can_close(&self, task: &str) -> (bool, String) {
        let state = match self.load(task) {
            Ok(s) => s,
            Err(e) => return (false, e.message),
        };
        let status = state["status"].as_str().unwrap_or("");
        if status != "aprovado" {
            return (
                false,
                format!(
                    "ciclo de {task:?} em {status}: GLM não conclui tarefa visual sem aprovação do Muse"
                ),
            );
        }
        if state["testes_ok"] != true {
            return (false, "testes técnicos ainda não passaram".into());
        }
        (true, "auditoria aprovada e testes passaram".into())
    }

    /// Payload to persist decisions, problems and corrections in the graph (nodes + canvas).
    pub fn summary_for_graph(&self, task: &str) -> Result<Value> {
        let state = self.load(task)?;
        let (mut problems, mut corrections, mut screenshots) = (Vec::new(), Vec::new(), Vec::new());
        let text = |v: &Value, k: &str| match v.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        for a in state["auditorias"].as_array().into_iter().flatten() {
            let cycle = a["ciclo"].as_i64().unwrap_or(0);
            for f in a["achados"].as_array().into_iter().flatten() {
                problems.push(format!(
                    "[ciclo {cycle}/{}] {}: {}",
                    text(f, "severidade"),
                    text(f, "localizacao"),
                    text(f, "evidencia")
                ));
                corrections.push(format!("[ciclo {cycle}] {}", text(f, "correcao")));
            }
            for t in a["screenshots"].as_array().into_iter().flatten() {
                screenshots.push(t["arquivo"].clone());
            }
        }
        Ok(json!({
            "tarefa": task, "status": state["status"], "ciclos": state["ciclo"], "max_ciclos": state["max_ciclos"],
            "testes_ok": state["testes_ok"], "problemas": problems, "correcoes": corrections,
            "screenshots": screenshots,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(verdict: &str, shots: Vec<Value>, findings: Vec<Value>, reason: &str) -> Value {
        json!({"veredito": verdict, "screenshots": shots, "achados": findings, "resumo": "r", "motivo": reason})
    }

    fn shot(viewport: &str) -> Value {
        json!({"arquivo": format!("/tmp/{}.png", viewport.replace(' ', "-")), "viewport": viewport})
    }

    fn finding(severity: &str) -> Value {
        json!({"severidade": severity, "localizacao": "cabecalho", "evidencia": "logo desalinhada no screenshot", "correcao": "centralizar logo"})
    }

    fn cycles() -> (UiCycles, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (UiCycles::new(dir.path()), dir)
    }

    fn open(c: &UiCycles) -> Value {
        c.open(
            "arrumar-layout-menu",
            "alinhar menu no mobile",
            &[],
            &[],
            DEFAULT_MAX_CYCLES,
            None,
        )
        .unwrap()
    }

    const TASK: &str = "arrumar-layout-menu";

    #[test]
    fn visual_text() {
        assert!(is_visual("ajustar layout do cabeçalho no mobile", &[]));
        assert!(is_visual("fix CSS overflow on homepage", &[]));
        assert!(is_visual("mudar cor do botão", &[]));
    }

    #[test]
    fn visual_file() {
        assert!(is_visual(
            "atualizar app",
            &["knowledge/viewer/app.css".into()]
        ));
        assert!(is_visual("refatorar", &["viewer/Tela.tsx".into()]));
    }

    #[test]
    fn backend_is_exempt() {
        assert!(!is_visual("otimizar query de migração do ledger", &[]));
        assert!(!is_visual(
            "criar rollback da migration",
            &["db/migrate.sql".into()]
        ));
        assert!(!is_visual("", &[]));
    }

    #[test]
    fn mobile_and_clipping_signals() {
        assert!(is_visual(
            "fileira corta chips no movel sem affordance de rolagem",
            &[]
        ));
        assert!(is_visual("texto cortado no cabeçalho", &[]));
    }

    #[test]
    fn open_refuses_non_visual_task() {
        let (c, _d) = cycles();
        assert!(
            c.open(
                "otimizar-query-ledger",
                "acelerar query",
                &[],
                &[],
                3,
                None
            )
            .is_err()
        );
    }

    #[test]
    fn open_accepts_visual_file() {
        let (c, _d) = cycles();
        let s = c
            .open(
                "troca-x",
                "troca interna",
                &[],
                &["knowledge/viewer/canvas.css".into()],
                3,
                None,
            )
            .unwrap();
        assert_eq!(s["status"], "em-implementacao");
    }

    #[test]
    fn closing_is_blocked_without_audit() {
        let (c, _d) = cycles();
        open(&c);
        let (ok, reason) = c.can_close(TASK);
        assert!(!ok);
        assert!(reason.contains("Muse"));
    }

    #[test]
    fn reprove_fix_reaudit_approve() {
        let (c, _d) = cycles();
        open(&c);
        let s = c
            .record_audit(
                TASK,
                &report("reprovado", vec![shot("desktop 1440")], vec![finding("media")], ""),
                None,
            )
            .unwrap();
        assert_eq!((s["status"].as_str(), s["ciclo"].as_i64()), (Some("em-correcao"), Some(2)));
        assert!(!c.can_close(TASK).0, "fixed but not re-audited yet");
        let s = c
            .record_audit(
                TASK,
                &report("aprovado", vec![shot("desktop 1440"), shot("mobile 390")], vec![], ""),
                None,
            )
            .unwrap();
        assert_eq!(s["status"], "aprovado");
        c.record_tests(TASK, true).unwrap();
        assert!(c.can_close(TASK).0);
    }

    #[test]
    fn closing_needs_passing_tests() {
        let (c, _d) = cycles();
        open(&c);
        c.record_audit(TASK, &report("aprovado", vec![shot("desktop 1440")], vec![], ""), None)
            .unwrap();
        let (ok, reason) = c.can_close(TASK);
        assert!(!ok);
        assert!(reason.contains("testes"));
    }

    #[test]
    fn approval_without_screenshot_is_invalid() {
        let (c, _d) = cycles();
        open(&c);
        assert!(c.record_audit(TASK, &report("aprovado", vec![], vec![], ""), None).is_err());
    }

    #[test]
    fn approval_with_serious_finding_is_invalid() {
        let (c, _d) = cycles();
        open(&c);
        assert!(
            c.record_audit(
                TASK,
                &report("aprovado", vec![shot("desktop 1440")], vec![finding("alta")], ""),
                None
            )
            .is_err()
        );
    }

    #[test]
    fn blocked_never_approves_and_needs_reason() {
        let (c, _d) = cycles();
        open(&c);
        assert!(
            c.record_audit(TASK, &report("bloqueado", vec![shot("desktop 1440")], vec![], ""), None)
                .is_err()
        );
        let s = c
            .record_audit(
                TASK,
                &report("bloqueado", vec![], vec![], "chrome sem GPU no CI"),
                None,
            )
            .unwrap();
        assert_eq!(s["status"], "bloqueado");
        assert!(!c.can_close(TASK).0);
    }

    #[test]
    fn cycle_limit_becomes_pending_without_approving() {
        let (c, _d) = cycles();
        c.open(TASK, "alinhar menu no mobile", &[], &[], 2, None).unwrap();
        let bad = report("reprovado", vec![shot("desktop 1440")], vec![finding("media")], "");
        c.record_audit(TASK, &bad, None).unwrap();
        let s = c.record_audit(TASK, &bad, None).unwrap();
        assert_eq!(s["status"], "pendente");
        assert!(!c.can_close(TASK).0);
        // a closed cycle takes no more audits
        assert!(c.record_audit(TASK, &bad, None).is_err());
    }

    #[test]
    fn configurable_limit() {
        let (c, _d) = cycles();
        let s = c.open(TASK, "alinhar menu no mobile", &[], &[], 1, None).unwrap();
        assert_eq!(s["max_ciclos"], 1);
        assert!(c.open(TASK, "alinhar menu no mobile", &[], &[], 0, None).is_err());
    }

    #[test]
    fn summary_for_graph() {
        let (c, _d) = cycles();
        open(&c);
        c.record_audit(
            TASK,
            &report("reprovado", vec![shot("desktop 1440")], vec![finding("media")], ""),
            None,
        )
        .unwrap();
        let r = c.summary_for_graph(TASK).unwrap();
        assert_eq!(r["status"], "em-correcao");
        assert!(!r["problemas"].as_array().unwrap().is_empty());
        assert!(!r["correcoes"].as_array().unwrap().is_empty());
    }

    // ---- differential: the legacy module on the same inputs

    fn python(script: &str, dir: &Path) -> Value {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = std::process::Command::new("python3")
            .arg("-c")
            .arg(script)
            .env("PYTHONPATH", root.join("scripts"))
            .env("KG_UI_DIR", dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    #[test]
    fn differential_visual_detection_and_state() {
        let texts = [
            "ajustar layout do cabeçalho no mobile",
            "otimizar query de migração do ledger",
            "texto cortado no cabeçalho",
            "fix CSS overflow",
            "corrigir vacc  aqui",
            "criar endpoint json de saldo",
            "Tela de LOGIN",
            "",
        ];
        let files = ["db/migrate.sql", "app/Tela.TSX", "knowledge/viewer/x.js", "styles/a.txt"];
        let (c, d) = cycles();
        let _ = &c;
        let py = python(
            &format!(
                r#"
import json
from kglib import ui_ciclo
texts = {texts}
files = {files}
out = [[ui_ciclo.e_visual(t, []) for t in texts], [ui_ciclo.e_visual("x", [f]) for f in files],
       [ui_ciclo.slug_tarefa(t) for t in ["Arrumar Layout/Menu", "  ", "ção-a", "a--b"]]]
ui_ciclo.abrir("arrumar-layout-menu", "alinhar menu", ["r1"], [], 2, "ana")
rel = {{"veredito": "reprovado", "screenshots": [{{"arquivo": "/a.png"}}], "achados": [
    {{"severidade": "alta", "localizacao": "x", "evidencia": "y", "correcao": "z"}}], "resumo": "s"}}
ui_ciclo.registrar_auditoria("arrumar-layout-menu", rel, "muse")
out.append(ui_ciclo.resumo_para_kg("arrumar-layout-menu"))
print(json.dumps(out))
"#,
                texts = serde_json::to_string(&texts).unwrap(),
                files = serde_json::to_string(&files).unwrap()
            ),
            d.path(),
        );
        for (i, t) in texts.iter().enumerate() {
            assert_eq!(py[0][i], is_visual(t, &[]), "{t:?}");
        }
        for (i, f) in files.iter().enumerate() {
            assert_eq!(py[1][i], is_visual("x", &[f.to_string()]), "{f:?}");
        }
        for (i, t) in ["Arrumar Layout/Menu", "  ", "ção-a", "a--b"].iter().enumerate() {
            assert_eq!(py[2][i], task_slug(t), "{t:?}");
        }
        // the Python run left its state file; Rust reads it and gives the same summary
        let rust = UiCycles::new(d.path());
        assert_eq!(rust.summary_for_graph("arrumar-layout-menu").unwrap(), py[3]);
        // and Rust writes the same shape back
        let s = rust
            .record_audit(
                "arrumar-layout-menu",
                &report("reprovado", vec![shot("mobile 390")], vec![finding("baixa")], ""),
                Some("muse"),
            )
            .unwrap();
        assert_eq!(s["status"], "pendente");
        let again = python(
            r#"
import json
from kglib import ui_ciclo
print(json.dumps(ui_ciclo.carregar("arrumar-layout-menu")))
"#,
            d.path(),
        );
        assert_eq!(again, s);
    }
}
