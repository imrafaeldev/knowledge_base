//! MCP server for agents. Tool names and payloads are English; every tool except `kg_projects`
//! takes an optional `project` (default: `KG_PROJECT`, else the project whose root contains the
//! working directory, else the working directory's name).

use std::path::{Path, PathBuf};

use kg_core::KgError;
use kg_engine::{Kg, WriteMeta};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

mod compat;
mod prompts;
mod resources;
mod tools;

pub const PROTOCOL_VERSION: &str = "2025-06-18";
/// Protocol versions the server answers with; an unknown request gets the first one.
pub const PROTOCOL_VERSIONS: [&str; 3] = [PROTOCOL_VERSION, "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "kg é o grafo de conhecimento deste workspace. Antes de explorar código, use kg_context \
(e kg_search/kg_neighbors para aprofundar); confirme na fonte o que vier em 'attention' (vencido ou suspeito). \
Ao terminar, registre o que aprendeu com kg_record (um lote atômico) ou com kg_add_node e kg_link; se a sessão \
não deixou nada que valha registro, chame kg_nothing_to_record. Para explicar algo visualmente, crie um canvas \
com canvas_create (DSL JSON, nunca HTML) ligado aos nós do grafo em 'nodes'; corrija os erros pelo 'code', \
'path' e 'hint' que a resposta traz. Atualize com canvas_update enviando a revisão atual ('revision'). \
canvas_open devolve a URL do canvas no visualizador local. Há vários projetos (kg_projects lista): sem \
'project', vale o do diretório da sessão; passe 'project' em qualquer ferramenta para ler ou gravar em outro.";

/// The environment a server honors, read once ([`Env::from_process`]) so that nothing below
/// depends on process-wide state and tests can run with any environment.
#[derive(Clone, Debug, Default)]
pub struct Env {
    /// `KG_AGENT`: who writes when the call does not say.
    pub agent: Option<String>,
    /// `KG_SESSION`: the agent session id when the call does not say.
    pub session: Option<String>,
    /// `KG_PROJECT`: the project served when the call does not name one.
    pub project: Option<String>,
    /// `KG_APP_URL`: where the kg app is served (default the local server).
    pub app_url: Option<String>,
}

impl Env {
    pub fn from_process() -> Self {
        Self {
            agent: env("KG_AGENT"),
            session: env("KG_SESSION"),
            project: env("KG_PROJECT"),
            app_url: env("KG_APP_URL"),
        }
    }
}

pub struct Server {
    kg: Kg,
    cwd: PathBuf,
    env: Env,
    hub: std::sync::Arc<resources::Hub>,
}

pub(crate) fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    let mut props = properties.as_object().cloned().unwrap_or_default();
    if name != "kg_projects" {
        props.insert("project".into(), json!({"type": "string", "description": "project name (default: the one of the working directory)"}));
    }
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": props, "required": required, "additionalProperties": false}
    })
}

pub(crate) fn write_props(mut extra: Value) -> Value {
    let o = extra.as_object_mut().expect("object");
    o.insert(
        "by".into(),
        json!({"type": "string", "description": "who writes (default: $KG_AGENT)"}),
    );
    o.insert(
        "session".into(),
        json!({"type": "string", "description": "agent session id (default: $KG_SESSION)"}),
    );
    o.insert("task".into(), json!({"type": "string", "description": "task the knowledge belongs to (tags items task-<id>)"}));
    o.insert("secretConfirmed".into(), json!({"type": "boolean", "description": "only after the client explicitly confirms this specific secret for this write"}));
    extra
}

/// The shaping options of an economical read.
pub(crate) fn economy_props() -> Value {
    json!({
        "fields": {"type": "array", "items": {"type": "string"}, "description": "só esses campos de topo, mais id e etag (os inexistentes voltam em ignoredFields)"},
        "format": {"type": "string", "enum": ["full", "compact"], "description": "compact omite history e impressions; cycle vira {status, level, validatedAt}"},
        "maxChars": {"type": "integer", "description": "corta details e textos de blocos acima de N caracteres (com truncated e originalSize)"}
    })
}

/// Conditional read: `ifNoneMatch` with the etag already read.
pub(crate) fn conditional_props() -> Value {
    json!({"ifNoneMatch": {"type": "string", "description": "etag já lido: se nada mudou, devolve só {unchanged: true, etag}"}})
}

/// Pages: `limit` and the `cursor` of the previous page.
pub(crate) fn page_props() -> Value {
    json!({
        "limit": {"type": "integer", "description": "tamanho da página (a resposta traz nextCursor quando há mais)"},
        "cursor": {"type": "string", "description": "nextCursor da página anterior; recusado se o projeto foi escrito depois (CURSOR_STALE)"}
    })
}

