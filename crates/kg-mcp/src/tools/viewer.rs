//! Viewer tools: where an agent can show a Change.

use kg_core::KgError;
use serde_json::{Value, json};

use crate::{Server, arg, tool};

pub fn tools() -> Vec<Value> {
    vec![tool(
        "kg_change_open",
        "Garante o visualizador local e devolve a URL da Change (antes/depois, cenários, tarefas, impacto e evidências); sem 'id', a da lista de Changes.",
        json!({"id": {"type": "string", "description": "id da Change"}, "port": {"type": "integer", "description": "porta local do visualizador (padrão: a do KG_APP_URL ou 7420)"}}),
        &[],
    )]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    if name != "kg_change_open" {
        return None;
    }
    let r = async {
        let id: Option<String> = arg(args, "id")?;
        let base = match arg::<u16>(args, "port")? {
            Some(port) => format!("http://127.0.0.1:{port}"),
            None => server.app_base(),
        };
        server.kg.open_change(p, id.as_deref(), &base).await
    }
    .await;
    Some(r)
}
