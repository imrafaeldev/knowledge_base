//! Tests of the configuration panel over real sockets: ports of `PainelTest` and `AbrirTest` of
//! `tests/test_kg_harness.py`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kg_engine::harness::adapters::Adapters;
use kg_engine::harness::panel::{self, LaunchRequest, PanelProcess};
use kg_engine::harness::texts::Texts;
use kg_engine::harness::{HarnessEnv, ROLES};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Notify;

use super::{PanelOptions, bind, serve};

struct Fixture {
    _tmp: TempDir,
    project_dir: PathBuf,
    adapters: Arc<Adapters>,
    port: u16,
    token: String,
    stop: Arc<Notify>,
}

impl Fixture {
    async fn start() -> Self {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = root.join("home");
        let project_dir = root.join("projeto-cliente");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&project_dir).unwrap();
        let mut env = HarnessEnv::isolated(&home);
        env.path = "/nonexistent".into();
        let adapters = Arc::new(Adapters::new(env, Texts::bundled()));
        let bound = bind(
            adapters.clone(),
            PanelOptions::new("teste", project_dir.clone()),
        )
        .await
        .unwrap();
        let (port, token) = (bound.port(), bound.token().to_string());
        let stop = Arc::new(Notify::new());
        tokio::spawn(bound.run(false, stop.clone()));
        Self {
            _tmp: tmp,
            project_dir,
            adapters,
            port,
            token,
            stop,
        }
    }

    fn config_file(&self) -> PathBuf {
        self.adapters.config().path()
    }

    /// Request with the defaults of a well-behaved page; `tweak` replaces or removes headers (None removes).
    async fn ask(
        &self,
        method: &str,
        path: &str,
        body: Option<Vec<u8>>,
        tweak: &[(&str, Option<String>)],
    ) -> (u16, HashMap<String, String>, String) {
        let mut headers: Vec<(String, String)> = vec![
            ("host".into(), format!("127.0.0.1:{}", self.port)),
            ("x-kg-token".into(), self.token.clone()),
        ];
        if method == "POST" {
            headers.push(("content-type".into(), "application/json".into()));
            headers.push(("origin".into(), format!("http://127.0.0.1:{}", self.port)));
        }
        for (name, value) in tweak {
            headers.retain(|(n, _)| n != name);
            if let Some(v) = value {
                headers.push((name.to_string(), v.clone()));
            }
        }
        raw(self.port, method, path, &headers, body).await
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let (status, _, text) = self
            .ask("POST", path, Some(body.to_string().into_bytes()), &[])
            .await;
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    fn profile(&self) -> Value {
        Value::Object(
            ROLES
                .iter()
                .map(|r| {
                    (
                        r.to_string(),
                        json!({"provedor": "anthropic", "modelo": "sonnet", "esforco": "medium"}),
                    )
                })
                .collect(),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.notify_one();
    }
}

async fn raw(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: Option<Vec<u8>>,
) -> (u16, HashMap<String, String>, String) {
    let mut request = format!("{method} {path} HTTP/1.1\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(b) = &body {
        request.push_str(&format!("content-length: {}\r\n", b.len()));
    }
    request.push_str("connection: close\r\n\r\n");
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let mut bytes = request.into_bytes();
    bytes.extend(body.unwrap_or_default());
    // the server may answer and close before reading a refused body: a failed write is not a failed test
    let _ = stream.write_all(&bytes).await;
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer).await;
    let text = String::from_utf8_lossy(&answer).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no HTTP answer: {text:?}"));
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect();
    (status, headers, body.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_flow_through_the_panel() {
    let fx = Fixture::start().await;
    let (status, _, text) = fx.ask("GET", "/api/estado", None, &[]).await;
    assert_eq!(status, 200);
    let state: Value = serde_json::from_str(&text).unwrap();
    let names: std::collections::BTreeSet<_> = state["harnesses"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        names,
        ["claude", "codex", "opencode"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    );
    let (status, saved) = fx
        .post(
            "/api/salvar",
            json!({"harness": "claude", "revisao": 0, "papeis": fx.profile()}),
        )
        .await;
    assert_eq!((status, saved["revisao"].clone()), (200, json!(1)));
    let (_, preview) = fx
        .post(
            "/api/preview",
            json!({"harness": "claude", "escopo": "projeto"}),
        )
        .await;
    let plan = preview["plano"].clone();
    let (status, error) = fx
        .post(
            "/api/aplicar",
            json!({"harness": "claude", "escopo": "projeto"}),
        )
        .await;
    assert_eq!(
        (status, error["codigo"].clone()),
        (422, json!("PLANO_AUSENTE"))
    );
    let (status, _) = fx
        .post(
            "/api/aplicar",
            json!({"harness": "claude", "escopo": "projeto", "plano": plan}),
        )
        .await;
    assert_eq!(status, 200);
    assert!(
        fx.project_dir
            .join(".claude/agents/kg-simples.md")
            .is_file()
    );
    let (status, _) = fx
        .post(
            "/api/reverter",
            json!({"harness": "claude", "escopo": "projeto"}),
        )
        .await;
    assert_eq!(status, 200);
    // stale revision and stale plan are conflicts (409)
    let (status, error) = fx
        .post(
            "/api/salvar",
            json!({"harness": "claude", "revisao": 0, "papeis": fx.profile()}),
        )
        .await;
    assert_eq!(
        (status, error["codigo"].clone()),
        (409, json!("CONFIG_CONFLITANTE"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_invalid_combination_is_not_written() {
    let fx = Fixture::start().await;
    let (status, error) = fx
        .post(
            "/api/salvar",
            json!({"harness": "claude", "revisao": 0,
                   "papeis": {"medio": {"provedor": "anthropic", "modelo": "haiku", "esforco": "ultra"}}}),
        )
        .await;
    assert_eq!(
        (status, error["codigo"].clone()),
        (422, json!("ESFORCO_NAO_SUPORTADO"))
    );
    assert!(!fx.config_file().exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn foreign_origin_token_host_and_type_are_refused_without_mutation() {
    let fx = Fixture::start().await;
    let body = json!({"harness": "claude", "revisao": 0, "papeis": fx.profile()})
        .to_string()
        .into_bytes();
    type Tweak<'a> = Vec<(&'a str, Option<String>)>;
    let cases: Vec<(&str, Tweak)> = vec![
        (
            "external origin",
            vec![("origin", Some("http://mal.example".into()))],
        ),
        ("no origin", vec![("origin", None)]),
        ("null origin", vec![("origin", Some("null".into()))]),
        ("no token", vec![("x-kg-token", None)]),
        ("wrong token", vec![("x-kg-token", Some("errado".into()))]),
        ("foreign host", vec![("host", Some("mal.example".into()))]),
        (
            "lan host",
            vec![("host", Some(format!("192.168.0.10:{}", fx.port)))],
        ),
        (
            "cross-site",
            vec![("sec-fetch-site", Some("cross-site".into()))],
        ),
        (
            "plain text",
            vec![("content-type", Some("text/plain".into()))],
        ),
    ];
    for (label, tweak) in cases {
        let (status, headers, _) = fx
            .ask("POST", "/api/salvar", Some(body.clone()), &tweak)
            .await;
        assert!(status == 403 || status == 415, "{label}: {status}");
        assert!(
            !headers.contains_key("access-control-allow-origin"),
            "{label}"
        );
    }
    // the right host with a different spelling of the same loopback is accepted
    let (status, _, _) = fx
        .ask(
            "GET",
            "/api/ping",
            None,
            &[("host", Some(format!("localhost:{}", fx.port)))],
        )
        .await;
    assert_eq!(status, 200);
    let (status, headers, _) = fx.ask("OPTIONS", "/api/salvar", None, &[]).await;
    assert_eq!(status, 405);
    assert!(!headers.contains_key("access-control-allow-origin"));
    assert_eq!(
        fx.ask("GET", "/api/estado", None, &[("x-kg-token", None)])
            .await
            .0,
        403
    );
    assert_eq!(
        fx.ask(
            "GET",
            "/",
            None,
            &[("x-kg-token", None), ("host", Some("mal.example".into()))]
        )
        .await
        .0,
        403
    );
    // OPTIONS from a foreign host does not even say it is the panel
    assert_eq!(
        fx.ask(
            "OPTIONS",
            "/",
            None,
            &[("host", Some("mal.example".into()))]
        )
        .await
        .0,
        403
    );
    assert!(!fx.config_file().exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_bodies_static_routes_and_headers() {
    let fx = Fixture::start().await;
    let bad = |b: &[u8]| Some(b.to_vec());
    assert_eq!(fx.ask("POST", "/api/salvar", bad(b"{"), &[]).await.0, 400);
    assert_eq!(fx.ask("POST", "/api/salvar", bad(b"[1]"), &[]).await.0, 400);
    assert_eq!(
        fx.ask("POST", "/api/salvar", Some(vec![b' '; 70_000]), &[])
            .await
            .0,
        413
    );
    assert_eq!(fx.ask("POST", "/api/salvar", None, &[]).await.0, 413);
    assert_eq!(fx.post("/api/nada", json!({})).await.0, 404);
    let (status, headers, page) = fx.ask("GET", "/", None, &[("x-kg-token", None)]).await;
    assert_eq!(status, 200);
    assert!(page.contains("Modelos por harness"));
    assert!(headers["content-security-policy"].contains("frame-ancestors 'none'"));
    assert_eq!(headers["x-frame-options"], "DENY");
    assert_eq!(headers["cache-control"], "no-store");
    assert!(!headers.keys().any(|k| k.starts_with("access-control")));
    let (status, headers, script) = fx.ask("GET", "/config.js", None, &[]).await;
    assert_eq!(status, 200);
    assert!(headers["content-type"].starts_with("text/javascript"));
    assert!(script.contains("kg:config"));
    assert_eq!(fx.ask("GET", "/config.css", None, &[]).await.0, 200);
    for route in [
        "/../scripts/kg.py",
        "/app.js",
        "/graph.json",
        "/api/../config.html",
        "/config.html",
    ] {
        assert_eq!(fx.ask("GET", route, None, &[]).await.0, 404, "{route}");
    }
    // HEAD answers like GET without a body
    let (status, headers, body) = fx.ask("HEAD", "/", None, &[("x-kg-token", None)]).await;
    assert_eq!((status, body.as_str()), (200, ""));
    assert!(headers["content-length"].parse::<usize>().unwrap() > 100);
}

#[tokio::test]
async fn wide_listening_is_refused() {
    let tmp = TempDir::new().unwrap();
    let adapters = Arc::new(Adapters::new(
        HarnessEnv::isolated(tmp.path()),
        Texts::bundled(),
    ));
    for host in ["0.0.0.0", "192.168.0.2", "::", "example.com"] {
        let mut options = PanelOptions::new("teste", tmp.path());
        options.host = host.into();
        let e = bind(adapters.clone(), options).await.err().unwrap();
        assert_eq!(e.code, "ESCUTA_RECUSADA", "{host}");
    }
}

// ------------------------------------------------------------------ opening

/// A panel that runs inside the test process, standing in for the detached `kg config panel`.
struct InProcess {
    stop: Arc<Notify>,
    exited: bool,
}

impl PanelProcess for InProcess {
    fn pid(&self) -> u32 {
        std::process::id()
    }

    fn exited(&mut self) -> bool {
        self.exited
    }

    fn terminate(&mut self) {
        self.stop.notify_one();
    }
}

fn adapters_in(root: &std::path::Path) -> Arc<Adapters> {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut env = HarnessEnv::isolated(&home);
    env.path = "/nonexistent".into();
    Arc::new(Adapters::new(env, Texts::bundled()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn open_starts_reuses_and_returns_the_url() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let project_dir = root.join("projeto");
    std::fs::create_dir_all(&project_dir).unwrap();
    let adapters = adapters_in(&root);
    let stop = Arc::new(Notify::new());
    let launcher = {
        let (adapters, stop) = (adapters.clone(), stop.clone());
        move |request: &LaunchRequest| -> Result<Box<dyn PanelProcess>, kg_core::KgError> {
            let options = PanelOptions::new(request.project.clone(), request.directory.clone());
            let (adapters, stop) = (adapters.clone(), stop.clone());
            let handle = tokio::runtime::Handle::current();
            handle.spawn(async move {
                let bound = bind(adapters, options).await.unwrap();
                let _ = bound.run(true, stop).await;
            });
            Ok(Box::new(InProcess {
                stop: Arc::new(Notify::new()),
                exited: false,
            }))
        }
    };
    let a2 = adapters.clone();
    let dir = project_dir.clone();
    let first = tokio::task::spawn_blocking(move || {
        panel::open(&a2, "teste", &dir, false, &launcher).map(|v| (v, launcher))
    })
    .await
    .unwrap()
    .unwrap();
    let (opened, launcher) = first;
    assert_eq!(opened["servidorIniciado"], true);
    assert_eq!(opened["aberto"], false);
    let url = opened["url"].as_str().unwrap();
    assert!(
        url.starts_with("http://127.0.0.1:") && url.contains("/#t="),
        "{url}"
    );
    assert!(url.rsplit("#t=").next().unwrap().len() >= 30);
    assert!(opened["aviso"].as_str().unwrap().contains("abra a URL"));
    let (a3, dir) = (adapters.clone(), project_dir.clone());
    let again =
        tokio::task::spawn_blocking(move || panel::open(&a3, "teste", &dir, false, &launcher))
            .await
            .unwrap()
            .unwrap();
    assert_eq!(again["porta"], opened["porta"]);
    assert_eq!(again["servidorIniciado"], false);
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(panel::session_path(&adapters))
            .unwrap()
            .permissions()
            .mode()
    };
    assert_eq!(mode & 0o777, 0o600);
    stop.notify_one();
    // the announcement goes away with the server
    for _ in 0..100 {
        if panel::read_session(&adapters).is_none() {
            break;
        }
        tokio::task::yield_now().await;
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(panel::read_session(&adapters).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_does_not_start_is_diagnosed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let adapters = adapters_in(&root);
    let launcher = |request: &LaunchRequest| -> Result<Box<dyn PanelProcess>, kg_core::KgError> {
        std::fs::write(&request.log, "kg: nao-existe.py: arquivo inexistente\n").unwrap();
        Ok(Box::new(InProcess {
            stop: Arc::new(Notify::new()),
            exited: true,
        }))
    };
    let dir = root.clone();
    let e = tokio::task::spawn_blocking(move || {
        panel::open(&adapters, "teste", &dir, false, &launcher)
    })
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(e.code, "PAINEL_INDISPONIVEL");
    assert!(e.message.contains("nao-existe.py"), "{}", e.message);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn serve_announces_and_cleans_up() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let adapters = adapters_in(&root);
    let mut options = PanelOptions::new("teste", root.clone());
    options.idle = Duration::from_millis(300);
    let task = tokio::spawn(serve(adapters.clone(), options));
    // stops by itself after the idle time
    let result = task.await.unwrap();
    assert!(result.is_ok());
    assert!(panel::read_session(&adapters).is_none());
    let _ = &adapters;
    let _ = &root;
}