/// Merges `extra` (an object) into `base` (an object).
pub(crate) fn merge(mut base: Value, extra: Value) -> Value {
    if let (Some(b), Value::Object(e)) = (base.as_object_mut(), extra) {
        b.extend(e);
    }
    base
}

/// Every tool the server lists, gathered from the areas in `tools/`.
pub fn tools() -> Vec<Value> {
    tools::all()
}

pub(crate) fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>, KgError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| KgError::invalid(format!("{key}: {e}")).at(key)),
    }
}

pub(crate) fn required<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, KgError> {
    arg(args, key)?.ok_or_else(|| KgError::invalid(format!("'{key}' is required")).at(key))
}

/// A list of texts given as one text or as an array (absent: empty).
pub(crate) fn strings(args: &Value, key: &str) -> Result<Vec<String>, KgError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(v)) => Ok(vec![v.clone()]),
        Some(Value::Array(values)) => values
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| KgError::invalid("expected a list of texts").at(key))
            })
            .collect(),
        _ => Err(KgError::invalid("expected a text or a list of texts").at(key)),
    }
}

/// The args object minus the transport keys, deserialized as `T`.
pub(crate) fn body<T: DeserializeOwned>(args: &Value) -> Result<T, KgError> {
    let mut o = args.as_object().cloned().unwrap_or_default();
    for k in ["project", "by", "session", "task"] {
        o.remove(k);
    }
    serde_json::from_value(Value::Object(o)).map_err(|e| KgError::invalid(e.to_string()))
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|s| !s.is_empty())
}

impl Server {
    /// A server honoring the process environment (`KG_AGENT`, `KG_SESSION`, `KG_PROJECT`, `KG_APP_URL`).
    pub fn new(kg: Kg, cwd: PathBuf) -> Self {
        Self::with_env(kg, cwd, Env::from_process())
    }

    pub fn with_env(kg: Kg, cwd: PathBuf, env: Env) -> Self {
        Self {
            kg,
            cwd,
            env,
            hub: resources::Hub::new(),
        }
    }

    /// How often subscriptions look for changes made by other processes (default 1 s).
    pub fn with_poll_interval(self, every: std::time::Duration) -> Self {
        self.hub.set_poll(every);
        self
    }

