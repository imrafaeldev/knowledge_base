//! Configuration of the agent harnesses (Codex, Claude Code and OpenCode): per-role profiles, capabilities discovered
//! on the machine, native agents and commands, and the state the local panel shows (port of `scripts/kglib/harness`).
//!
//! The configuration is local to the machine (`$KG_CONFIG_DIR`, else `$XDG_CONFIG_HOME/kg`, else `~/.config/kg`),
//! apart from the versioned project data, and never stores credentials: authentication is each harness's own.
//!
//! Persisted and wire formats keep the legacy Portuguese names (`perfis`, `papeis`, `provedor`, `modelo`, `esforco`,
//! error codes such as `CONFIG_CONFLITANTE`) so the Python implementation and the Rust one read each other's files and
//! the panel's JavaScript keeps working; Rust identifiers are English. Nothing here reads the process environment
//! after [`HarnessEnv::from_process`]: tests build an explicit [`HarnessEnv`] over temporary directories.

use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kg_core::KgError;
use serde_json::{Map, Value};

pub mod adapters;
pub mod capabilities;
pub mod config;
mod diff;
pub mod panel;
mod service;
pub mod texts;

#[cfg(test)]
mod tests;

pub const HARNESSES: [&str; 3] = ["codex", "claude", "opencode"];
pub const ROLES: [&str; 5] = ["simples", "medio", "alto", "complexo", "orquestrador"];

pub type Result<T, E = KgError> = std::result::Result<T, E>;

/// Error with a stable code, the offending path and a hint (empty strings are omitted).
pub fn harness_error(code: &str, message: impl Into<String>, path: &str, hint: &str) -> KgError {
    let mut e = KgError::new(code, message);
    if !path.is_empty() {
        e = e.at(path);
    }
    if !hint.is_empty() {
        e = e.hint(hint);
    }
    e
}

/// The legacy wire form of an error (`codigo`, `mensagem`, `caminho`, `dica`, `erros` plus the extras), which the
/// panel's JavaScript reads.
pub fn legacy_error(e: &KgError) -> Value {
    let mut out = Map::new();
    out.insert("codigo".into(), e.code.clone().into());
    out.insert("mensagem".into(), e.message.clone().into());
    out.insert("caminho".into(), e.path.clone().unwrap_or_default().into());
    out.insert("dica".into(), e.hint.clone().unwrap_or_default().into());
    if let Some(errors) = e.errors.as_deref().filter(|l| !l.is_empty()) {
        out.insert("erros".into(), Value::Array(errors.clone()));
    }
    if let Some(extra) = e.extra.as_deref() {
        for (k, v) in extra {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

pub fn check_harness(harness: &str) -> Result<&'static str> {
    HARNESSES
        .iter()
        .copied()
        .find(|h| *h == harness)
        .ok_or_else(|| {
            harness_error(
                "HARNESS_DESCONHECIDO",
                format!("harness desconhecido: {harness:?}"),
                "harness",
                &format!("Use {}", HARNESSES.join(", ")),
            )
        })
}

/// Everything the harness code reads from the machine: directories, the executable search path and timings. Built
/// from the process environment in production and from temporary directories in tests.
#[derive(Debug, Clone)]
pub struct HarnessEnv {
    pub home: PathBuf,
    /// `KG_CONFIG_DIR`.
    pub kg_config_dir: Option<PathBuf>,
    /// `XDG_CONFIG_HOME`.
    pub xdg_config_home: Option<PathBuf>,
    /// `CODEX_HOME`.
    pub codex_home: Option<PathBuf>,
    /// `CLAUDE_CONFIG_DIR`.
    pub claude_config_dir: Option<PathBuf>,
    /// `PATH`: where the harness executables are looked up.
    pub path: OsString,
    /// Pause between OpenCode catalog queries while its server still loads the providers.
    pub opencode_retry_wait: Duration,
    /// `BROWSER`: the command that opens URLs, when the person chose one.
    pub browser: Option<OsString>,
    /// Whether a graphical session exists (`DISPLAY`, `WAYLAND_DISPLAY` or macOS), so a browser can be opened.
    pub has_display: bool,
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

impl HarnessEnv {
    pub fn from_process() -> Self {
        Self {
            home: env_path("HOME")
                .or_else(std::env::home_dir)
                .unwrap_or_else(|| PathBuf::from("/")),
            kg_config_dir: env_path("KG_CONFIG_DIR"),
            xdg_config_home: env_path("XDG_CONFIG_HOME"),
            codex_home: env_path("CODEX_HOME"),
            claude_config_dir: env_path("CLAUDE_CONFIG_DIR"),
            path: std::env::var_os("PATH").unwrap_or_default(),
            opencode_retry_wait: Duration::from_millis(1500),
            browser: std::env::var_os("BROWSER").filter(|v| !v.is_empty()),
            has_display: cfg!(target_os = "macos")
                || ["DISPLAY", "WAYLAND_DISPLAY"]
                    .iter()
                    .any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty())),
        }
    }

    /// An isolated environment rooted at `home`: no overrides, an empty `PATH` and no waiting.
    pub fn isolated(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            kg_config_dir: None,
            xdg_config_home: None,
            codex_home: None,
            claude_config_dir: None,
            path: OsString::new(),
            opencode_retry_wait: Duration::ZERO,
            browser: None,
            has_display: false,
        }
    }

    pub fn codex_home(&self) -> PathBuf {
        self.codex_home
            .clone()
            .unwrap_or_else(|| self.home.join(".codex"))
    }

    /// Resolves `name` through [`Self::path`] (an executable regular file).
    pub fn find_binary(&self, name: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        std::env::split_paths(&self.path)
            .map(|dir| dir.join(name))
            .find(|candidate| {
                fs::metadata(candidate)
                    .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
            })
    }
}

/// Lexical normalization used where the legacy code called `Path.resolve()` on paths that may not exist.
pub(crate) fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    // The longest existing ancestor is resolved (symlinks), the rest is appended lexically.
    let mut tail = Vec::new();
    let mut base = absolute.as_path();
    while let Some(parent) = base.parent() {
        if let Ok(real) = fs::canonicalize(base) {
            let mut out = real;
            out.extend(tail.iter().rev());
            return out;
        }
        if let Some(name) = base.file_name() {
            tail.push(name.to_os_string());
        }
        base = parent;
    }
    absolute
}

/// Atomic write with mode 0600 (the configuration belongs to the person, not to the repository).
pub(crate) fn write_private(destination: &Path, text: &str) -> Result<()> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let io = |e: std::io::Error| {
        harness_error(
            "ESCRITA_FALHOU",
            format!("não foi possível gravar {}: {e}", destination.display()),
            &destination.display().to_string(),
            "",
        )
    };
    let parent = destination.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(io)?;
    let tmp = parent.join(format!(
        ".kg-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let write = || -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(&tmp, destination)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io)
}

/// JSON with sorted keys, two-space indent and raw non-ASCII, like `json.dumps(ensure_ascii=False, indent=2,
/// sort_keys=True)`.
pub(crate) fn pretty_sorted(value: &Value) -> String {
    fn sort(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                Value::Object(
                    keys.into_iter()
                        .map(|k| (k.clone(), sort(&map[k])))
                        .collect(),
                )
            }
            Value::Array(items) => Value::Array(items.iter().map(sort).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string_pretty(&sort(value)).expect("a Value always serializes")
}

/// A JSON string literal: also a valid YAML scalar and a valid TOML basic string.
pub(crate) fn json_string(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

/// `sha256:<hex>` of a text.
pub(crate) fn text_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("sha256:{:x}", Sha256::digest(text.as_bytes()))
}
