//! The texts the generated agents and commands carry: the contract every role shares, the instructions of the
//! executor and of the orchestrator, and the six flows (`kg:config`, `explore`, `propose`, `apply`, `verify`,
//! `archive`).
//!
//! The adapters receive a [`Texts`] by parameter. [`Texts::bundled`] embeds the ones in `skills/kg/`; to point the
//! generated files at other versions (for instance the English ones of the CLI's assets), change the six
//! `include_str!` paths below or build a [`Texts`] by hand.

use std::collections::BTreeMap;

/// The six flows, in the order they are generated.
pub const FLOWS: [&str; 6] = ["config", "explore", "propose", "apply", "verify", "archive"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    /// Contract shared by every role (`comum.md`).
    pub common: String,
    /// Instructions of the four executor levels, with `{{papel}}` standing for the level (`executor.md`).
    pub executor: String,
    /// Instructions of the orchestrator (`orquestrador.md`).
    pub orchestrator: String,
    /// Body of each flow command, by name, with `{{harness}}` standing for the harness (`fluxos/<name>.md`).
    pub flows: BTreeMap<String, String>,
}

impl Texts {
    /// The texts of `skills/kg/`, embedded in the binary.
    pub fn bundled() -> Self {
        let flows: [(&str, &str); 6] = [
            (
                "config",
                include_str!("../../../../skills/kg/fluxos/config.md"),
            ),
            (
                "explore",
                include_str!("../../../../skills/kg/fluxos/explore.md"),
            ),
            (
                "propose",
                include_str!("../../../../skills/kg/fluxos/propose.md"),
            ),
            (
                "apply",
                include_str!("../../../../skills/kg/fluxos/apply.md"),
            ),
            (
                "verify",
                include_str!("../../../../skills/kg/fluxos/verify.md"),
            ),
            (
                "archive",
                include_str!("../../../../skills/kg/fluxos/archive.md"),
            ),
        ];
        Self {
            common: include_str!("../../../../skills/kg/papeis/comum.md").into(),
            executor: include_str!("../../../../skills/kg/papeis/executor.md").into(),
            orchestrator: include_str!("../../../../skills/kg/papeis/orquestrador.md").into(),
            flows: flows
                .into_iter()
                .map(|(name, text)| (name.to_string(), text.to_string()))
                .collect(),
        }
    }

    /// Instructions of a role: its own text, then the shared contract.
    pub fn role_instructions(&self, role: &str) -> String {
        let own = if role == "orquestrador" {
            &self.orchestrator
        } else {
            &self.executor
        };
        format!(
            "{}\n\n{}",
            own.replace("{{papel}}", role).trim_end_matches('\n'),
            self.common
        )
    }

    pub fn flow(&self, name: &str) -> &str {
        self.flows.get(name).map(String::as_str).unwrap_or("")
    }
}
