//! What the local configuration panel (`kg:config`) shows and does, and how it is opened.
//!
//! The HTTP server itself lives in `kg-server` (`config_panel`): this module is the part that does not depend on it,
//! so the CLI and the MCP can show the same state. [`state`] is the snapshot the panel renders, [`action`] runs one of
//! its `POST` actions, and [`open`] starts (or reuses) the panel and tries to open the browser, never claiming success
//! without an answer from the server.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::adapters::{Adapters, Scope};
use super::capabilities;
use super::config::SaveRequest;
use super::{HARNESSES, ROLES, Result, harness_error, write_private};

const READY_LIMIT: Duration = Duration::from_secs(10);
/// Seconds without requests after which the panel shuts itself down.
pub const IDLE_SECONDS: u64 = 30 * 60;

/// Everything the panel shows: configuration, capabilities and applied situation of each harness.
pub fn state(adapters: &Adapters, project: &str, directory: &Path, refresh: bool) -> Result<Value> {
    let config = adapters.config();
    let data = config.read()?;
    let mut harnesses = Map::new();
    for harness in HARNESSES {
        let cap = capabilities::discover(adapters.env(), harness, Some(directory), refresh)?;
        let mut situation = Map::new();
        for scope in [Scope::User, Scope::Project] {
            let status = match adapters.status(harness, scope, Some(directory), None) {
                Ok(s) => serde_json::to_value(s).expect("a status serializes"),
                Err(e) => json!({"estado": "erro", "problemas": [e.to_string()]}),
            };
            situation.insert(scope.as_str().into(), status);
        }
        let own = data
            .projects
            .get(project)
            .and_then(|p| p.profiles.get(harness))
            .map(|p| p.roles.clone())
            .unwrap_or_default();
        harnesses.insert(
            harness.into(),
            json!({
                "capacidades": cap,
                "global": config.resolve(harness, None, Some(&data))?,
                "override": own,
                "efetivo": config.resolve(harness, Some(project), Some(&data))?,
                "situacao": situation,
            }),
        );
    }
    Ok(json!({
        "revisao": data.revision,
        "projeto": project,
        "diretorio": directory.display().to_string(),
        "papeis": ROLES,
        "arquivo": config.path().display().to_string(),
        "harnesses": harnesses,
        "escalonamento": data.escalation,
        "paralelismo": data.parallelism,
    }))
}

/// One `POST /api/<name>` of the panel: `None` when the name is not an action.
pub fn action(
    adapters: &Adapters,
    name: &str,
    body: &Map<String, Value>,
    project: &str,
    directory: &Path,
) -> Result<Option<Value>> {
    let harness = body.get("harness").and_then(Value::as_str).unwrap_or("");
    let truthy = |key: &str| {
        body.get(key).is_some_and(|v| match v {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
        })
    };
    let scope = match body.get("escopo") {
        Some(Value::String(s)) if !s.is_empty() => Scope::parse(s)?,
        _ => Scope::User,
    };
    let config = adapters.config();
    let out = match name {
        "validar" => to_json(&config.validate_json(
            harness,
            body.get("papeis").unwrap_or(&Value::Null),
            Some(directory),
        )?),
        "salvar" => {
            let Some(revision) = body.get("revisao").and_then(Value::as_i64) else {
                return Err(harness_error(
                    "REVISAO_AUSENTE",
                    "informe a revisão carregada",
                    "revisao",
                    "",
                ));
            };
            to_json(&config.save(&SaveRequest {
                harness: harness.into(),
                roles: body.get("papeis").cloned(),
                project: truthy("override").then(|| project.to_string()),
                revision: Some(revision),
                directory: Some(directory.to_path_buf()),
                escalation: body.get("escalonamento").filter(|v| !v.is_null()).cloned(),
                parallelism: body.get("paralelismo").filter(|v| !v.is_null()).cloned(),
            })?)
        }
        "preview" => to_json(&adapters.preview(harness, Some(project), scope, Some(directory))?),
        "aplicar" => {
            let plan = body.get("plano").and_then(Value::as_str).unwrap_or("");
            if plan.is_empty() {
                return Err(harness_error(
                    "PLANO_AUSENTE",
                    "veja o preview antes de aplicar",
                    "plano",
                    "",
                ));
            }
            to_json(&adapters.apply(
                harness,
                Some(project),
                scope,
                Some(directory),
                Some(plan),
                body.get("forcar") == Some(&Value::Bool(true)),
            )?)
        }
        "reverter" => to_json(&adapters.revert(
            harness,
            scope,
            Some(directory),
            body.get("forcar") == Some(&Value::Bool(true)),
        )?),
        _ => return Ok(None),
    };
    Ok(Some(out))
}

fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("a panel answer serializes")
}

// ------------------------------------------------------------------ session of the running panel

/// The announcement of a running panel (`painel.json`, mode 0600): where it listens and the session token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelSession {
    pub pid: u32,
    #[serde(rename = "porta")]
    pub port: u16,
    pub token: String,
    #[serde(rename = "projeto")]
    pub project: String,
    #[serde(rename = "diretorio")]
    pub directory: String,
}

pub fn session_path(adapters: &Adapters) -> PathBuf {
    adapters.config().dir().join("painel.json")
}

pub fn read_session(adapters: &Adapters) -> Option<PanelSession> {
    serde_json::from_str(&std::fs::read_to_string(session_path(adapters)).ok()?).ok()
}

pub fn write_session(adapters: &Adapters, session: &PanelSession) -> Result<()> {
    write_private(
        &session_path(adapters),
        &(serde_json::to_string(session).expect("a session serializes") + "\n"),
    )
}

/// Removes the announcement when it is this process's.
pub fn remove_own_session(adapters: &Adapters) {
    if read_session(adapters).is_some_and(|s| s.pid == std::process::id()) {
        let _ = std::fs::remove_file(session_path(adapters));
    }
}

/// A fresh session token: 32 random bytes, URL-safe base64 without padding (like `secrets.token_urlsafe(32)`).
pub fn new_token() -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .expect("the system random source is readable");
    let mut out = String::with_capacity(43);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |acc, b| (acc << 8) | *b as u32) << (8 * (3 - chunk.len()));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// Whether the announced panel answers its ping for this project and directory.
pub fn responds(session: Option<&PanelSession>, project: &str, directory: &Path) -> bool {
    let Some(s) = session else {
        return false;
    };
    if s.project != project || s.directory != directory.display().to_string() {
        return false;
    }
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, s.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_secs(2)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let request = format!(
        "GET /api/ping HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-KG-Token: {}\r\nConnection: close\r\n\r\n",
        s.port, s.token
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
        .split_once("\r\n\r\n")
        .and_then(|(_, body)| serde_json::from_str::<Value>(body.trim()).ok())
        .is_some_and(|v| v["kg"] == "config")
}

// ------------------------------------------------------------------ opening

/// What the launcher is asked to start: a detached panel serving this project, logging to `log`.
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub project: String,
    pub directory: PathBuf,
    pub log: PathBuf,
}

/// A panel process that was just started.
pub trait PanelProcess {
    fn pid(&self) -> u32;
    fn exited(&mut self) -> bool;
    fn terminate(&mut self);
}

impl PanelProcess for Child {
    fn pid(&self) -> u32 {
        self.id()
    }

    fn exited(&mut self) -> bool {
        self.try_wait().map(|s| s.is_some()).unwrap_or(true)
    }

    fn terminate(&mut self) {
        let _ = self.kill();
        let _ = self.wait();
    }
}

pub type Launcher<'a> = dyn Fn(&LaunchRequest) -> Result<Box<dyn PanelProcess>> + 'a;

