//! The local configuration panel (`kg:config`): an HTTP server of its own, loopback only, apart from the read-only API.
//!
//! The API router never writes; the routes that do exist only here. Protections, in the order they are applied:
//!
//! - it listens on a loopback address only (`127.0.0.1`, `localhost`, `::1`);
//! - `Host` must be the server's own (bars DNS rebinding);
//! - every `/api/` route requires the session token, handed over in the URL fragment (which the browser neither sends
//!   nor records on the server) and compared in constant time;
//! - writes also require `Origin` equal to the panel's, no cross-site `Sec-Fetch-Site` and an `application/json` body
//!   of at most 64 KiB;
//! - no response carries CORS headers (a cross-origin page cannot read anything, and `OPTIONS` is refused) and no
//!   body is ever logged.
//!
//! The project directory is the one the process was started for; it never comes from the browser. The page and its
//! script and stylesheet are the ones of `knowledge/viewer/`, embedded in the binary.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use kg_core::KgError;
use kg_engine::harness::adapters::Adapters;
use kg_engine::harness::panel::{self, PanelSession};
use kg_engine::harness::{harness_error, legacy_error};
use serde_json::{Value, json};
use tokio::sync::Notify;

const PAGE: &str = include_str!("../../../knowledge/viewer/config.html");
const SCRIPT: &str = include_str!("../../../knowledge/viewer/config.js");
const STYLE: &str = include_str!("../../../knowledge/viewer/config.css");
const MAX_BODY: usize = 64 * 1024;
/// How much of a refused oversized body is read and discarded so the client sees the answer, not a reset.
const DRAIN_LIMIT: usize = 1024 * 1024;
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// What the panel serves and for whom.
#[derive(Debug, Clone)]
pub struct PanelOptions {
    pub project: String,
    pub directory: PathBuf,
    /// `127.0.0.1`, `localhost` or `::1`; anything else is refused.
    pub host: String,
    /// 0 picks a free port.
    pub port: u16,
    /// A fixed token (tests); by default a fresh random one.
    pub token: Option<String>,
    /// Seconds without requests after which `run` returns.
    pub idle: Duration,
    /// Serve the main web app during first-run bootstrap.
    pub bootstrap_web: Option<PathBuf>,
}

impl PanelOptions {
    pub fn new(project: impl Into<String>, directory: impl Into<PathBuf>) -> Self {
        Self {
            project: project.into(),
            directory: directory.into(),
            host: "127.0.0.1".into(),
            port: 0,
            token: None,
            idle: Duration::from_secs(panel::IDLE_SECONDS),
            bootstrap_web: None,
        }
    }
}

struct PanelState {
    adapters: Arc<Adapters>,
    project: String,
    directory: PathBuf,
    token: String,
    port: u16,
    /// Seconds since `started` of the last request.
    last_request: AtomicU64,
    started: Instant,
    bootstrap_web: Option<PathBuf>,
    bootstrap_done: Arc<Notify>,
    bootstrap_origin: String,
}

impl PanelState {
    fn hosts(&self) -> [String; 3] {
        [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
            format!("[::1]:{}", self.port),
        ]
    }
}

/// A bound, not yet serving panel.
pub struct BoundPanel {
    listener: tokio::net::TcpListener,
    state: Arc<PanelState>,
    idle: Duration,
}

