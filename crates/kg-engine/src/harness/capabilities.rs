//! What each installed harness supports, discovered locally (never inventing models or efforts).
//!
//! Contracts checked against Claude Code 2.1.332, Codex CLI 0.171.0 and OpenCode 2.4.2:
//!
//! - Claude Code: agent in `agents/<name>.md` (frontmatter `model`, `effort`); the provider is always Anthropic; there
//!   is no local model catalog, so it accepts the CLI aliases or a `claude-*` id; efforts are those of `--effort`.
//! - Codex: role in `agents/<name>.toml` (`model`, `model_reasoning_effort`, `model_provider`) delegated by
//!   `spawn_agent` with `agent_type`; the catalog comes from `models_cache.json`; no `/` commands, only skills
//!   (`$kg:<name>`).
//! - OpenCode: agent in `agents/<name>.md` with `model: provider/model#variant`; the catalog comes from its own
//!   server (`opencode api GET /api/model`).

use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{HarnessEnv, Result, check_harness, resolve_path};

pub const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const CLAUDE_ALIASES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];
pub const CODEX_EFFORTS_WITHOUT_CATALOG: [&str; 5] = ["minimal", "low", "medium", "high", "xhigh"];
const CLAUDE_ID: &str = "^claude-[a-z0-9][a-z0-9.-]*$";
const CACHE_VALIDITY: Duration = Duration::from_secs(300);
const OPENCODE_ATTEMPTS: usize = 4;
const VERSION_TIMEOUT: Duration = Duration::from_secs(20);
const CATALOG_TIMEOUT: Duration = Duration::from_secs(45);