/// A launcher that starts `program config panel --project P --directory D` detached in its own process group, with
/// stdout and stderr in the log file. `program` is the `kg` binary.
pub fn process_launcher(
    program: PathBuf,
) -> impl Fn(&LaunchRequest) -> Result<Box<dyn PanelProcess>> {
    use std::os::unix::process::CommandExt;
    move |request| {
        let fail = |e: std::io::Error| {
            harness_error(
                "PAINEL_INDISPONIVEL",
                format!("não foi possível iniciar o painel de configuração: {e}"),
                &request.log.display().to_string(),
                "Rode 'kg config painel' no terminal para ver o erro",
            )
        };
        let log = std::fs::File::create(&request.log).map_err(fail)?;
        let child = Command::new(&program)
            .args([
                "config",
                "panel",
                "--project",
                &request.project,
                "--directory",
            ])
            .arg(&request.directory)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(fail)?)
            .stderr(log)
            .process_group(0)
            .spawn()
            .map_err(fail)?;
        Ok(Box::new(child))
    }
}

/// Reuses or starts the panel and tries to open the browser. Fails with a diagnosis: success is never declared
/// without an answer from the server.
pub fn open(
    adapters: &Adapters,
    project: &str,
    directory: &Path,
    browser: bool,
    launch: &Launcher<'_>,
) -> Result<Value> {
    let directory = super::resolve_path(directory);
    let mut session = read_session(adapters);
    let mut started = false;
    if !responds(session.as_ref(), project, &directory) {
        let dir = adapters.config().dir();
        std::fs::create_dir_all(&dir).map_err(|e| {
            harness_error(
                "PAINEL_INDISPONIVEL",
                format!("não foi possível preparar {}: {e}", dir.display()),
                &dir.display().to_string(),
                "",
            )
        })?;
        let log = dir.join("painel.log");
        let mut process = launch(&LaunchRequest {
            project: project.into(),
            directory: directory.clone(),
            log: log.clone(),
        })?;
        started = true;
        let limit = Instant::now() + READY_LIMIT;
        while Instant::now() < limit {
            session = read_session(adapters);
            if session.as_ref().is_some_and(|s| s.pid == process.pid())
                && responds(session.as_ref(), project, &directory)
            {
                break;
            }
            if process.exited() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if !responds(session.as_ref(), project, &directory) {
            let logged = std::fs::read_to_string(&log).unwrap_or_default();
            let tail: String = {
                let trimmed = logged.trim();
                let chars: Vec<char> = trimmed.chars().collect();
                chars[chars.len().saturating_sub(600)..].iter().collect()
            };
            if !process.exited() {
                process.terminate();
            }
            return Err(harness_error(
                "PAINEL_INDISPONIVEL",
                format!(
                    "não foi possível iniciar o painel de configuração{}",
                    if tail.is_empty() {
                        " (sem resposta em 10 s)".to_string()
                    } else {
                        format!(": {tail}")
                    }
                ),
                &log.display().to_string(),
                "Rode 'kg config painel' no terminal para ver o erro",
            ));
        }
    }
    let session = session.expect("a responding panel has a session");
    let url = format!("http://127.0.0.1:{}/#t={}", session.port, session.token);
    let opened = browser && open_in_browser(adapters, &url);
    let mut out = json!({
        "url": url,
        "aberto": opened,
        "servidorIniciado": started,
        "porta": session.port,
    });
    if !opened {
        out["aviso"] = "o navegador não foi aberto: abra a URL à mão nesta máquina".into();
    }
    Ok(out)
}

fn open_in_browser(adapters: &Adapters, url: &str) -> bool {
    let env = adapters.env();
    if !env.has_display && env.browser.is_none() {
        return false;
    }
    let program = match &env.browser {
        Some(command) => PathBuf::from(command),
        None => match ["xdg-open", "open"]
            .iter()
            .find_map(|name| env.find_binary(name))
        {
            Some(p) => p,
            None => return false,
        },
    };
    Command::new(program)
        .arg(url)
        .env("PATH", &env.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut child| {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        })
        .is_ok()
}