/// Binds the panel. Refuses any address that is not loopback.
pub async fn bind(adapters: Arc<Adapters>, options: PanelOptions) -> Result<BoundPanel, KgError> {
    kg_engine::harness::setup::SetupStore::new(adapters.env().clone()).recover()?;
    let ip = match options.host.as_str() {
        "127.0.0.1" | "localhost" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "::1" => IpAddr::V6(Ipv6Addr::LOCALHOST),
        other => {
            return Err(harness_error(
                "ESCUTA_RECUSADA",
                format!("o painel de configuração não escuta em {other}"),
                "host",
                "Só endereços loopback (127.0.0.1); o visualizador de leitura é outro servidor",
            ));
        }
    };
    let listener = tokio::net::TcpListener::bind(SocketAddr::new(ip, options.port))
        .await
        .map_err(|e| {
            harness_error(
                "PAINEL_INDISPONIVEL",
                format!("não foi possível escutar: {e}"),
                "porta",
                "",
            )
        })?;
    let port = listener
        .local_addr()
        .map_err(|e| harness_error("PAINEL_INDISPONIVEL", e.to_string(), "porta", ""))?
        .port();
    Ok(BoundPanel {
        listener,
        idle: options.idle,
        state: Arc::new(PanelState {
            adapters,
            project: options.project,
            directory: options.directory,
            token: options.token.unwrap_or_else(panel::new_token),
            port,
            last_request: AtomicU64::new(0),
            started: Instant::now(),
            bootstrap_web: options.bootstrap_web,
            bootstrap_done: Arc::new(Notify::new()),
            bootstrap_origin: format!("http://{}", SocketAddr::new(ip, port)),
        }),
    })
}

impl BoundPanel {
    pub fn port(&self) -> u16 {
        self.state.port
    }

    pub fn token(&self) -> &str {
        &self.state.token
    }

    /// The router of the panel (a single handler: every decision, including 404 and 405, is made by it).
    fn router(&self) -> Router {
        Router::new()
            .fallback(handle)
            .with_state(self.state.clone())
    }

    /// Serves until `shutdown` fires or the panel stays idle. When `announce`, the port and token are written to the
    /// private session file for `kg config abrir`, and removed on the way out.
    pub async fn run(self, announce: bool, shutdown: Arc<Notify>) -> std::io::Result<()> {
        let state = self.state.clone();
        if announce {
            panel::write_session(
                &state.adapters,
                &PanelSession {
                    pid: std::process::id(),
                    port: state.port,
                    token: state.token.clone(),
                    project: state.project.clone(),
                    directory: state.directory.display().to_string(),
                },
            )
            .map_err(|e| std::io::Error::other(e.message))?;
        }
        let stop = shutdown.clone();
        let idle = self.idle;
        let watched = state.clone();
        let done = Arc::new(Mutex::new(false));
        let watchdog_done = done.clone();
        // no timer in the runtime features of the workspace: a plain thread watches the idle time
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(idle.min(Duration::from_secs(5)));
                if *watchdog_done.lock().unwrap() {
                    return;
                }
                let last = Duration::from_secs(watched.last_request.load(Ordering::Relaxed));
                if watched.started.elapsed().saturating_sub(last) >= idle {
                    stop.notify_one();
                    return;
                }
            }
        });
        let router = self.router();
        let bootstrap_done = state.bootstrap_done.clone();
        let result = axum::serve(self.listener, router)
            .with_graceful_shutdown(async move {
                tokio::select! {
                    _ = shutdown.notified() => {},
                    _ = bootstrap_done.notified() => {},
                }
            })
            .await;
        *done.lock().unwrap() = true;
        if announce {
            panel::remove_own_session(&state.adapters);
        }
        result
    }
}

// ------------------------------------------------------------------ answering

fn respond(status: StatusCode, body: impl Into<Bytes>, kind: &str, head_only: bool) -> Response {
    let body: Bytes = body.into();
    let length = body.len();
    let mut response = Response::new(if head_only {
        Body::empty()
    } else {
        Body::from(body)
    });
    *response.status_mut() = status;
    let headers = response.headers_mut();
    let set = |headers: &mut HeaderMap, name: &'static str, value: &str| {
        headers.insert(
            header::HeaderName::from_static(name),
            HeaderValue::from_str(value).expect("a static header value"),
        );
    };
    set(headers, "content-type", &format!("{kind}; charset=utf-8"));
    set(headers, "content-length", &length.to_string());
    set(headers, "cache-control", "no-store");
    set(headers, "content-security-policy", CSP);
    set(headers, "x-content-type-options", "nosniff");
    set(headers, "x-frame-options", "DENY");
    set(headers, "referrer-policy", "no-referrer");
    set(headers, "cross-origin-resource-policy", "same-origin");
    response
}

