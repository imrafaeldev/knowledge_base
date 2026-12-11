//! Native adapters: generate the five role agents and the six flow commands in each harness's own format.
//!
//! Only files carrying the `kg-gerenciado` mark are rewritten or removed; a file of the same name without it belongs
//! to somebody else and becomes a conflict. Applying writes a journal before touching any file, keeps a backup of what
//! existed and restores everything if something fails (also after the process was interrupted).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Local;
use serde::{Deserialize, Serialize};

use super::capabilities::{self, RoleEntry};
use super::config::{ConfigStore, Roles};
use super::diff;
use super::texts::{FLOWS, Texts};
use super::{
    HarnessEnv, ROLES, Result, check_harness, harness_error, json_string, resolve_path, text_hash,
    write_private,
};

pub const MARK: &str = "kg-gerenciado";

const DIFF_LIMIT: usize = 20_000;

fn flow_description(name: &str) -> &'static str {
    match name {
        "config" => "Abre o painel local de modelos e esforços por harness",
        "explore" => "Investiga e discute uma ideia sem editar código nem specs",
        "propose" => "Cria uma Change (TOON + Canvas) com tarefas classificadas",
        "apply" => "Implementa a Change aprovada delegando cada tarefa ao nível configurado",
        "verify" => "Verifica a Change por evidências, cenário a cenário",
        _ => "Consolida a Change verificada nas specs e no conhecimento",
    }
}

fn restart_notices(harness: &str) -> Vec<String> {
    let notices: &[&str] = match harness {
        "claude" => &[
            "Agentes e comandos novos valem em sessões abertas depois da aplicação: reinicie o Claude Code",
        ],
        "codex" => &[
            "Reinicie as sessões do Codex para carregar papéis e skills",
            "Hooks novos ou alterados precisam de aprovação em /hooks (uma vez)",
        ],
        _ => &["Recarregue o OpenCode ('opencode reload') ou reinicie o serviço"],
    };
    notices.iter().map(|s| s.to_string()).collect()
}

/// Where the files go: the user's configuration folder of the harness or the project's (`<dir>/.claude`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[serde(rename = "usuario")]
    User,
    #[serde(rename = "projeto")]
    Project,
}

