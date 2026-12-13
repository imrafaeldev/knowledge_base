//! The texts the generated agents and commands carry: the contract every role shares, the instructions of the
//! executor and of the orchestrator, and the six flows (`kg:config`, `explore`, `propose`, `apply`, `verify`,
//! `archive`).
//!
//! The adapters receive a [`Texts`] by parameter. [`Texts::bundled`] embeds the CLI's skill assets so generated
//! agents and commands use the same MCP interface as the installed skill.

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
    /// The CLI skill texts, embedded in the binary.
    pub fn bundled() -> Self {
        let flows: [(&str, &str); 6] = [
            (
                "config",
                include_str!("../../../kg-cli/assets/skill/fluxos/config.md"),
            ),
            (
                "explore",
                include_str!("../../../kg-cli/assets/skill/fluxos/explore.md"),
            ),
            (
                "propose",
                include_str!("../../../kg-cli/assets/skill/fluxos/propose.md"),
            ),
            (
                "apply",
                include_str!("../../../kg-cli/assets/skill/fluxos/apply.md"),
            ),
            (
                "verify",
                include_str!("../../../kg-cli/assets/skill/fluxos/verify.md"),
            ),
            (
                "archive",
                include_str!("../../../kg-cli/assets/skill/fluxos/archive.md"),
            ),
        ];
        Self {
            common: include_str!("../../../kg-cli/assets/skill/papeis/comum.md").into(),
            executor: include_str!("../../../kg-cli/assets/skill/papeis/executor.md").into(),
            orchestrator: include_str!("../../../kg-cli/assets/skill/papeis/orquestrador.md").into(),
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

#[cfg(test)]
mod tests {
    use super::Texts;

    #[test]
    fn bundled_texts_use_rust_mcp_names() {
        let texts = Texts::bundled();
        assert!(texts.flow("explore").contains("kg_context`"));
        assert!(texts.flow("apply").contains("kg_orchestrate_plan`"));
        assert!(texts.common.contains("kg_about_file`"));
        assert!(texts.orchestrator.contains("kg_orchestrate_plan`"));
    }
}