fn json_response(status: StatusCode, body: &Value, head_only: bool) -> Response {
    respond(
        status,
        serde_json::to_vec(body).expect("a Value serializes"),
        "application/json",
        head_only,
    )
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    json_response(status, &json!({"codigo": code, "mensagem": message}), false)
}

fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// Comparison that takes the same time wherever the first difference is.
fn same_secret(given: &str, expected: &str) -> bool {
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (*a.get(i).unwrap_or(&0) ^ *b.get(i).unwrap_or(&0)) as usize;
    }
    diff == 0
}

/// `Some(answer)` when the request is refused.
fn guard(state: &PanelState, request: &Request, write: bool) -> Option<Response> {
    let headers = request.headers();
    let hosts = state.hosts();
    if !header_text(headers, "host").is_some_and(|h| hosts.iter().any(|x| x == h)) {
        return Some(refuse(
            StatusCode::FORBIDDEN,
            "HOST_RECUSADO",
            "cabeçalho Host inesperado",
        ));
    }
    let cookie_token = header_text(headers, "cookie").and_then(|cookies| {
        cookies.split(';').find_map(|part| part.trim().strip_prefix("kg_setup="))
    });
    let cookie_valid = state.bootstrap_web.is_some()
        && cookie_token.is_some_and(|token| same_secret(token, &state.token));
    if request.uri().path().starts_with("/api/")
        && request.uri().path() != "/api/bootstrap"
        && !same_secret(
            header_text(headers, "x-kg-token").unwrap_or(""),
            &state.token,
        )
        && !cookie_valid
    {
        return Some(refuse(
            StatusCode::FORBIDDEN,
            "SESSAO_INVALIDA",
            "sessão local inválida: abra o painel por 'kg config abrir'",
        ));
    }
    if write {
        let origin_ok = header_text(headers, "origin")
            .is_some_and(|o| hosts.iter().any(|h| o == format!("http://{h}")));
        let site_ok = header_text(headers, "sec-fetch-site").is_none_or(|s| s == "same-origin")
            && headers.get_all("sec-fetch-site").iter().count() <= 1;
        if !origin_ok || !site_ok {
            return Some(refuse(
                StatusCode::FORBIDDEN,
                "ORIGEM_RECUSADA",
                "escrita de outra origem recusada",
            ));
        }
        let kind = header_text(headers, "content-type")
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if kind != "application/json" {
            return Some(refuse(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "TIPO_RECUSADO",
                "use application/json",
            ));
        }
    }
    None
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()
}

fn setup_database(state: &PanelState, body: &serde_json::Map<String, Value>) -> Option<(String, Option<String>)> {
    if body.get("manter") == Some(&Value::Bool(true)) {
        let stored = kg_engine::harness::setup::SetupStore::new(state.adapters.env().clone())
            .read().ok().flatten()?;
        return Some((stored.database_url, stored.database_token));
    }
    let url = body.get("url").and_then(Value::as_str).filter(|s| !s.is_empty())?;
    if let Some(kind) = body.get("tipo").and_then(Value::as_str) {
        let valid = match kind {
            "sqlite" => url.starts_with("sqlite:") || url.starts_with("file:"),
            "turso" => ["libsql://", "turso://", "https://"].iter().any(|prefix| url.starts_with(prefix)),
            "postgres" => url.starts_with("postgres://") || url.starts_with("postgresql://"),
            "neon" | "supabase" => (url.starts_with("postgres://") || url.starts_with("postgresql://"))
                && kg_store::postgres_tls_required(url),
            _ => false,
        };
        if !valid { return None; }
    }
    let token = body.get("token").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    Some((url.to_string(), token))
}

