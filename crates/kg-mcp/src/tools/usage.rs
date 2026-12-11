//! Usage feedback: the agent rates what it read.

use kg_core::KgError;
use serde_json::{Value, json};

use crate::{Server, required, tool, write_props};

pub fn tools() -> Vec<Value> {
    vec![tool(
        "kg_useful",
        "Avalia um item (nó, aresta ou canvas) que você leu: 'useful', 'useless' ou 'misleading', com o motivo (até 280 caracteres). Item 'misleading' não é alterado: confira a fonte e revalide com kg_revalidate. Não muda a revisão do projeto.",
        {
            let mut props = write_props(json!({
                "id": {"type": "string"},
                "rating": {"type": "string", "enum": ["useful", "useless", "misleading"]},
                "reason": {"type": "string"},
            }));
            let map = props.as_object_mut().expect("object");
            for k in ["task", "secretConfirmed", "note"] {
                map.remove(k);
            }
            props
        },
        &["id", "rating", "reason"],
    )]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    if name != "kg_useful" {
        return None;
    }
    let r = async {
        let meta = server.meta(args)?;
        let (id, rating, reason): (String, String, String) =
            (required(args, "id")?, required(args, "rating")?, required(args, "reason")?);
        server.kg.rate_item(p, &id, &rating, &reason, &meta).await
    }
    .await;
    Some(r)
}
