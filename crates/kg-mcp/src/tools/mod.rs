//! One module per tool area. The list below is the only place to touch to add an area: one line.
//! Every area exposes
//! `pub fn tools() -> Vec<Value>` and
//! `pub async fn call(server, project, name, args) -> Option<Result<Value, KgError>>`
//! (`None` means "not a tool of this area").

use kg_core::KgError;
use serde_json::Value;

use crate::Server;

macro_rules! areas {
    ($($area:ident),* $(,)?) => {
        $(mod $area;)*

        /// Every tool of every area, as listed by `tools/list`.
        pub fn all() -> Vec<Value> {
            let mut tools = Vec::new();
            $(tools.extend($area::tools());)*
            tools
        }

        /// Dispatches to the area that serves `name`; `None` when no area does.
        pub async fn dispatch(server: &Server, project: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
            $(
                if let Some(r) = $area::call(server, project, name, args).await {
                    return Some(r);
                }
            )*
            None
        }
    };
}

areas! {
    read,
    write,
    maintenance,
    tasks,
    canvas,
    norms,
    orchestration,
    usage,
    config,
    viewer,
    extract,
}
