//! Local configuration store: independent profiles per harness, explicit per-project override and optimistic revision.
//!
//! No harness inherits another's profile. A project override only covers the roles it defines, and every resolved
//! role says where it came from. The file (`harness.json`) and its lock (`.harness.lock`, an exclusive `flock`) are
//! the ones the Python implementation uses, so both can run against the same directory.

use std::collections::BTreeMap;
use std::fs;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use kg_core::secrets;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::capabilities::{self, Capabilities, Problem, RoleEntry};
use super::{
    HARNESSES, HarnessEnv, ROLES, Result, check_harness, harness_error, pretty_sorted,
    resolve_path, write_private,
};

pub const FIELDS: [&str; 3] = ["provedor", "modelo", "esforco"];
pub const DEFAULT_PARALLELISM: i64 = 2;

/// Escalation policy: whether a failed task may be retried or promoted to a higher level, and how many times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Escalation {
    #[serde(rename = "habilitado", default)]
    pub enabled: bool,
    #[serde(rename = "maxTentativas", default = "default_attempts")]
    pub max_attempts: i64,
    #[serde(rename = "maxPromocoes", default = "default_promotions")]
    pub max_promotions: i64,
}

fn default_attempts() -> i64 {
    2
}

fn default_promotions() -> i64 {
    1
}

impl Default for Escalation {
    fn default() -> Self {
        Self {
            enabled: false,
            max_attempts: default_attempts(),
            max_promotions: default_promotions(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(rename = "papeis", default)]
    pub roles: BTreeMap<String, RoleEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectOverride {
    #[serde(rename = "perfis", default)]
    pub profiles: BTreeMap<String, Profile>,
}

/// The whole `harness.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HarnessConfig {
    #[serde(rename = "versao")]
    pub version: i64,
    #[serde(rename = "revisao")]
    pub revision: i64,
    #[serde(rename = "perfis")]
    pub profiles: BTreeMap<String, Profile>,
    #[serde(rename = "projetos")]
    pub projects: BTreeMap<String, ProjectOverride>,
    #[serde(rename = "escalonamento")]
    pub escalation: Escalation,
    #[serde(rename = "paralelismo")]
    pub parallelism: i64,
    /// Keys this version does not know are kept when the file is rewritten.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for HarnessConfig {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            profiles: BTreeMap::new(),
            projects: BTreeMap::new(),
            escalation: Escalation::default(),
            parallelism: DEFAULT_PARALLELISM,
            extra: Map::new(),
        }
    }
}

/// A role with where it came from: `global` or `projeto:<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedRole {
    #[serde(flatten)]
    pub entry: RoleEntry,
    #[serde(rename = "origem")]
    pub origin: String,
}

pub type Roles = BTreeMap<String, ResolvedRole>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Validation {
    #[serde(rename = "valido")]
    pub valid: bool,
    #[serde(rename = "problemas")]
    pub problems: Vec<Problem>,
    #[serde(rename = "avisos")]
    pub warnings: Vec<String>,
    #[serde(rename = "faltando")]
    pub missing: Vec<String>,
}

/// What `save` changes. `roles` is the raw JSON the caller sent (`{role: {provedor, modelo, esforco} | null}`), so
/// forbidden fields and secrets are refused here instead of being silently dropped.
#[derive(Debug, Clone, Default)]
pub struct SaveRequest {
    pub harness: String,
    pub roles: Option<Value>,
    /// Save as an override of this project instead of the global profile.
    pub project: Option<String>,
    /// The revision the caller loaded; a different one is a conflict.
    pub revision: Option<i64>,
    pub directory: Option<PathBuf>,
    pub escalation: Option<Value>,
    pub parallelism: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveResult {
    pub harness: String,
    #[serde(rename = "projeto")]
    pub project: Option<String>,
    #[serde(rename = "revisao")]
    pub revision: i64,
    #[serde(rename = "mudou")]
    pub changed: bool,
    #[serde(rename = "papeis")]
    pub roles: Roles,
    #[serde(rename = "avisos")]
    pub warnings: Vec<String>,
}

/// An exclusive lock on the configuration directory, released when dropped.
pub struct ConfigLock {
    file: fs::File,
}

impl Drop for ConfigLock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is owned by `self.file`, which is open for the whole call.
        unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_UN) };
    }
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    env: HarnessEnv,
}