fn setup_connection_error(error: kg_store::StoreError) -> Response {
    let message = match error {
        kg_store::StoreError::Connection(message) => message,
        _ => "não foi possível testar a conexão; confira endereço, credenciais, TLS e rede",
    };
    refuse(StatusCode::UNPROCESSABLE_ENTITY, "CONEXAO_FALHOU", message)
}

async fn handle(State(state): State<Arc<PanelState>>, request: Request) -> Response {
    state.last_request.store(
        state.started.elapsed().as_secs(),
        std::sync::atomic::Ordering::Relaxed,
    );
    let method = request.method().clone();
    let head_only = method == Method::HEAD;
    if method != Method::GET && method != Method::HEAD && method != Method::POST {
        // the Host check still applies: a foreign page learns nothing, not even that this is the panel
        return guard(&state, &request, false).unwrap_or_else(|| {
            refuse(
                StatusCode::METHOD_NOT_ALLOWED,
                "METODO_RECUSADO",
                "sem CORS: o painel só atende a própria origem",
            )
        });
    }
    if let Some(refused) = guard(&state, &request, method == Method::POST) {
        return refused;
    }
    let path = request.uri().path().to_string();
    if method == Method::POST {
        return post(state, request, &path).await;
    }
    if path == "/api/bootstrap" && state.bootstrap_web.is_some() {
        return json_response(StatusCode::OK, &json!({"required": true, "origin": state.bootstrap_origin}), head_only);
    }
    if state.bootstrap_web.is_some() && path == "/setup" {
        let mut response = respond(StatusCode::OK, PAGE.as_bytes().to_vec(), "text/html", head_only);
        response.headers_mut().insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN"));
        response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'"));
        return response;
    }
    let page = match path.as_str() {
        "/" if state.bootstrap_web.is_none() => Some((PAGE, "text/html")),
        "/config.js" => Some((SCRIPT, "text/javascript")),
        "/config.css" => Some((STYLE, "text/css")),
        _ => None,
    };
    if let Some((text, kind)) = page {
        return respond(StatusCode::OK, text.as_bytes().to_vec(), kind, head_only);
    }
    if let Some(dir) = &state.bootstrap_web {
        if path == "/" {
            return match tokio::fs::read(dir.join("index.html")).await {
                Ok(bytes) => {
                    let mut response = respond(StatusCode::OK, bytes, "text/html", head_only);
                    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
                        "default-src 'self'; frame-src 'self'; img-src 'self' data: blob:; worker-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'"
                    ));
                    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(
                        &format!("kg_setup={}; HttpOnly; SameSite=Strict; Path=/", state.token)
                    ).expect("valid token"));
                    response
                }
                Err(_) => refuse(StatusCode::SERVICE_UNAVAILABLE, "WEB_AUSENTE", "compile a interface web antes de iniciar"),
            };
        }
        if !path.starts_with("/api/") {
            use tower::ServiceExt;
            let service = tower_http::services::ServeDir::new(dir);
            return service.oneshot(request).await.unwrap().map(Body::new);
        }
    }
    match path.as_str() {
        "/api/ping" => json_response(
            StatusCode::OK,
            &json!({"kg": "config", "projeto": state.project,
                    "diretorio": state.directory.display().to_string()}),
            head_only,
        ),
        "/api/estado" => {
            let refresh = request
                .uri()
                .query()
                .is_some_and(|q| q.split('&').any(|p| p == "atualizar=1"));
            let st = state.clone();
            let result =
                blocking(move || panel::state(&st.adapters, &st.project, &st.directory, refresh))
                    .await;
            match result {
                Some(Ok(value)) => json_response(StatusCode::OK, &value, head_only),
                Some(Err(e)) => {
                    json_response(StatusCode::BAD_REQUEST, &legacy_error(&e), head_only)
                }
                None => refuse(StatusCode::INTERNAL_SERVER_ERROR, "ERRO_INTERNO", "panic"),
            }
        }
        "/api/setup" => {
            let setup = kg_engine::harness::setup::SetupStore::new(state.adapters.env().clone());
            match (setup.read(), state.adapters.config().read()) {
                (Ok(value), Ok(profiles)) => json_response(
                    StatusCode::OK,
                    &json!({
                        "revisao": value.as_ref().map_or(0, |s| s.revision),
                        "revisaoPerfis": profiles.revision,
                        "concluido": value.as_ref().is_some_and(|s| s.complete),
                        "configurado": value.is_some(),
                        "pendentes": value.as_ref().map(|s| &s.pending_harnesses),
                        "arquivo": setup.path().display().to_string(),
                    }),
                    head_only,
                ),
                _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "SETUP_INDISPONIVEL", "não foi possível ler a configuração"),
            }
        }
        _ => refuse(StatusCode::NOT_FOUND, "NAO_ENCONTRADO", "rota inexistente"),
    }
}