    /// The queue of server-initiated notifications (`resources/updated`, `list_changed`). Each
    /// call replaces the previous receiver; `run_stdio` uses the same queue as its replies.
    pub fn notifications(&self) -> mpsc::UnboundedReceiver<Value> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.hub.set_sink(Some(tx));
        rx
    }

    /// Where the kg app is served (`KG_APP_URL`, else the local server).
    pub(crate) fn app_base(&self) -> String {
        self.env
            .app_url
            .as_deref()
            .unwrap_or(kg_engine::viewer::DEFAULT_BASE)
            .trim_end_matches('/')
            .to_string()
    }

    /// Where the kg app shows a canvas.
    pub(crate) fn canvas_url(&self, project: &str, id: &str) -> String {
        kg_engine::viewer::canvas_url(&self.app_base(), project, id, None, false)
    }

    async fn project(&self, args: &Value) -> Result<String, KgError> {
        if let Some(p) = arg::<String>(args, "project")? {
            self.kg.project(&p).await?;
            return Ok(p);
        }
        if let Some(p) = &self.env.project {
            return Ok(p.clone());
        }
        let cwd = self.cwd.canonicalize().unwrap_or_else(|_| self.cwd.clone());
        let mut best: Option<(usize, String)> = None;
        for p in self.kg.projects().await? {
            let Some(root) = p.root.as_deref().map(Path::new) else {
                continue;
            };
            let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
            if cwd.starts_with(&root) {
                let depth = root.components().count();
                if best.as_ref().is_none_or(|(d, _)| depth > *d) {
                    best = Some((depth, p.name));
                }
            }
        }
        if let Some((_, name)) = best {
            return Ok(name);
        }
        Ok(cwd
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default())
    }

    pub(crate) fn meta(&self, args: &Value) -> Result<WriteMeta, KgError> {
        let by = arg::<String>(args, "by")?.or_else(|| self.env.agent.clone());
        if by.is_none() {
            return Err(KgError::new("AUTHOR_MISSING", "who writes is unknown")
                .at("by")
                .hint("pass 'by' or set KG_AGENT on the server"));
        }
        Ok(WriteMeta {
            by,
            session: arg::<String>(args, "session")?.or_else(|| self.env.session.clone()),
            task: arg(args, "task")?,
            note: arg(args, "note")?,
            secret_confirmed: arg(args, "secretConfirmed")?.unwrap_or(false),
        })
    }

    /// Runs one tool; `Ok` is the JSON result, `Err` a JSON error payload.
    pub async fn call(&self, name: &str, args: &Value) -> Result<Value, Value> {
        // nomes e argumentos em português (do servidor em Python) valem como apelidos
        let name = compat::tool_name(name);
        let args = &compat::translate_args(name, args);
        let to_value = |r: Result<Value, KgError>| r.map_err(|e| json!({"error": e}));
        // `kg_projects` is the only tool without a project
        let project = if name == "kg_projects" {
            String::new()
        } else {
            match self.project(args).await {
                Ok(p) => p,
                Err(e) => return Err(json!({"error": e})),
            }
        };
        let r = match tools::dispatch(self, &project, name, args).await {
            Some(r) => r,
            None => Err(KgError::not_found(format!("unknown tool: {name}"))),
        };
        match r {
            Ok(v) if v.get("errors").is_some() => Err(v),
            other => to_value(other),
        }
    }

    /// `kg_projects`: every project with its counts, and the default of this session (what
    /// applies when a tool gets no `project`).
    pub(crate) async fn projects_overview(&self) -> Result<Value, KgError> {
        let default = self.default_project().await?;
        let store = self.kg.store();
        let mut projects = Vec::new();
        let mut default_exists = false;
        for p in self.kg.projects().await? {
            default_exists |= p.name == default;
            let (graph, _) = self.kg.graph(&p.name).await?;
            let count = |docs: &[kg_store::DocumentMeta], f: &dyn Fn(&str) -> bool| {
                docs.iter().filter(|d| f(&d.id)).count()
            };
            let docs = |kind: &'static str| {
                let name = p.name.clone();
                async move {
                    store
                        .list_documents(&name, Some(kind))
                        .await
                        .map_err(kg_engine::store_error)
                }
            };
            let canvases = docs(kg_engine::extra::CANVAS_KIND).await?;
            let changes = docs(kg_engine::extra::CHANGE_KIND).await?;
            let specs = docs(kg_engine::extra::SPEC_KIND).await?;
            let mut entry = json!(p);
            entry["nodes"] = json!(graph.nodes.len());
            entry["edges"] = json!(graph.edges.len());
            entry["canvases"] = json!(count(&canvases, &|id| id
                .strip_prefix("canvas/")
                .and_then(|r| r.strip_suffix(".json"))
                .is_some_and(|n| !n.contains('/') && !n.starts_with('.'))));
            entry["changes"] = json!(count(&changes, &|id| id
                .strip_prefix("changes/")
                .and_then(|r| r.strip_suffix("/change.toon"))
                .is_some_and(|n| !n.contains('/'))));
            entry["specs"] = json!(count(&specs, &|id| id
                .strip_prefix("specs/")
                .and_then(|r| r.strip_suffix(".toon"))
                .is_some_and(|n| !n.starts_with('.'))));
            projects.push(entry);
        }
        Ok(json!({"default": default, "defaultExists": default_exists, "projects": projects}))
    }

    /// The project of a request that carries none: the session's default.
    async fn default_project(&self) -> Result<String, KgError> {
        self.project(&json!({})).await
    }

    /// resources/* and prompts/*: `Err` is `(code, message, data)` of a JSON-RPC error.
    async fn resources_and_prompts(
        &self,
        method: &str,
        params: &Value,
    ) -> Result<Value, (i64, String, Option<Value>)> {
        let fail = |e: KgError| (-32602, e.message.clone(), serde_json::to_value(&e).ok());
        let text = |key: &str| params.get(key).and_then(Value::as_str);
        // a URI names its project; one that does not exist falls back to the default so that the
        // error says what the default is
        let uri_project = async |uri: Option<&str>| -> Result<String, KgError> {
            if let Some(p) = uri.and_then(resources::project_of)
                && self.kg.project(p).await.is_ok()
            {
                return Ok(p.to_string());
            }
            self.default_project().await
        };
        match method {
            "resources/list" => {
                let project = self.default_project().await.map_err(fail)?;
                resources::list(&self.kg, &project, text("cursor"))
                    .await
                    .map_err(fail)
            }
            "resources/templates/list" => Ok(resources::templates(
                &self.default_project().await.map_err(fail)?,
            )),
            "resources/read" | "resources/subscribe" => {
                let uri = text("uri").ok_or_else(|| {
                    fail(
                        KgError::invalid("give the 'uri' of the resource (see resources/list)")
                            .at("uri"),
                    )
                })?;
                let default = uri_project(Some(uri)).await.map_err(fail)?;
                let parsed = resources::parse(uri).map_err(fail)?;
                if parsed.project != default {
                    return Err(fail(KgError::not_found(format!(
                        "project of the URI does not exist: {uri:?} (the default is {default:?}; see kg_projects)"
                    )).at("uri")));
                }
                if method == "resources/read" {
                    let (mime, body) = resources::read(&self.kg, &parsed).await.map_err(fail)?;
                    Ok(json!({"contents": [{"uri": uri, "mimeType": mime, "text": body}]}))
                } else {
                    self.hub.subscribe(&self.kg, uri).await.map_err(fail)?;
                    Ok(json!({}))
                }
            }
            "resources/unsubscribe" => {
                if let Some(uri) = text("uri") {
                    self.hub.unsubscribe(uri);
                }
                Ok(json!({}))
            }
            "prompts/list" => Ok(prompts::list()),
            "prompts/get" => {
                let project = self.default_project().await.map_err(fail)?;
                let name = text("name").unwrap_or_default();
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                prompts::get(&self.kg, &project, name, &args)
                    .await
                    .map_err(fail)
            }
            m => Err((-32601, format!("method not found: {m}"), None)),
        }
    }

    /// Handles one JSON-RPC message; `None` for notifications (a message without `id`).
    pub async fn handle(&self, msg: Value) -> Option<Value> {
        let reply_error = |id: Value, code: i64, message: String, data: Option<Value>| {
            let mut error = json!({"code": code, "message": message});
            if let Some(d) = data {
                error["data"] = d;
            }
            json!({"jsonrpc": "2.0", "id": id, "error": error})
        };
        let valid = msg.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
            && msg.get("method").is_some();
        if !valid {
            let id = msg.get("id").cloned().unwrap_or(Value::Null);
            return Some(reply_error(id, -32600, "invalid request".into(), None));
        }
        // notifications (initialized, cancelled, ...) have no reply and no effect
        let id = msg.get("id").filter(|i| !i.is_null()).cloned()?;
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let result: Result<Value, (i64, String, Option<Value>)> = match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                Ok(json!({
                    "protocolVersion": asked.filter(|v| PROTOCOL_VERSIONS.contains(v)).unwrap_or(PROTOCOL_VERSION),
                    "capabilities": {
                        "tools": {"listChanged": false},
                        "resources": {"subscribe": true, "listChanged": true},
                        "prompts": {"listChanged": false},
                    },
                    "serverInfo": {"name": "kg", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let (payload, is_error) = match self.call(&name, &args).await {
                    Ok(v) => (v, false),
                    Err(v) => (v, true),
                };
                Ok(json!({
                    "content": [{"type": "text", "text": serde_json::to_string(&payload).unwrap_or_default()}],
                    "structuredContent": if payload.is_object() { payload.clone() } else { json!({"result": payload}) },
                    "isError": is_error,
                }))
            }
            m if m.starts_with("resources/") || m.starts_with("prompts/") => {
                self.resources_and_prompts(m, &params).await
            }
            m => Err((-32601, format!("method not found: {m}"), None)),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message, data)) => reply_error(id, code, message, data),
        })
    }

    /// Answers one line of input (a message or a batch); `None` when nothing is due.
    async fn answer_line(&self, line: &str) -> Option<Value> {
        match serde_json::from_str::<Value>(line) {
            Ok(Value::Array(batch)) => {
                let mut replies = Vec::new();
                for m in batch {
                    replies.extend(self.handle(m).await);
                }
                (!replies.is_empty()).then(|| Value::Array(replies))
            }
            Ok(msg) => self.handle(msg).await,
            Err(e) => Some(
                json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("invalid JSON: {e}")}}),
            ),
        }
    }

    /// Serves newline-delimited JSON-RPC on stdin/stdout until EOF. Replies and notifications go
    /// through ONE queue drained by ONE writer, so two messages never interleave on stdout.
    pub async fn run_stdio(self) -> std::io::Result<()> {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let (tx, mut queue) = mpsc::unbounded_channel::<Value>();
        self.hub.set_sink(Some(tx.clone()));
        let writer = tokio::spawn(async move {
            let mut out = tokio::io::stdout();
            while let Some(message) = queue.recv().await {
                let mut line = serde_json::to_string(&message).unwrap_or_default();
                line.push('\n');
                if out.write_all(line.as_bytes()).await.is_err() || out.flush().await.is_err() {
                    break;
                }
            }
        });
        while let Some(line) = lines.next_line().await? {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(reply) = self.answer_line(&line).await {
                let _ = tx.send(reply);
            }
        }
        // EOF: stop the observer, let the writer drain what is queued, then end
        self.hub.stop();
        self.hub.set_sink(None);
        drop(tx);
        let _ = writer.await;
        Ok(())
    }
}

#[cfg(test)]
mod protocol_tests;
#[cfg(test)]
mod tests;