fn expand_user(path: &Path, home: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) => home.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

fn invalid(message: impl Into<String>, path: &str) -> kg_core::KgError {
    harness_error("CONFIG_INVALIDA", message, path, "")
}

fn is_int(value: &Value) -> Option<i64> {
    value.as_i64()
}

impl ConfigStore {
    pub fn new(env: HarnessEnv) -> Self {
        Self { env }
    }

    pub fn env(&self) -> &HarnessEnv {
        &self.env
    }

    /// `$KG_CONFIG_DIR`, else `$XDG_CONFIG_HOME/kg`, else `~/.config/kg`.
    pub fn dir(&self) -> PathBuf {
        if let Some(dir) = &self.env.kg_config_dir {
            return resolve_path(&expand_user(dir, &self.env.home));
        }
        self.env
            .xdg_config_home
            .clone()
            .unwrap_or_else(|| self.env.home.join(".config"))
            .join("kg")
    }

    pub fn path(&self) -> PathBuf {
        self.dir().join("harness.json")
    }

    /// Takes the exclusive lock, waiting for whoever holds it.
    pub fn lock(&self) -> Result<ConfigLock> {
        let dir = self.dir();
        let io = |e: std::io::Error| {
            harness_error(
                "TRAVA_FALHOU",
                format!("não foi possível travar {}: {e}", dir.display()),
                &dir.display().to_string(),
                "",
            )
        };
        fs::create_dir_all(&dir).map_err(io)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(".harness.lock"))
            .map_err(io)?;
        // SAFETY: the descriptor is owned by `file`, which outlives the call.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
        if rc != 0 {
            return Err(io(std::io::Error::last_os_error()));
        }
        Ok(ConfigLock { file })
    }

    pub fn read(&self) -> Result<HarnessConfig> {
        let path = self.path();
        if !path.is_file() {
            return Ok(HarnessConfig::default());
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

    pub(super) fn write(&self, data: &HarnessConfig) -> Result<()> {
        let value = serde_json::to_value(data).expect("the configuration serializes");
        write_private(&self.path(), &(pretty_sorted(&value) + "\n"))
    }

    /// `{role: {provedor, modelo, esforco, origem}}` of a harness: the project override wins role by role.
    pub fn resolve(
        &self,
        harness: &str,
        project: Option<&str>,
        data: Option<&HarnessConfig>,
    ) -> Result<Roles> {
        check_harness(harness)?;
        let owned;
        let data = match data {
            Some(d) => d,
            None => {
                owned = self.read()?;
                &owned
            }
        };
        let mut out = Roles::new();
        if let Some(profile) = data.profiles.get(harness) {
            for (role, entry) in &profile.roles {
                out.insert(
                    role.clone(),
                    ResolvedRole {
                        entry: entry.clone(),
                        origin: "global".into(),
                    },
                );
            }
        }
        if let Some(project) = project.filter(|p| !p.is_empty())
            && let Some(own) = data
                .projects
                .get(project)
                .and_then(|p| p.profiles.get(harness))
        {
            for (role, entry) in &own.roles {
                out.insert(
                    role.clone(),
                    ResolvedRole {
                        entry: entry.clone(),
                        origin: format!("projeto:{project}"),
                    },
                );
            }
        }
        Ok(out)
    }

    /// The shape of what arrives: only known roles and only the profile fields (no keys, tokens or secrets).
    pub fn check_roles(roles: &Value) -> Result<BTreeMap<String, Option<RoleEntry>>> {
        let known = format!("Papéis: {}", ROLES.join(", "));
        let Some(map) = roles.as_object().filter(|m| !m.is_empty()) else {
            return Err(harness_error(
                "CONFIG_INVALIDA",
                "informe ao menos um papel",
                "papeis",
                &known,
            ));
        };
        let mut clean = BTreeMap::new();
        for (role, entry) in map {
            if !ROLES.contains(&role.as_str()) {
                let shown: String = role.chars().take(40).collect();
                return Err(harness_error(
                    "CONFIG_INVALIDA",
                    format!("papel desconhecido: {shown:?}"),
                    "papeis",
                    &known,
                ));
            }
            if entry.is_null() {
                clean.insert(role.clone(), None);
                continue;
            }
            let fields = entry.as_object().filter(|m| {
                m.keys()
                    .all(|k| FIELDS.contains(&k.as_str()) || k == "origem")
            });
            let Some(fields) = fields else {
                let mut extras: Vec<&str> = entry
                    .as_object()
                    .map(|m| {
                        m.keys()
                            .map(String::as_str)
                            .filter(|k| !FIELDS.contains(k) && *k != "origem")
                            .collect()
                    })
                    .unwrap_or_default();
                extras.sort();
                let listed = if extras.is_empty() {
                    "?".to_string()
                } else {
                    extras.join(", ")
                };
                return Err(harness_error(
                    "CONFIG_CAMPO_PROIBIDO",
                    format!("campos não aceitos em {role}: {listed}"),
                    &format!("papeis.{role}"),
                    "Só provedor, modelo e esforco; credenciais ficam no harness",
                ));
            };
            let mut item = Map::new();
            for field in FIELDS {
                let value = match fields.get(field) {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::String(s)) => s.trim().to_string(),
                    Some(_) => {
                        return Err(invalid(
                            format!("{field} deve ser texto"),
                            &format!("papeis.{role}.{field}"),
                        ));
                    }
                };
                item.insert(field.into(), value.into());
            }
            if !secrets::scan(&Value::Object(item.clone())).is_empty() {
                return Err(harness_error(
                    "CONFIG_SEGREDO",
                    format!("o papel {role} contém o que parece um segredo"),
                    &format!("papeis.{role}"),
                    "Nada foi gravado; autentique pelo próprio harness",
                ));
            }
            let text = |k: &str| item[k].as_str().unwrap_or_default().to_string();
            clean.insert(
                role.clone(),
                Some(RoleEntry {
                    provider: text("provedor"),
                    model: text("modelo"),
                    effort: text("esforco"),
                }),
            );
        }
        Ok(clean)
    }

    /// `{valid, problems, warnings, missing}` of the roles against the capabilities of the harness.
    pub fn validate(
        &self,
        harness: &str,
        roles: &BTreeMap<String, RoleEntry>,
        directory: Option<&Path>,
        capabilities: Option<&Capabilities>,
    ) -> Result<Validation> {
        check_harness(harness)?;
        let discovered;
        let cap = match capabilities {
            Some(c) => c,
            None => {
                discovered = capabilities::discover(&self.env, harness, directory, false)?;
                &discovered
            }
        };
        let mut problems = Vec::new();
        let mut warnings = cap.warnings.clone();
        for role in ROLES {
            if let Some(entry) = roles.get(role) {
                let (p, w) = capabilities::validate_role(cap, entry, &format!("{harness}.{role}"));
                problems.extend(p);
                warnings.extend(w);
            }
        }
        Ok(Validation {
            valid: problems.is_empty(),
            problems,
            warnings,
            missing: ROLES
                .iter()
                .filter(|r| !roles.contains_key(**r))
                .map(|r| r.to_string())
                .collect(),
        })
    }

    /// `validate` for the raw JSON of a request (the panel's `validar`).
    pub fn validate_json(
        &self,
        harness: &str,
        roles: &Value,
        directory: Option<&Path>,
    ) -> Result<Validation> {
        check_harness(harness)?;
        let clean: BTreeMap<String, RoleEntry> = Self::check_roles(roles)?
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k, v)))
            .collect();
        self.validate(harness, &clean, directory, None)
    }

    /// Writes the roles given (`null` removes one), only when every one is supported; other harnesses are untouched.
    pub fn save(&self, request: &SaveRequest) -> Result<SaveResult> {
        let harness = check_harness(&request.harness)?;
        let wanted = match &request.roles {
            Some(Value::Null) | None => BTreeMap::new(),
            Some(Value::Object(m)) if m.is_empty() => BTreeMap::new(),
            Some(value) => Self::check_roles(value)?,
        };
        let mut warnings = Vec::new();
        let to_validate: BTreeMap<String, RoleEntry> = wanted
            .iter()
            .filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v)))
            .collect();
        if !to_validate.is_empty() {
            let report =
                self.validate(harness, &to_validate, request.directory.as_deref(), None)?;
            if let Some(first) = report.problems.first() {
                let mut e = harness_error(
                    &first.code,
                    first.message.clone(),
                    &first.path,
                    first.hint.as_deref().unwrap_or(""),
                );
                e = e.with_errors(
                    report
                        .problems
                        .iter()
                        .map(|p| serde_json::to_value(p).expect("a problem serializes"))
                        .collect(),
                );
                return Err(e);
            }
            warnings = report.warnings;
        }
        let project = request.project.as_deref().filter(|p| !p.is_empty());
        let _lock = self.lock()?;
        let mut data = self.read()?;
        if let Some(asked) = request.revision
            && asked != data.revision
        {
            return Err(harness_error(
                "CONFIG_CONFLITANTE",
                format!("a configuração mudou (revisão atual {})", data.revision),
                "revisao",
                "Recarregue e reaplique a sua mudança",
            )
            .with("revisaoAtual", data.revision));
        }
        let before = data.clone();
        if !wanted.is_empty() {
            let profiles = match project {
                None => &mut data.profiles,
                Some(p) => &mut data.projects.entry(p.to_string()).or_default().profiles,
            };
            let profile = profiles.entry(harness.to_string()).or_default();
            for (role, entry) in wanted {
                match entry {
                    None => {
                        profile.roles.remove(&role);
                    }
                    Some(entry) => {
                        profile.roles.insert(role, entry);
                    }
                }
            }
            if profile.roles.is_empty() {
                profiles.remove(harness);
            }
            if let Some(p) = project
                && data.projects.get(p).is_some_and(|o| o.profiles.is_empty())
            {
                data.projects.remove(p);
            }
        }
        if let Some(update) = &request.escalation {
            data.escalation = merge_escalation(&data.escalation, update)?;
        }
        if let Some(value) = &request.parallelism {
            match is_int(value) {
                Some(n) if (1..=8).contains(&n) => data.parallelism = n,
                _ => return Err(invalid("paralelismo deve ser de 1 a 8", "paralelismo")),
            }
        }
        let changed = data != before;
        if changed {
            data.revision += 1;
            self.write(&data)?;
        }
        Ok(SaveResult {
            harness: harness.to_string(),
            project: request.project.clone(),
            revision: data.revision,
            changed,
            roles: self.resolve(harness, request.project.as_deref(), Some(&data))?,
            warnings,
        })
    }

    /// The configuration as the CLI, the MCP and the panel show it.
    pub fn show(&self, project: Option<&str>) -> Result<Value> {
        let data = self.read()?;
        let mut profiles = Map::new();
        for harness in HARNESSES {
            profiles.insert(
                harness.into(),
                serde_json::to_value(self.resolve(harness, project, Some(&data))?)
                    .expect("roles serialize"),
            );
        }
        Ok(json!({
            "arquivo": self.path().display().to_string(),
            "revisao": data.revision,
            "projeto": project,
            "perfis": profiles,
            "projetosComOverride": data.projects.keys().collect::<Vec<_>>(),
            "escalonamento": data.escalation,
            "paralelismo": data.parallelism,
        }))
    }
}