async fn post(state: Arc<PanelState>, request: Request, path: &str) -> Response {
    let length = header_text(request.headers(), "content-length")
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(-1);
    if length <= 0 || length as usize > MAX_BODY {
        // read (and drop) a bounded part of what the client sent, so it can read the answer
        let _ = axum::body::to_bytes(request.into_body(), DRAIN_LIMIT).await;
        return refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "CORPO_RECUSADO",
            "corpo ausente ou grande demais",
        );
    }
    let Ok(bytes) = axum::body::to_bytes(request.into_body(), MAX_BODY).await else {
        return refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "CORPO_RECUSADO",
            "corpo ausente ou grande demais",
        );
    };
    let body = match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(map)) => map,
        _ => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "JSON_INVALIDO",
                "corpo JSON inválido",
            );
        }
    };
    if path == "/api/setup/continuar" && state.bootstrap_web.is_some() {
        let setup = kg_engine::harness::setup::SetupStore::new(state.adapters.env().clone());
        return match setup.read() {
            Ok(Some(saved)) if saved.complete => {
                state.bootstrap_done.notify_one();
                json_response(StatusCode::OK, &json!({"concluido": true}), false)
            }
            _ => refuse(StatusCode::CONFLICT, "SETUP_PENDENTE", "conclua a configuração antes de continuar"),
        };
    }
    if path == "/api/setup/testar" {
        let Some((url, token)) = setup_database(&state, &body) else {
            return refuse(StatusCode::BAD_REQUEST, "URL_INVALIDA", "informe uma URL compatível com o tipo de banco");
        };
        let options = kg_store::OpenOptions {
            auth_token: token,
            replica_path: None,
        };
        return match kg_store::test_connection(&url, options).await {
            Ok(()) => json_response(StatusCode::OK, &json!({"conectado": true}), false),
            Err(error) => setup_connection_error(error),
        };
    }
    if path == "/api/setup/validar-perfis" {
        let Some(profiles) = body.get("perfis").and_then(Value::as_object).cloned() else {
            return refuse(StatusCode::BAD_REQUEST, "PERFIS_AUSENTES", "informe os perfis");
        };
        let env = state.adapters.env().clone();
        let directory = state.directory.clone();
        return match blocking(move || {
            kg_engine::harness::setup::SetupStore::new(env).validate_profiles(&profiles, &directory)
        }).await {
            Some(Ok(value)) => json_response(StatusCode::OK, &Value::Object(value), false),
            Some(Err(e)) => json_response(StatusCode::UNPROCESSABLE_ENTITY, &legacy_error(&e), false),
            None => refuse(StatusCode::INTERNAL_SERVER_ERROR, "ERRO_INTERNO", "falha ao validar perfis"),
        };
    }
    if path == "/api/setup/finalizar" {
        let env = state.adapters.env().clone();
        let directory = state.directory.clone();
        let adapters = state.adapters.clone();
        return match blocking(move || {
            kg_engine::harness::setup::SetupStore::new(env).finish(&adapters, &directory)
        }).await {
            Some(Ok(())) => json_response(StatusCode::OK, &json!({"concluido": true}), false),
            Some(Err(e)) => json_response(StatusCode::UNPROCESSABLE_ENTITY, &legacy_error(&e), false),
            None => refuse(StatusCode::INTERNAL_SERVER_ERROR, "ERRO_INTERNO", "falha ao finalizar configuração"),
        };
    }
    if path == "/api/setup/concluir" {
        let Some((url, token)) = setup_database(&state, &body) else {
            return refuse(StatusCode::BAD_REQUEST, "URL_INVALIDA", "informe uma URL compatível com o tipo de banco");
        };
        let Some(revision) = body.get("revisao").and_then(Value::as_u64) else {
            return refuse(StatusCode::BAD_REQUEST, "REVISAO_AUSENTE", "recarregue a configuração");
        };
        let Some(profile_revision) = body.get("revisaoPerfis").and_then(Value::as_i64) else {
            return refuse(StatusCode::BAD_REQUEST, "REVISAO_AUSENTE", "recarregue os perfis");
        };
        let Some(profiles) = body.get("perfis").and_then(Value::as_object).cloned() else {
            return refuse(StatusCode::BAD_REQUEST, "PERFIS_AUSENTES", "informe os perfis");
        };
        let options = kg_store::OpenOptions { auth_token: token.clone(), replica_path: None };
        if let Err(error) = kg_store::test_connection(&url, options).await {
            return setup_connection_error(error);
        }
        let setup = kg_engine::harness::setup::Setup {
            revision, complete: false, database_url: url, database_token: token, pending_harnesses: Vec::new(), active_database: None,
        };
        let env = state.adapters.env().clone();
        let directory = state.directory.clone();
        return match blocking(move || {
            kg_engine::harness::setup::SetupStore::new(env)
                .commit(revision, profile_revision, setup, &profiles, &directory)
        }).await {
            Some(Ok(())) => json_response(StatusCode::OK, &json!({"salvo": true, "reinicie": true}), false),
            Some(Err(e)) if e.code == "CONFIG_CONFLITANTE" => json_response(StatusCode::CONFLICT, &legacy_error(&e), false),
            Some(Err(e)) => json_response(StatusCode::UNPROCESSABLE_ENTITY, &legacy_error(&e), false),
            None => refuse(StatusCode::INTERNAL_SERVER_ERROR, "ERRO_INTERNO", "falha ao salvar configuração"),
        };
    }
    let name = path.strip_prefix("/api/").unwrap_or(path).to_string();
    let result = blocking(move || {
        panel::action(
            &state.adapters,
            &name,
            &body,
            &state.project,
            &state.directory,
        )
    })
    .await;
    match result {
        Some(Ok(Some(value))) => json_response(StatusCode::OK, &value, false),
        Some(Ok(None)) => refuse(StatusCode::NOT_FOUND, "NAO_ENCONTRADO", "rota inexistente"),
        Some(Err(e)) => {
            let status = if matches!(
                e.code.as_str(),
                "CONFIG_CONFLITANTE" | "PLANO_DESATUALIZADO"
            ) {
                StatusCode::CONFLICT
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            json_response(status, &legacy_error(&e), false)
        }
        // the panel does not fall over, nor leak internals
        None => refuse(StatusCode::INTERNAL_SERVER_ERROR, "ERRO_INTERNO", "panic"),
    }
}