impl Scope {
    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "usuario" => Ok(Self::User),
            "projeto" => Ok(Self::Project),
            other => Err(harness_error(
                "ESCOPO_INVALIDO",
                format!("escopo inválido: {other:?}"),
                "escopo",
                "Use usuario ou projeto",
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "usuario",
            Self::Project => "projeto",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileAction {
    #[serde(rename = "arquivo")]
    pub file: String,
    #[serde(rename = "relativo")]
    pub relative: String,
    /// `criar`, `atualizar`, `inalterado` or `conflito`.
    #[serde(rename = "acao")]
    pub action: String,
    pub diff: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub harness: String,
    #[serde(rename = "escopo")]
    pub scope: String,
    #[serde(rename = "destino")]
    pub destination: String,
    #[serde(rename = "arquivos")]
    pub files: Vec<FileAction>,
    /// Signature of what the preview showed; `apply` refuses it once files or profile changed.
    #[serde(rename = "plano")]
    pub plan: String,
    #[serde(rename = "avisos")]
    pub warnings: Vec<String>,
    #[serde(rename = "conflitos")]
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recovered {
    #[serde(rename = "restaurados")]
    pub restored: Vec<String>,
    #[serde(rename = "de")]
    pub from: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Applied {
    pub harness: String,
    #[serde(rename = "escopo")]
    pub scope: String,
    #[serde(rename = "destino")]
    pub destination: String,
    #[serde(rename = "mudou")]
    pub changed: bool,
    #[serde(rename = "alterados")]
    pub altered: Vec<String>,
    pub backups: Vec<String>,
    #[serde(rename = "recuperado")]
    pub recovered: Option<Recovered>,
    #[serde(rename = "avisos")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reverted {
    pub harness: String,
    #[serde(rename = "destino")]
    pub destination: String,
    #[serde(rename = "revertidos")]
    pub reverted: Vec<String>,
    #[serde(rename = "avisos")]
    pub warnings: Vec<String>,
}

/// The doctor of the configuration for one harness and scope.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    pub harness: String,
    #[serde(rename = "escopo")]
    pub scope: String,
    #[serde(rename = "destino")]
    pub destination: String,
    #[serde(rename = "aplicado")]
    pub applied: bool,
    #[serde(rename = "problemas")]
    pub problems: Vec<String>,
    /// `nao-aplicado`, `interrompido`, `ok` or `divergente`.
    #[serde(rename = "estado")]
    pub state: String,
    #[serde(rename = "aplicadoEm", skip_serializing_if = "Option::is_none")]
    pub applied_at: Option<String>,
    #[serde(rename = "papeis", skip_serializing_if = "Option::is_none")]
    pub roles: Option<BTreeMap<String, RoleEntry>>,
    #[serde(rename = "avisos", skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RevertItem {
    #[serde(rename = "arquivo")]
    file: String,
    #[serde(default)]
    backup: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Manifest {
    harness: String,
    #[serde(rename = "escopo")]
    scope: String,
    #[serde(rename = "destino")]
    destination: String,
    #[serde(rename = "projeto", default)]
    project: Option<String>,
    #[serde(rename = "revisaoConfig", default)]
    config_revision: i64,
    #[serde(rename = "arquivos", default)]
    files: BTreeMap<String, String>,
    #[serde(rename = "papeis", default)]
    roles: BTreeMap<String, RoleEntry>,
    #[serde(rename = "em", default)]
    at: Option<String>,
    #[serde(rename = "reversao", default)]
    revert: Option<Vec<RevertItem>>,
    #[serde(rename = "anterior", default)]
    previous: Option<Box<Manifest>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Diary {
    harness: String,
    #[serde(rename = "destino")]
    destination: String,
    #[serde(rename = "em")]
    at: String,
    #[serde(rename = "itens")]
    items: Vec<RevertItem>,
}

/// What a failure injection point does (tests only).
#[derive(Debug, Clone)]
pub enum Fault {
    /// The write fails like an I/O error: the previous state is restored.
    Fail(String),
    /// The process "dies": nothing is restored and the journal stays for the next run to recover.
    Abort,
}

pub type FaultHook = Arc<dyn Fn(&str, usize) -> Option<Fault> + Send + Sync>;

pub struct Adapters {
    env: HarnessEnv,
    config: ConfigStore,
    texts: Texts,
    fault: Option<FaultHook>,
}

fn md(frontmatter: &[(&str, String)], body: &str) -> String {
    let mut lines = vec![
        "---".to_string(),
        format!(
            "# {MARK}: gerado por 'kg config aplicar' ou 'kg instalar'; edições serão sobrescritas"
        ),
    ];
    lines.extend(frontmatter.iter().map(|(k, v)| format!("{k}: {v}")));
    format!(
        "{}\n---\n\n{}\n",
        lines.join("\n"),
        body.trim_end_matches('\n')
    )
}

pub fn agent_name(role: &str) -> String {
    format!("kg-{role}")
}

fn role_description(role: &str) -> String {
    if role == "orquestrador" {
        "Orquestrador do kg: lê o DAG da Change e delega cada tarefa pronta ao agente do nível dela"
            .into()
    } else {
        format!(
            "Executor kg de tarefas de nível {role}: implementa uma tarefa de uma Change aprovada e devolve evidências"
        )
    }
}

/// Whether the file carries the mark in its first 400 characters.
pub fn is_managed(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let head: String = text.chars().take(400).collect();
    head.contains(&format!("# {MARK}"))
}

fn read_lossy(path: &Path) -> Option<String> {
    path.is_file()
        .then(|| fs::read(path).ok())
        .flatten()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn error_from_problems(problems: &[capabilities::Problem]) -> kg_core::KgError {
    let first = &problems[0];
    harness_error(
        &first.code,
        first.message.clone(),
        &first.path,
        first.hint.as_deref().unwrap_or(""),
    )
    .with_errors(
        problems
            .iter()
            .map(|p| serde_json::to_value(p).expect("a problem serializes"))
            .collect(),
    )
}

impl Adapters {
    pub fn new(env: HarnessEnv, texts: Texts) -> Self {
        let config = ConfigStore::new(env.clone());
        Self {
            env,
            config,
            texts,
            fault: None,
        }
    }

    /// Installs a failure injection hook: called before each file write with the point name and the file index.
    pub fn with_fault_hook(mut self, hook: FaultHook) -> Self {
        self.fault = Some(hook);
        self
    }

    pub fn config(&self) -> &ConfigStore {
        &self.config
    }

    pub fn env(&self) -> &HarnessEnv {
        &self.env
    }

    /// Configuration folder of the harness in the scope.
    pub fn base(&self, harness: &str, scope: Scope, project_dir: Option<&Path>) -> Result<PathBuf> {
        check_harness(harness)?;
        if scope == Scope::Project {
            let Some(dir) = project_dir else {
                return Err(harness_error(
                    "ESCOPO_INVALIDO",
                    "o escopo 'projeto' exige o diretório do projeto",
                    "projetoDir",
                    "",
                ));
            };
            let folder = match harness {
                "claude" => ".claude",
                "codex" => ".codex",
                _ => ".opencode",
            };
            return Ok(resolve_path(dir).join(folder));
        }
        Ok(match harness {
            "claude" => self
                .env
                .claude_config_dir
                .clone()
                .unwrap_or_else(|| self.env.home.join(".claude")),
            "codex" => self.env.codex_home(),
            _ => self
                .env
                .xdg_config_home
                .clone()
                .unwrap_or_else(|| self.env.home.join(".config"))
                .join("opencode"),
        })
    }

    // ------------------------------------------------------------------ generated files

    /// `(path relative to the base, content)` of the agent of a role with the profile `entry`.
    pub fn agent(&self, harness: &str, role: &str, entry: &RoleEntry) -> (String, String) {
        let name = agent_name(role);
        let description = json_string(&role_description(role));
        let body = self.texts.role_instructions(role);
        match harness {
            "claude" => {
                let mut fields = vec![
                    ("name", name.clone()),
                    ("description", description),
                    ("model", entry.model.clone()),
                ];
                if !entry.effort.is_empty() {
                    fields.push(("effort", entry.effort.clone()));
                }
                (format!("agents/{name}.md"), md(&fields, &body))
            }
            "opencode" => {
                let model = format!(
                    "{}/{}{}",
                    entry.provider,
                    entry.model,
                    if entry.effort.is_empty() {
                        String::new()
                    } else {
                        format!("#{}", entry.effort)
                    }
                );
                let fields = [
                    ("description", description),
                    (
                        "mode",
                        if role == "orquestrador" {
                            "all"
                        } else {
                            "subagent"
                        }
                        .to_string(),
                    ),
                    ("model", json_string(&model)),
                ];
                (format!("agents/{name}.md"), md(&fields, &body))
            }
            _ => {
                let mut lines = vec![
                    format!("# {MARK}: gerado por 'kg config aplicar'; edições serão sobrescritas"),
                    format!("name = {}", json_string(&name)),
                    format!("description = {description}"),
                    format!("model = {}", json_string(&entry.model)),
                ];
                if !entry.effort.is_empty() {
                    lines.push(format!(
                        "model_reasoning_effort = {}",
                        json_string(&entry.effort)
                    ));
                }
                if !entry.provider.is_empty() && entry.provider != "openai" {
                    lines.push(format!("model_provider = {}", json_string(&entry.provider)));
                }
                lines.push(format!("developer_instructions = {}", json_string(&body)));
                (format!("agents/{name}.toml"), lines.join("\n") + "\n")
            }
        }
    }

    /// `(path relative to the base, content)` of the native command or skill `kg:<name>`.
    pub fn command(&self, harness: &str, name: &str, profile: Option<&Roles>) -> (String, String) {
        let body = self.texts.flow(name).replace("{{harness}}", harness);
        let description = flow_description(name);
        let orchestrator = profile.and_then(|p| p.get("orquestrador"));
        match harness {
            "claude" => {
                let mut fields = vec![("description", json_string(description))];
                if name == "apply"
                    && let Some(o) = orchestrator
                {
                    fields.push(("model", o.entry.model.clone()));
                    if !o.entry.effort.is_empty() {
                        fields.push(("effort", o.entry.effort.clone()));
                    }
                }
                (
                    format!("commands/kg/{name}.md"),
                    md(&fields, &format!("{body}\nPedido do usuário: $ARGUMENTS")),
                )
            }
            "opencode" => {
                let mut fields = vec![("description", json_string(description))];
                if name == "apply" && orchestrator.is_some() {
                    fields.push(("agent", agent_name("orquestrador")));
                }
                if name == "explore" {
                    fields.push(("agent", "plan".to_string()));
                }
                (
                    format!("commands/kg:{name}.md"),
                    md(&fields, &format!("{body}\nPedido do usuário: $ARGUMENTS")),
                )
            }
            _ => {
                let fields = [
                    ("name", json_string(&format!("kg:{name}"))),
                    (
                        "description",
                        json_string(&format!(
                            "{description}. Use quando o usuário pedir $kg:{name} ou /kg:{name}."
                        )),
                    ),
                ];
                (
                    format!("skills/kg-{name}/SKILL.md"),
                    md(
                        &fields,
                        &format!(
                            "{body}\nO pedido do usuário está na mensagem que invocou esta skill."
                        ),
                    ),
                )
            }
        }
    }

    pub fn command_files(
        &self,
        harness: &str,
        profile: Option<&Roles>,
    ) -> BTreeMap<String, String> {
        FLOWS
            .iter()
            .map(|n| self.command(harness, n, profile))
            .collect()
    }

    pub fn agent_files(&self, harness: &str, profile: &Roles) -> BTreeMap<String, String> {
        ROLES
            .iter()
            .filter_map(|r| profile.get(*r).map(|e| self.agent(harness, r, &e.entry)))
            .collect()
    }

    /// Everything a harness should have, the resolved profile and the capability warnings.
    fn desired(
        &self,
        harness: &str,
        project: Option<&str>,
        directory: Option<&Path>,
    ) -> Result<(BTreeMap<String, String>, Roles, Vec<String>)> {
        let profile = self.config.resolve(harness, project, None)?;
        let missing: Vec<&str> = ROLES
            .iter()
            .copied()
            .filter(|r| !profile.contains_key(*r))
            .collect();
        if !missing.is_empty() {
            return Err(harness_error(
                "PERFIL_INCOMPLETO",
                format!("{harness}: configure os papéis {}", missing.join(", ")),
                "papeis",
                "Aplicar exige os cinco agentes",
            ));
        }
        let roles: BTreeMap<String, RoleEntry> = profile
            .iter()
            .map(|(k, v)| (k.clone(), v.entry.clone()))
            .collect();
        let report = self.config.validate(harness, &roles, directory, None)?;
        if !report.valid {
            return Err(error_from_problems(&report.problems));
        }
        let mut files = self.agent_files(harness, &profile);
        files.extend(self.command_files(harness, Some(&profile)));
        Ok((files, profile, report.warnings))
    }

    /// Per-file action: create, update, unchanged or conflict (a file of somebody else with the same name).
    pub fn plan(&self, destination: &Path, desired: &BTreeMap<String, String>) -> Vec<FileAction> {
        desired
            .iter()
            .map(|(relative, text)| {
                let target = destination.join(relative);
                let current = read_lossy(&target);
                let symlink = fs::symlink_metadata(&target)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);
                let action = match &current {
                    Some(c) if c == text => "inalterado",
                    None if target.exists() || symlink => "conflito",
                    None => "criar",
                    Some(_) if is_managed(&target) && !symlink => "atualizar",
                    Some(_) => "conflito",
                };
                let text_diff = if action == "inalterado" {
                    String::new()
                } else {
                    diff::unified(
                        current.as_deref().unwrap_or(""),
                        text,
                        &format!("atual/{relative}"),
                        &format!("novo/{relative}"),
                    )
                    .chars()
                    .take(DIFF_LIMIT)
                    .collect()
                };
                FileAction {
                    file: target.display().to_string(),
                    relative: relative.clone(),
                    action: action.into(),
                    diff: text_diff,
                }
            })
            .collect()
    }

    fn signature(plan: &[FileAction], desired: &BTreeMap<String, String>) -> String {
        let body: String = plan
            .iter()
            .map(|p| {
                format!(
                    "{}|{}|{}\n",
                    p.file,
                    p.action,
                    text_hash(&desired[&p.relative])
                )
            })
            .collect();
        text_hash(&body).chars().take(23).collect()
    }

    fn trust_warnings(
        &self,
        harness: &str,
        scope: Scope,
        project_dir: Option<&Path>,
    ) -> Vec<String> {
        match project_dir {
            Some(dir)
                if harness == "codex"
                    && scope == Scope::Project
                    && !capabilities::codex_trusts(&self.env, dir) =>
            {
                vec![
                    "Este projeto não está marcado como confiável no Codex: enquanto não estiver, ele ignora os papéis em .codex/ (confie no projeto pelo Codex ou aplique no escopo do usuário)".into(),
                ]
            }
            _ => Vec::new(),
        }
    }

    /// What applying would do, with the diff of every file. Writes nothing.
    pub fn preview(
        &self,
        harness: &str,
        project: Option<&str>,
        scope: Scope,
        project_dir: Option<&Path>,
    ) -> Result<Preview> {
        let destination = self.base(harness, scope, project_dir)?;
        let (desired, _, mut warnings) = self.desired(harness, project, project_dir)?;
        let plan = self.plan(&destination, &desired);
        warnings.extend(self.trust_warnings(harness, scope, project_dir));
        warnings.extend(restart_notices(harness));
        Ok(Preview {
            harness: harness.into(),
            scope: scope.as_str().into(),
            destination: destination.display().to_string(),
            plan: Self::signature(&plan, &desired),
            conflicts: plan
                .iter()
                .filter(|p| p.action == "conflito")
                .map(|p| p.file.clone())
                .collect(),
            files: plan,
            warnings,
        })
    }

    // ------------------------------------------------------------------ journal, application, recovery, revert

    fn diary_path(&self) -> PathBuf {
        self.config.dir().join("aplicacao-pendente.json")
    }

    fn manifests_path(&self) -> PathBuf {
        self.config.dir().join("aplicacoes.json")
    }

    fn manifests(&self) -> Result<BTreeMap<String, Manifest>> {
        let path = self.manifests_path();
        if !path.is_file() {
            return Ok(BTreeMap::new());
        }
        let corrupt = |why: String| {
            harness_error(
                "CONFIG_CORROMPIDA",
                format!("{} não é JSON válido: {why}", path.display()),
                &path.display().to_string(),
                "Corrija ou remova o arquivo",
            )
        };
        let text = fs::read_to_string(&path).map_err(|e| corrupt(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| corrupt(e.to_string()))
    }

    fn write_manifests(&self, manifests: &BTreeMap<String, Manifest>) -> Result<()> {
        let text = serde_json::to_string_pretty(manifests).expect("manifests serialize") + "\n";
        write_private(&self.manifests_path(), &text)
    }

    fn point(&self, name: &str, index: usize) -> Option<Fault> {
        self.fault.as_ref().and_then(|hook| hook(name, index))
    }

    /// Puts every file back as it was (copies the backup or removes what was created); the failures, if any.
    fn restore(items: &[RevertItem]) -> Vec<String> {
        let mut failures = Vec::new();
        for item in items.iter().rev() {
            let target = PathBuf::from(&item.file);
            let outcome = (|| -> std::io::Result<()> {
                let name = target.file_name().unwrap_or_default().to_string_lossy();
                let _ = fs::remove_file(target.with_file_name(format!("{name}.tmp-kg")));
                match &item.backup {
                    Some(backup) => {
                        if let Some(parent) = target.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        fs::copy(backup, &target).map(|_| ())
                    }
                    None if target.is_file() => fs::remove_file(&target),
                    None => Ok(()),
                }
            })();
            if let Err(e) = outcome {
                failures.push(format!(
                    "{}: {e}{}",
                    target.display(),
                    item.backup
                        .as_ref()
                        .map(|b| format!(" (backup em {b})"))
                        .unwrap_or_default()
                ));
            }
        }
        failures
    }

    /// Restores an interrupted application. `None` when there was nothing pending. The caller holds the lock.
    pub fn recover(&self) -> Result<Option<Recovered>> {
        let path = self.diary_path();
        if !path.is_file() {
            return Ok(None);
        }
        let pending: Diary = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            .map_err(|why| {
                harness_error(
                    "RECUPERACAO_FALHOU",
                    format!("o diário de aplicação não pôde ser lido: {why}"),
                    &path.display().to_string(),
                    "Restaure manualmente pelos backups e remova o diário",
                )
            })?;
        let failures = Self::restore(&pending.items);
        if !failures.is_empty() {
            return Err(harness_error(
                "RECUPERACAO_FALHOU",
                format!("não foi possível restaurar: {}", failures.join("; ")),
                &path.display().to_string(),
                "Restaure manualmente pelos backups listados e remova o diário",
            ));
        }
        let _ = fs::remove_file(&path);
        Ok(Some(Recovered {
            restored: pending.items.iter().map(|i| i.file.clone()).collect(),
            from: pending.at,
        }))
    }

    /// `recover` taking the lock first (the CLI's `kg config recuperar`).
    pub fn recover_locked(&self) -> Result<Option<Recovered>> {
        let _lock = self.config.lock()?;
        self.recover()
    }

    /// Applies `{file: text | None (remove)}` with backups and a journal; any failure restores the previous state.
    fn transaction(
        &self,
        harness: &str,
        destination: &Path,
        changes: &[(PathBuf, Option<String>)],
    ) -> Result<Vec<RevertItem>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64 % 1_000_000)
            .unwrap_or(0);
        let ts = format!(
            "{}-{}-{nanos:06}",
            Local::now().format("%Y%m%d%H%M%S"),
            std::process::id()
        );
        let folder = self
            .config
            .dir()
            .join("backups")
            .join(format!("{ts}-{harness}"));
        let io = |e: std::io::Error| {
            harness_error(
                "APLICACAO_FALHOU",
                format!("falha ao preparar a aplicação: {e}"),
                "",
                "",
            )
        };
        let mut items = Vec::new();
        for (i, (target, _)) in changes.iter().enumerate() {
            let mut backup = None;
            if target.is_file() {
                fs::create_dir_all(&folder).map_err(io)?;
                let copy = folder.join(format!(
                    "{i}-{}",
                    target.file_name().unwrap_or_default().to_string_lossy()
                ));
                fs::copy(target, &copy).map_err(io)?;
                backup = Some(copy.display().to_string());
            }
            items.push(RevertItem {
                file: target.display().to_string(),
                backup,
            });
        }
        let diary = Diary {
            harness: harness.into(),
            destination: destination.display().to_string(),
            at: ts.clone(),
            items: items.clone(),
        };
        write_private(
            &self.diary_path(),
            &(serde_json::to_string(&diary).expect("the diary serializes") + "\n"),
        )?;
        let written = (|| -> std::result::Result<(), String> {
            for (i, (target, text)) in changes.iter().enumerate() {
                match self.point("antes-de-escrever", i) {
                    Some(Fault::Fail(why)) => return Err(why),
                    Some(Fault::Abort) => return Err(String::new()),
                    None => {}
                }
                match text {
                    None => match fs::remove_file(target) {
                        Ok(()) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(e.to_string()),
                    },
                    Some(text) => {
                        if let Some(parent) = target.parent() {
                            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        let name = target.file_name().unwrap_or_default().to_string_lossy();
                        let tmp = target.with_file_name(format!("{name}.tmp-kg"));
                        fs::write(&tmp, text).map_err(|e| e.to_string())?;
                        fs::rename(&tmp, target).map_err(|e| e.to_string())?;
                    }
                }
            }
            Ok(())
        })();
        if let Err(why) = written {
            if why.is_empty() {
                // simulated death of the process: the journal stays for the next run
                return Err(harness_error(
                    "PROCESSO_INTERROMPIDO",
                    "o processo foi interrompido durante a aplicação",
                    "",
                    "A próxima aplicação restaura o estado anterior",
                ));
            }
            let failures = Self::restore(&items);
            if failures.is_empty() {
                let _ = fs::remove_file(self.diary_path());
            }
            return Err(harness_error(
                "APLICACAO_FALHOU",
                format!("falha ao aplicar: {why}"),
                "",
                &if failures.is_empty() {
                    "O estado anterior foi restaurado".to_string()
                } else {
                    format!(
                        "Restauração incompleta; rode 'kg config doutor' e use os backups: {}",
                        failures.join("; ")
                    )
                },
            )
            .with("restaurado", failures.is_empty())
            .with("backups", folder.display().to_string()));
        }
        let _ = fs::remove_file(self.diary_path());
        Ok(items)
    }

    /// Validates, shows what changes and writes the agents and commands of the harness. Idempotent.
    pub fn apply(
        &self,
        harness: &str,
        project: Option<&str>,
        scope: Scope,
        project_dir: Option<&Path>,
        plan: Option<&str>,
        force: bool,
    ) -> Result<Applied> {
        let destination = self.base(harness, scope, project_dir)?;
        let _lock = self.config.lock()?;
        let recovered = self.recover()?;
        let (desired, profile, mut warnings) = self.desired(harness, project, project_dir)?;
        let actions = self.plan(&destination, &desired);
        if let Some(asked) = plan.filter(|p| !p.is_empty())
            && asked != Self::signature(&actions, &desired)
        {
            return Err(harness_error(
                "PLANO_DESATUALIZADO",
                "os arquivos ou o perfil mudaram depois do preview",
                "plano",
                "Gere o preview de novo antes de aplicar",
            ));
        }
        let conflicts: Vec<String> = actions
            .iter()
            .filter(|a| a.action == "conflito")
            .map(|a| a.file.clone())
            .collect();
        if !conflicts.is_empty() && !force {
            return Err(harness_error(
                "ARQUIVO_DE_TERCEIRO",
                format!(
                    "há arquivos de mesmo nome que o kg não gerencia: {}",
                    conflicts.join(", ")
                ),
                "arquivos",
                "Renomeie-os, ou aplique com forcar=true para substituí-los (com backup)",
            )
            .with("conflitos", conflicts));
        }
        let changes: Vec<(PathBuf, Option<String>)> = actions
            .iter()
            .filter(|a| a.action != "inalterado")
            .map(|a| (PathBuf::from(&a.file), Some(desired[&a.relative].clone())))
            .collect();
        let mut manifests = self.manifests()?;
        let key = format!("{harness}@{}", destination.display());
        let previous = manifests.get(&key).cloned();
        let items = if changes.is_empty() {
            Vec::new()
        } else {
            self.transaction(harness, &destination, &changes)?
        };
        let mut manifest = Manifest {
            harness: harness.into(),
            scope: scope.as_str().into(),
            destination: destination.display().to_string(),
            project: project.map(String::from),
            config_revision: self.config.read()?.revision,
            files: actions
                .iter()
                .map(|a| (a.file.clone(), text_hash(&desired[&a.relative])))
                .collect(),
            roles: ROLES
                .iter()
                .map(|r| (r.to_string(), profile[*r].entry.clone()))
                .collect(),
            at: None,
            revert: None,
            previous: None,
        };
        if changes.is_empty() {
            if let Some(p) = &previous {
                manifest.at = p.at.clone();
                manifest.revert = p.revert.clone();
                manifest.previous = p.previous.clone();
            }
        } else {
            manifest.at = Some(chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
            manifest.revert = Some(items.clone());
            manifest.previous = previous.map(|mut p| {
                p.previous = None;
                Box::new(p)
            });
        }
        manifests.insert(key, manifest);
        self.write_manifests(&manifests)?;
        warnings.extend(self.trust_warnings(harness, scope, project_dir));
        if !changes.is_empty() {
            warnings.extend(restart_notices(harness));
        }
        Ok(Applied {
            harness: harness.into(),
            scope: scope.as_str().into(),
            destination: destination.display().to_string(),
            changed: !changes.is_empty(),
            altered: changes
                .iter()
                .map(|(p, _)| p.display().to_string())
                .collect(),
            backups: items.iter().filter_map(|i| i.backup.clone()).collect(),
            recovered,
            warnings,
        })
    }

    /// Undoes the last application that changed files; refuses when something was edited since (unless `force`).
    pub fn revert(
        &self,
        harness: &str,
        scope: Scope,
        project_dir: Option<&Path>,
        force: bool,
    ) -> Result<Reverted> {
        let destination = self.base(harness, scope, project_dir)?;
        let _lock = self.config.lock()?;
        self.recover()?;
        let mut manifests = self.manifests()?;
        let key = format!("{harness}@{}", destination.display());
        let Some(manifest) = manifests.get(&key).cloned() else {
            return Err(nothing_to_revert(&destination));
        };
        let Some(items) = manifest.revert.clone().filter(|r| !r.is_empty()) else {
            return Err(nothing_to_revert(&destination));
        };
        let edited: Vec<&str> = items
            .iter()
            .filter(|i| {
                read_lossy(Path::new(&i.file))
                    .is_some_and(|t| Some(&text_hash(&t)) != manifest.files.get(&i.file))
            })
            .map(|i| i.file.as_str())
            .collect();
        if !edited.is_empty() && !force {
            return Err(harness_error(
                "EDITADO_DEPOIS",
                format!(
                    "arquivos editados depois da aplicação: {}",
                    edited.join(", ")
                ),
                "arquivos",
                "Reverta com forcar=true se quiser descartá-los",
            ));
        }
        let missing: Vec<&str> = items
            .iter()
            .filter_map(|i| i.backup.as_deref())
            .filter(|b| !Path::new(b).is_file())
            .collect();
        if !missing.is_empty() {
            return Err(harness_error(
                "BACKUP_AUSENTE",
                format!("backups não encontrados: {}", missing.join(", ")),
                "backups",
                "",
            ));
        }
        let changes: Vec<(PathBuf, Option<String>)> = items
            .iter()
            .map(|i| {
                let text = i
                    .backup
                    .as_ref()
                    .map(|b| fs::read(b).map(|b| String::from_utf8_lossy(&b).into_owned()))
                    .transpose();
                text.map(|t| (PathBuf::from(&i.file), t))
            })
            .collect::<std::io::Result<_>>()
            .map_err(|e| {
                harness_error(
                    "BACKUP_AUSENTE",
                    format!("backup ilegível: {e}"),
                    "backups",
                    "",
                )
            })?;
        self.transaction(harness, &destination, &changes)?;
        match manifest.previous {
            Some(previous) => {
                manifests.insert(key, *previous);
            }
            None => {
                manifests.remove(&key);
            }
        }
        self.write_manifests(&manifests)?;
        Ok(Reverted {
            harness: harness.into(),
            destination: destination.display().to_string(),
            reverted: changes
                .iter()
                .map(|(p, _)| p.display().to_string())
                .collect(),
            warnings: restart_notices(harness),
        })
    }

    /// Doctor: pending application, files edited since, profile different from the applied one.
    pub fn status(
        &self,
        harness: &str,
        scope: Scope,
        project_dir: Option<&Path>,
        project: Option<&str>,
    ) -> Result<Status> {
        let destination = self.base(harness, scope, project_dir)?;
        let manifest = self
            .manifests()?
            .remove(&format!("{harness}@{}", destination.display()));
        let mut status = Status {
            harness: harness.into(),
            scope: scope.as_str().into(),
            destination: destination.display().to_string(),
            applied: manifest.is_some(),
            problems: Vec::new(),
            state: String::new(),
            applied_at: None,
            roles: None,
            warnings: None,
        };
        if self.diary_path().is_file() {
            status.problems.push(
                "há uma aplicação interrompida: rode 'kg config aplicar' ou 'kg config recuperar'"
                    .into(),
            );
        }
        let Some(manifest) = manifest else {
            status.state = if status.problems.is_empty() {
                "nao-aplicado"
            } else {
                "interrompido"
            }
            .into();
            return Ok(status);
        };
        for (file, expected) in &manifest.files {
            match read_lossy(Path::new(file)) {
                None => status.problems.push(format!("arquivo ausente: {file}")),
                Some(t) if &text_hash(&t) != expected => status
                    .problems
                    .push(format!("arquivo alterado depois da aplicação: {file}")),
                Some(_) => {}
            }
        }
        let profile_project = match project {
            Some(p) => Some(p),
            None => manifest.project.as_deref(),
        };
        let current = self.config.resolve(harness, profile_project, None)?;
        let changed: Vec<&str> = ROLES
            .iter()
            .copied()
            .filter(|r| {
                let now = current.get(*r).map(|c| c.entry.clone()).unwrap_or_default();
                manifest.roles.get(*r) != Some(&now)
            })
            .collect();
        if !changed.is_empty() {
            status.problems.push(format!(
                "o perfil salvo difere do aplicado em: {}",
                changed.join(", ")
            ));
        }
        status.state = if status.problems.is_empty() {
            "ok"
        } else {
            "divergente"
        }
        .into();
        status.applied_at = manifest.at.clone();
        status.roles = Some(manifest.roles.clone());
        status.warnings = Some(restart_notices(harness));
        Ok(status)
    }

    // ------------------------------------------------------------------ integration with `kg install`

    /// Installs (or updates) the `kg:*` commands of the harness without touching files of somebody else.
    pub fn install_commands(
        &self,
        harness: &str,
        project_dir: Option<&Path>,
        force: bool,
        simulate: bool,
        log: &mut Vec<String>,
    ) -> Result<()> {
        let scope = if project_dir.is_some() {
            Scope::Project
        } else {
            Scope::User
        };
        let destination = self.base(harness, scope, project_dir)?;
        let profile = self.config.resolve(harness, None, None)?;
        let desired = self.command_files(harness, Some(&profile));
        let actions = self.plan(&destination, &desired);
        for a in &actions {
            if a.action == "conflito" && !force {
                log.push(format!(
                    "  comando: {} pertence ao usuário; mantido (use --forcar para substituir)",
                    a.file
                ));
            }
        }
        let changes: Vec<(PathBuf, Option<String>)> = actions
            .iter()
            .filter(|a| {
                matches!(a.action.as_str(), "criar" | "atualizar")
                    || (a.action == "conflito" && force)
            })
            .map(|a| (PathBuf::from(&a.file), Some(desired[&a.relative].clone())))
            .collect();
        if changes.is_empty() {
            log.push(format!(
                "  comandos kg:*: já atuais em {}",
                destination.display()
            ));
        } else if simulate {
            log.push(format!(
                "  (simulação) gravaria {} comando(s) kg:* em {}",
                changes.len(),
                destination.display()
            ));
        } else {
            let _lock = self.config.lock()?;
            self.transaction(harness, &destination, &changes)?;
            log.push(format!(
                "  comandos kg:*: {} gravado(s) em {}",
                changes.len(),
                destination.display()
            ));
        }
        Ok(())
    }

    /// Removes only the agents and commands that carry the kg mark.
    pub fn remove_managed(
        &self,
        harness: &str,
        project_dir: Option<&Path>,
        simulate: bool,
        log: &mut Vec<String>,
    ) -> Result<()> {
        let scope = if project_dir.is_some() {
            Scope::Project
        } else {
            Scope::User
        };
        let destination = self.base(harness, scope, project_dir)?;
        let placeholder: Roles = ROLES
            .iter()
            .map(|r| {
                (
                    r.to_string(),
                    super::config::ResolvedRole {
                        entry: RoleEntry {
                            provider: "x".into(),
                            model: "x".into(),
                            effort: String::new(),
                        },
                        origin: "global".into(),
                    },
                )
            })
            .collect();
        let relatives: Vec<String> = self
            .agent_files(harness, &placeholder)
            .into_keys()
            .chain(self.command_files(harness, None).into_keys())
            .collect();
        let targets: Vec<PathBuf> = relatives
            .iter()
            .map(|r| destination.join(r))
            .filter(|p| p.is_file() && is_managed(p))
            .collect();
        if targets.is_empty() {
            return Ok(());
        }
        if simulate {
            log.push(format!(
                "  (simulação) removeria {} agente(s)/comando(s) kg em {}",
                targets.len(),
                destination.display()
            ));
            return Ok(());
        }
        {
            let _lock = self.config.lock()?;
            let changes: Vec<(PathBuf, Option<String>)> =
                targets.iter().map(|t| (t.clone(), None)).collect();
            self.transaction(harness, &destination, &changes)?;
            let mut manifests = self.manifests()?;
            if manifests
                .remove(&format!("{harness}@{}", destination.display()))
                .is_some()
            {
                self.write_manifests(&manifests)?;
            }
        }
        for target in &targets {
            if let Some(parent) = target.parent()
                && parent != destination
                && parent.is_dir()
                && fs::read_dir(parent).is_ok_and(|mut d| d.next().is_none())
            {
                let _ = fs::remove_dir(parent);
            }
        }
        log.push(format!(
            "  agentes/comandos kg: {} removido(s) de {}",
            targets.len(),
            destination.display()
        ));
        Ok(())
    }
}

fn nothing_to_revert(destination: &Path) -> kg_core::KgError {
    harness_error(
        "NADA_A_REVERTER",
        format!("não há aplicação a reverter em {}", destination.display()),
        "destino",
        "",
    )
}