fn merge_escalation(current: &Escalation, update: &Value) -> Result<Escalation> {
    let message = "escalonamento: habilitado (true/false), maxTentativas 1 a 5, maxPromocoes 0 a 5";
    let Some(update) = update.as_object() else {
        return Err(invalid(message, "escalonamento"));
    };
    let mut merged = match serde_json::to_value(current) {
        Ok(Value::Object(m)) => m,
        _ => unreachable!("an escalation is an object"),
    };
    for (k, v) in update {
        merged.insert(k.clone(), v.clone());
    }
    let allowed = ["habilitado", "maxTentativas", "maxPromocoes"];
    let in_range = |key: &str| {
        merged
            .get(key)
            .and_then(is_int)
            .filter(|n| (0..=5).contains(n))
    };
    let well_formed = merged.len() == allowed.len()
        && merged.keys().all(|k| allowed.contains(&k.as_str()))
        && merged.get("habilitado").is_some_and(Value::is_boolean);
    match (
        well_formed,
        in_range("maxTentativas"),
        in_range("maxPromocoes"),
    ) {
        (true, Some(attempts), Some(promotions)) if attempts >= 1 => Ok(Escalation {
            enabled: merged["habilitado"].as_bool().unwrap_or(false),
            max_attempts: attempts,
            max_promotions: promotions,
        }),
        _ => Err(invalid(message, "escalonamento")),
    }
}
