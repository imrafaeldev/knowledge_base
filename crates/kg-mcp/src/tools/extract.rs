//! Structural extraction: endpoints, tables and events read from the code and kept in the graph.

use kg_core::KgError;
use serde_json::{Value, json};

use crate::{Server, arg, tool, write_props};

pub fn tools() -> Vec<Value> {
    vec![tool(
        "kg_extract",
        "Roda a extração estrutural configurada no schema (`extraction`): lê o código dos repositórios e cria ou atualiza os nós de endpoints, tabelas e eventos, liga o serviço dono, relocaliza fontes que se moveram e marca como obsoleto (ou suspeito, se houver incerteza) o que sumiu. Grava numa transação; sem mudança no código, nada é alterado. 'simulate' devolve o relatório sem gravar.",
        {
            let mut props = write_props(json!({
                "repos": {"type": "array", "items": {"type": "string"}, "description": "restringe a alguns repositórios de extraction.repos"},
                "simulate": {"type": "boolean"},
            }));
            let map = props.as_object_mut().expect("object");
            for k in ["task", "secretConfirmed"] {
                map.remove(k);
            }
            props
        },
        &[],
    )]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    if name != "kg_extract" {
        return None;
    }
    let r = async {
        let simulate = arg::<bool>(args, "simulate")?.unwrap_or(false);
        let repos: Vec<String> = arg(args, "repos")?.unwrap_or_default();
        let meta = kg_engine::WriteMeta {
            by: arg::<String>(args, "by")?.or_else(|| server.env.agent.clone()),
            session: arg::<String>(args, "session")?.or_else(|| server.env.session.clone()),
            ..Default::default()
        };
        server.kg.extract(p, &repos, simulate, &meta).await
    }
    .await;
    Some(r)
}