static MODEL_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.:/-]{0,127}$").unwrap());
static PROVIDER_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$").unwrap());
static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+\.\d+\.\d+").unwrap());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCaps {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "esforcos")]
    pub efforts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderCaps {
    pub id: String,
    #[serde(rename = "catalogo")]
    pub catalog: bool,
    #[serde(rename = "entradaLivre")]
    pub free_input: bool,
    /// Regex a hand-typed model must match when the provider has no catalog (Claude).
    #[serde(
        rename = "padraoModelo",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub model_pattern: Option<String>,
    #[serde(rename = "modelos")]
    pub models: Vec<ModelCaps>,
    /// Efforts accepted when the model is not in the catalog.
    #[serde(rename = "esforcos")]
    pub efforts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delegation {
    #[serde(rename = "suportada")]
    pub supported: bool,
    #[serde(rename = "mecanismo")]
    pub mechanism: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandInfo {
    #[serde(rename = "formato")]
    pub format: String,
    #[serde(rename = "local")]
    pub location: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    pub harness: String,
    #[serde(rename = "instalado")]
    pub installed: bool,
    #[serde(rename = "versao")]
    pub version: Option<String>,
    #[serde(rename = "provedores")]
    pub providers: Vec<ProviderCaps>,
    #[serde(rename = "limitacoes")]
    pub limitations: Vec<String>,
    #[serde(rename = "avisos")]
    pub warnings: Vec<String>,
    #[serde(rename = "delegacao")]
    pub delegation: Delegation,
    #[serde(rename = "comandos")]
    pub commands: CommandInfo,
    /// OpenCode without a catalog: any provider and model is accepted, unverified.
    #[serde(
        rename = "entradaLivreGeral",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub free_input_overall: Option<bool>,
}

/// A role as it reaches validation: `{provedor, modelo, esforco}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleEntry {
    #[serde(rename = "provedor", default)]
    pub provider: String,
    #[serde(rename = "modelo", default)]
    pub model: String,
    #[serde(rename = "esforco", default)]
    pub effort: String,
}

/// One reason a role is not supported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    #[serde(rename = "codigo")]
    pub code: String,
    #[serde(rename = "caminho")]
    pub path: String,
    #[serde(rename = "mensagem")]
    pub message: String,
    #[serde(rename = "dica", default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

// ------------------------------------------------------------------ execution of the harness executables

/// Runs `program` and returns its stdout and stderr; `None` when it cannot start or exceeds the time limit.
fn run(
    env: &HarnessEnv,
    program: &Path,
    args: &[&str],
    limit: Duration,
) -> Option<(String, String)> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env("PATH", &env.path)
        .env("HOME", &env.home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A script written a moment ago can still be open for writing in another thread of a busy process.
    let mut child = None;
    for _ in 0..50 {
        match command.spawn() {
            Ok(c) => {
                child = Some(c);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
    let mut child = child?;
    let (mut out, mut err) = (child.stdout.take()?, child.stderr.take()?);
    let read_out = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        text
    });
    let read_err = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = err.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    Some((read_out.join().ok()?, read_err.join().ok()?))
}

fn version_of(env: &HarnessEnv, binary: &str) -> (Option<PathBuf>, Option<String>) {
    let Some(path) = env.find_binary(binary) else {
        return (None, None);
    };
    let version = run(env, &path, &["--version"], VERSION_TIMEOUT).and_then(|(o, e)| {
        VERSION
            .find(&format!("{o}{e}"))
            .map(|m| m.as_str().to_string())
    });
    (Some(path), version)
}

fn base(env: &HarnessEnv, harness: &str, binary: &str) -> Capabilities {
    let (path, version) = version_of(env, binary);
    Capabilities {
        harness: harness.into(),
        installed: path.is_some(),
        version,
        providers: Vec::new(),
        limitations: Vec::new(),
        warnings: Vec::new(),
        delegation: Delegation {
            supported: false,
            mechanism: String::new(),
        },
        commands: CommandInfo {
            format: String::new(),
            location: String::new(),
        },
        free_input_overall: None,
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn claude(env: &HarnessEnv) -> Capabilities {
    let mut c = base(env, "claude", "claude");
    c.providers = vec![ProviderCaps {
        id: "anthropic".into(),
        catalog: false,
        free_input: true,
        model_pattern: Some(CLAUDE_ID.into()),
        efforts: strings(&CLAUDE_EFFORTS),
        models: CLAUDE_ALIASES
            .iter()
            .map(|a| ModelCaps {
                id: a.to_string(),
                name: format!("{a} (apelido do CLI)"),
                efforts: strings(&CLAUDE_EFFORTS),
            })
            .collect(),
    }];
    c.delegation = Delegation {
        supported: true,
        mechanism: "ferramenta Agent com subagent_type kg-<nivel>".into(),
    };
    c.commands = CommandInfo {
        format: "/kg:<nome>".into(),
        location: "commands/kg/<nome>.md".into(),
    };
    c.limitations = strings(&[
        "O provedor é sempre Anthropic (Bedrock/Vertex são escolhidos pelo ambiente, não por agente)",
        "Não há catálogo local: a existência do modelo e o suporte a cada esforço não são verificáveis antes da execução",
    ]);
    c
}

/// The user's `config.toml` of Codex, when it exists and parses.
fn codex_config(env: &HarnessEnv) -> Option<toml::Table> {
    let text = std::fs::read_to_string(env.codex_home().join("config.toml")).ok()?;
    text.parse::<toml::Table>().ok()
}

/// Codex only loads `.codex/` (roles and hooks) from a project marked as trusted in the user's `config.toml`.
pub fn codex_trusts(env: &HarnessEnv, directory: &Path) -> bool {
    let Some(config) = codex_config(env) else {
        return false;
    };
    let directory = resolve_path(directory);
    let trusted: Vec<PathBuf> = config
        .get("projects")
        .and_then(|p| p.as_table())
        .into_iter()
        .flatten()
        .filter(|(_, v)| {
            v.as_table()
                .and_then(|t| t.get("trust_level"))
                .and_then(|l| l.as_str())
                == Some("trusted")
        })
        .map(|(p, _)| PathBuf::from(p))
        .collect();
    directory
        .ancestors()
        .any(|a| trusted.iter().any(|t| t == a))
}

fn codex(env: &HarnessEnv) -> Capabilities {
    let mut c = base(env, "codex", "codex");
    let models: Vec<ModelCaps> =
        std::fs::read_to_string(env.codex_home().join("models_cache.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|cache| cache.get("models").and_then(Value::as_array).cloned())
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let slug = m
                    .get("slug")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())?;
                if m.get("visibility").and_then(Value::as_str) == Some("hide") {
                    return None;
                }
                let name = m
                    .get("display_name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(slug);
                let efforts = m
                    .get("supported_reasoning_levels")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l.get("effort").and_then(Value::as_str).map(String::from))
                    .collect();
                Some(ModelCaps {
                    id: slug.into(),
                    name: name.into(),
                    efforts,
                })
            })
            .collect();
    let openai = if models.is_empty() {
        c.warnings.push(
            "catálogo do Codex indisponível (models_cache.json): informe o id do modelo".into(),
        );
        ProviderCaps {
            id: "openai".into(),
            catalog: false,
            free_input: true,
            model_pattern: None,
            models: Vec::new(),
            efforts: strings(&CODEX_EFFORTS_WITHOUT_CATALOG),
        }
    } else {
        ProviderCaps {
            id: "openai".into(),
            catalog: true,
            free_input: false,
            model_pattern: None,
            models,
            efforts: Vec::new(),
        }
    };
    c.providers = vec![openai];
    let custom: Vec<String> = codex_config(env)
        .and_then(|cfg| {
            cfg.get("model_providers")
                .and_then(|p| p.as_table())
                .cloned()
        })
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default();
    let mut custom = custom;
    custom.sort();
    for name in custom {
        c.providers.push(ProviderCaps {
            id: name,
            catalog: false,
            free_input: true,
            model_pattern: None,
            models: Vec::new(),
            efforts: strings(&CODEX_EFFORTS_WITHOUT_CATALOG),
        });
    }
    c.delegation = Delegation {
        supported: c.installed,
        mechanism: "spawn_agent com agent_type kg-<nivel>".into(),
    };
    c.commands = CommandInfo {
        format: "$kg:<nome>".into(),
        location: "skills/kg-<nome>/SKILL.md".into(),
    };
    c.limitations = strings(&[
        "Codex não tem comandos '/' personalizados: os fluxos são skills invocadas com $kg:<nome>",
        "A skill não troca o modelo da sessão principal: o perfil do orquestrador vale quando ele é delegado ou quando a sessão é aberta com esse modelo",
    ]);
    c
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The enabled models of the OpenCode catalog by provider, or nothing when it cannot be read.
fn opencode_catalog(env: &HarnessEnv, directory: &Path) -> BTreeMap<String, Vec<ModelCaps>> {
    let Some(binary) = env.find_binary("opencode") else {
        return BTreeMap::new();
    };
    let query = format!(
        "/api/model?location%5Bdirectory%5D={}",
        percent_encode(&directory.to_string_lossy())
    );
    let mut catalog: Vec<Value> = Vec::new();
    for attempt in 0..OPENCODE_ATTEMPTS {
        // in a directory not yet opened the server answers empty while it loads the providers
        let Some((out, _)) = run(env, &binary, &["api", "GET", &query], CATALOG_TIMEOUT) else {
            return BTreeMap::new();
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&out) else {
            return BTreeMap::new();
        };
        let Some(data) = parsed.get("data").and_then(Value::as_array) else {
            return BTreeMap::new();
        };
        catalog = data.clone();
        if !catalog.is_empty() {
            break;
        }
        if attempt + 1 < OPENCODE_ATTEMPTS {
            std::thread::sleep(env.opencode_retry_wait);
        }
    }
    let mut providers: BTreeMap<String, Vec<ModelCaps>> = BTreeMap::new();
    for m in &catalog {
        if m.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let (Some(provider), Some(id)) = (
            m.get("providerID").and_then(Value::as_str),
            m.get("id").and_then(Value::as_str),
        ) else {
            return BTreeMap::new();
        };
        let name = m
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        let efforts = m
            .get("variants")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
            .collect();
        providers
            .entry(provider.into())
            .or_default()
            .push(ModelCaps {
                id: id.into(),
                name: name.into(),
                efforts,
            });
    }
    providers
}

fn opencode(env: &HarnessEnv, directory: &Path) -> Capabilities {
    let mut c = base(env, "opencode", "opencode");
    let providers = if c.installed {
        opencode_catalog(env, directory)
    } else {
        BTreeMap::new()
    };
    if providers.is_empty() {
        c.warnings.push(
            "catálogo do OpenCode indisponível: informe provedor e modelo; variantes não são verificáveis, então deixe o esforço em branco".into(),
        );
    } else {
        c.providers = providers
            .into_iter()
            .map(|(id, mut models)| {
                models.sort_by(|a, b| a.id.cmp(&b.id));
                ProviderCaps {
                    id,
                    catalog: true,
                    free_input: false,
                    model_pattern: None,
                    models,
                    efforts: Vec::new(),
                }
            })
            .collect();
    }
    c.free_input_overall = Some(c.providers.is_empty());
    c.delegation = Delegation {
        supported: c.installed,
        mechanism: "ferramenta subagent com kg-<nivel> e o model do perfil".into(),
    };
    c.commands = CommandInfo {
        format: "/kg:<nome>".into(),
        location: "commands/kg:<nome>.md".into(),
    };
    c.limitations = strings(&[
        "Na 2.4.2 o subagente não aplica a variante do agente: o kg manda o orquestrador passá-la no parâmetro model",
        "'opencode run' não executa comandos /: use-os na interface (ou pela API)",
        "Depois de aplicar, recarregue o serviço ('opencode reload')",
    ]);
    c
}

type CacheKey = (
    String,
    PathBuf,
    PathBuf,
    Option<PathBuf>,
    std::ffi::OsString,
);

static CACHE: LazyLock<Mutex<HashMap<CacheKey, (Instant, Capabilities)>>> =
    LazyLock::new(Default::default);

/// Forgets every cached discovery (tests change the fake executables under the same paths).
pub fn clear_cache() {
    CACHE.lock().unwrap().clear();
}

/// Capabilities of a harness on this machine. Cached for five minutes unless `refresh`; a discovery that produced
/// warnings is not cached, so the next call tries again.
pub fn discover(
    env: &HarnessEnv,
    harness: &str,
    directory: Option<&Path>,
    refresh: bool,
) -> Result<Capabilities> {
    check_harness(harness)?;
    let directory = resolve_path(
        directory
            .map(Path::to_path_buf)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
            .as_path(),
    );
    let key: CacheKey = (
        harness.to_string(),
        directory.clone(),
        env.home.clone(),
        env.codex_home.clone(),
        env.path.clone(),
    );
    if !refresh
        && let Some((at, found)) = CACHE.lock().unwrap().get(&key)
        && at.elapsed() < CACHE_VALIDITY
    {
        return Ok(found.clone());
    }
    let found = match harness {
        "claude" => claude(env),
        "codex" => codex(env),
        _ => opencode(env, &directory),
    };
    if found.warnings.is_empty() {
        CACHE
            .lock()
            .unwrap()
            .insert(key, (Instant::now(), found.clone()));
    }
    Ok(found)
}

/// `(problems, warnings)` of a role `{provedor, modelo, esforco}` against the capabilities of its harness.
pub fn validate_role(
    cap: &Capabilities,
    entry: &RoleEntry,
    path: &str,
) -> (Vec<Problem>, Vec<String>) {
    let mut problems: Vec<Problem> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let add =
        |problems: &mut Vec<Problem>, code: &str, field: &str, message: String, hint: &str| {
            problems.push(Problem {
                code: code.into(),
                path: format!("{path}.{field}"),
                message,
                hint: (!hint.is_empty()).then(|| hint.to_string()),
            });
        };
    let (provider, model, effort) = (&entry.provider, &entry.model, &entry.effort);
    if provider.is_empty() || !PROVIDER_ID.is_match(provider) {
        add(
            &mut problems,
            "PROVEDOR_INVALIDO",
            "provedor",
            format!("provedor ausente ou inválido: {provider:?}"),
            "",
        );
    }
    if model.is_empty() || !MODEL_ID.is_match(model) {
        add(
            &mut problems,
            "MODELO_INVALIDO",
            "modelo",
            format!("modelo ausente ou inválido: {model:?}"),
            "",
        );
    }
    if !problems.is_empty() {
        return (problems, warnings);
    }
    let Some(info) = cap.providers.iter().find(|p| &p.id == provider) else {
        if cap.free_input_overall == Some(true) {
            warnings.push(format!(
                "{path}: provedor e modelo não verificados (catálogo indisponível)"
            ));
            if !effort.is_empty() {
                add(
                    &mut problems,
                    "ESFORCO_NAO_VERIFICAVEL",
                    "esforco",
                    "sem catálogo não dá para confirmar a variante".into(),
                    "Deixe o esforço em branco ou restaure o catálogo do harness",
                );
            }
            return (problems, warnings);
        }
        let known: Vec<&str> = cap.providers.iter().map(|p| p.id.as_str()).collect();
        add(
            &mut problems,
            "PROVEDOR_NAO_SUPORTADO",
            "provedor",
            format!("{} não tem o provedor {provider:?} habilitado", cap.harness),
            &format!("Disponíveis: {}", known.join(", ")),
        );
        return (problems, warnings);
    };
    let found = info.models.iter().find(|m| &m.id == model);
    if found.is_none() {
        if !info.free_input {
            add(
                &mut problems,
                "MODELO_NAO_SUPORTADO",
                "modelo",
                format!(
                    "{provider} não oferece o modelo {model:?} neste {}",
                    cap.harness
                ),
                "Escolha um modelo do catálogo (kg config capacidades)",
            );
            return (problems, warnings);
        }
        if let Some(pattern) = info.model_pattern.as_deref().filter(|p| !p.is_empty())
            && !Regex::new(pattern).is_ok_and(|re| re.is_match(model))
        {
            let aliases: Vec<&str> = info.models.iter().map(|m| m.id.as_str()).collect();
            add(
                &mut problems,
                "MODELO_NAO_SUPORTADO",
                "modelo",
                format!("{model:?} não é um apelido nem um id válido de {provider}"),
                &format!(
                    "Use um apelido ({}) ou um id no padrão {pattern}",
                    aliases.join(", ")
                ),
            );
            return (problems, warnings);
        }
        warnings.push(format!(
            "{path}: o modelo {model} foi informado à mão; a disponibilidade só se confirma na execução"
        ));
    }
    let accepted: &[String] = found.map_or(&info.efforts, |m| &m.efforts);
    if !effort.is_empty() && !accepted.contains(effort) {
        let list = if accepted.is_empty() {
            "nenhum (deixe em branco)".to_string()
        } else {
            accepted.join(", ")
        };
        add(
            &mut problems,
            "ESFORCO_NAO_SUPORTADO",
            "esforco",
            format!("{model} não aceita o esforço {effort:?} no {}", cap.harness),
            &format!("Aceitos: {list}"),
        );
    } else if effort.is_empty()
        && let Some(m) = found
        && !m.efforts.is_empty()
    {
        add(
            &mut problems,
            "ESFORCO_AUSENTE",
            "esforco",
            format!("escolha o esforço de {model}"),
            &format!("Aceitos: {}", m.efforts.join(", ")),
        );
    }
    (problems, warnings)
}
