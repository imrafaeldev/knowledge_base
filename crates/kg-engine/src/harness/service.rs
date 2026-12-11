//! The configuration of the harnesses as an agent uses it: what is configured and applied, and the
//! local panel to edit it.

use serde_json::Value;

use super::adapters::{Adapters, Scope};
use super::config::ConfigStore;
use super::texts::Texts;
use super::{HarnessEnv, check_harness, harness_error, panel};
use crate::{Kg, Result};

impl Kg {
    /// Profiles per harness (global or of the project), escalation, parallelism and, when
    /// `harness` is given, the applied situation of that harness for the user and the project
    /// (`situacao`). Read only.
    pub async fn config_show(&self, project: &str, harness: Option<&str>) -> Result<Value> {
        let root = self.root(project).await?;
        let env = HarnessEnv::from_process();
        let mut out = ConfigStore::new(env.clone()).show(Some(project))?;
        if let Some(harness) = harness {
            let harness = check_harness(harness)?;
            let adapters = Adapters::new(env, Texts::bundled());
            let mut situation = Vec::new();
            for scope in [Scope::User, Scope::Project] {
                let status = adapters.status(harness, scope, Some(&root), None)?;
                situation.push(serde_json::to_value(status).map_err(|e| {
                    harness_error("CONFIG_INVALIDA", e.to_string(), "", "")
                })?);
            }
            out["situacao"] = Value::Array(situation);
        }
        Ok(out)
    }

    /// Reuses or starts the local configuration panel (loopback only) for the project and returns
    /// its address; with `browser`, tries to open it. The panel is started as
    /// `kg config panel --project P --directory D`, so it needs the `kg` binary to offer that
    /// command; without it the answer is a diagnosis, never a made-up address.
    pub async fn config_open(&self, project: &str, browser: bool) -> Result<Value> {
        let root = self.root(project).await?;
        let project = project.to_string();
        let program = std::env::current_exe().map_err(|e| {
            harness_error("PAINEL_INDISPONIVEL", e.to_string(), "", "Rode 'kg config panel' no terminal")
        })?;
        tokio::task::spawn_blocking(move || {
            let adapters = Adapters::new(HarnessEnv::from_process(), Texts::bundled());
            panel::open(&adapters, &project, &root, browser, &panel::process_launcher(program))
        })
        .await
        .map_err(|e| harness_error("PAINEL_INDISPONIVEL", e.to_string(), "", ""))?
    }
}