/// Binds, announces the session and serves until idle (the CLI's `kg config panel`).
pub async fn serve(adapters: Arc<Adapters>, options: PanelOptions) -> Result<(), KgError> {
    let bound = bind(adapters, options).await?;
    bound
        .run(true, Arc::new(Notify::new()))
        .await
        .map_err(|e| harness_error("PAINEL_INDISPONIVEL", e.to_string(), "", ""))
}

#[cfg(test)]
mod setup_tests {
    use super::*;
    use axum::http::Request;
    use kg_engine::harness::{HarnessEnv, texts::Texts};
    use tower::ServiceExt;

    #[tokio::test]
    async fn bootstrap_web_requires_cookie_and_same_origin() {
        let dir = std::env::temp_dir().join(format!("kg-bootstrap-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html>app</html>").unwrap();
        let adapters = Arc::new(Adapters::new(HarnessEnv::isolated(&dir), Texts::bundled()));
        let mut options = PanelOptions::new("test", &dir);
        options.token = Some("bootstrap-token".into());
        options.bootstrap_web = Some(dir.clone());
        let bound = bind(adapters, options).await.unwrap();
        let host = format!("127.0.0.1:{}", bound.port());
        let app = bound.router();
        let response = app.clone().oneshot(Request::builder().uri("/").header("host", &host)
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers()["set-cookie"].to_str().unwrap().contains("HttpOnly"));
        let denied = app.clone().oneshot(Request::builder().uri("/api/setup").header("host", &host)
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        let allowed = app.clone().oneshot(Request::builder().uri("/api/setup").header("host", &host)
            .header("cookie", "kg_setup=bootstrap-token").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(allowed.status(), StatusCode::OK);
        let body = axum::body::to_bytes(allowed.into_body(), MAX_BODY).await.unwrap();
        let snapshot: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(snapshot["revisaoPerfis"], 0);
        let denied = app.oneshot(Request::builder().method("POST").uri("/api/setup/continuar")
            .header("host", &host).header("cookie", "kg_setup=bootstrap-token")
            .header("origin", "https://attacker.example").header("content-type", "application/json")
            .body(Body::from("{}")).unwrap()).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn setup_requires_token_and_same_origin() {
        let dir = std::env::temp_dir().join(format!("kg-panel-setup-{}", std::process::id()));
        let adapters = Arc::new(Adapters::new(HarnessEnv::isolated(&dir), Texts::bundled()));
        let mut options = PanelOptions::new("test", &dir);
        options.token = Some("test-token".into());
        let bound = bind(adapters, options).await.unwrap();
        let host = format!("127.0.0.1:{}", bound.port());
        let app = bound.router();

        let denied = app.clone().oneshot(Request::builder().uri("/api/setup")
            .header("host", &host).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);

        let denied = app.clone().oneshot(Request::builder().method("POST").uri("/api/setup/testar")
            .header("host", &host).header("x-kg-token", "test-token")
            .header("origin", "https://attacker.example").header("content-type", "application/json")
            .body(Body::from(r#"{"url":"sqlite::memory:"}"#)).unwrap()).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);

        let allowed = app.clone().oneshot(Request::builder().uri("/api/setup")
            .header("host", &host).header("x-kg-token", "test-token")
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(allowed.status(), StatusCode::OK);

        let body = r#"{"url":"postgres://u:secret-password@localhost/db?sslmode=bad"}"#;
        let response = app.clone().oneshot(Request::builder().method("POST").uri("/api/setup/testar")
            .header("host", &host).header("x-kg-token", "test-token")
            .header("origin", format!("http://{host}")).header("content-type", "application/json")
            .header("content-length", body.len())
            .body(Body::from(body)).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("secret-password"));

        let body = r#"{"url":"sqlite::memory:","revisao":0,"revisaoPerfis":0,"perfis":{}}"#;
        let request = || Request::builder().method("POST").uri("/api/setup/concluir")
            .header("host", &host).header("x-kg-token", "test-token")
            .header("origin", format!("http://{host}")).header("content-type", "application/json")
            .header("content-length", body.len()).body(Body::from(body)).unwrap();
        let response = app.clone().oneshot(request()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let stale = app.oneshot(request()).await.unwrap();
        assert_eq!(stale.status(), StatusCode::CONFLICT);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
