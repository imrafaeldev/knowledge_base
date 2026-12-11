//! `ui`: the optional GLM (implements) then Muse (audits) cycle for visual tasks. It never
//! conditions the completion of ordinary tasks.

use anyhow::Result;
use clap::Subcommand;
use kg_engine::ui_cycle::{DEFAULT_MAX_CYCLES, UiCycles, is_visual};
use serde_json::json;

use super::{AuthorArgs, failed, print, read_json};

#[derive(Subcommand)]
pub enum Cmd {
    /// Optional GLM then Muse cycle for visual tasks (state in $KG_UI_DIR).
    Ui {
        #[command(subcommand)]
        command: UiCommand,
    },
}

#[derive(Subcommand)]
pub enum UiCommand {
    /// Says whether the task changes visual presentation (audit required or not).
    #[command(alias = "detectar")]
    Detect {
        /// Title or description of the task.
        #[arg(long, alias = "texto", default_value = "")]
        text: String,
        /// File the task touches (repeatable).
        #[arg(long, alias = "arquivo")]
        file: Vec<String>,
    },
    /// Opens the cycle of a visual task.
    #[command(alias = "abrir")]
    Open {
        #[arg(long, alias = "tarefa")]
        task: String,
        #[arg(long, alias = "requisitos", default_value = "")]
        requirements: String,
        /// Screenshot or visual reference (repeatable).
        #[arg(long, alias = "referencia")]
        reference: Vec<String>,
        #[arg(long, alias = "arquivo")]
        file: Vec<String>,
        #[arg(long, alias = "max-ciclos", default_value_t = DEFAULT_MAX_CYCLES)]
        max_cycles: i64,
        #[command(flatten)]
        author: AuthorArgs,
    },
    /// Records the Muse report (aprovado, reprovado or bloqueado).
    #[command(alias = "auditar")]
    Audit {
        #[arg(long, alias = "tarefa")]
        task: String,
        /// Auditor report ('-' = stdin).
        #[arg(long, alias = "de-json")]
        from_json: String,
        #[command(flatten)]
        author: AuthorArgs,
    },
    /// Marks the result of the technical tests.
    #[command(alias = "testes")]
    Tests {
        #[arg(long, alias = "tarefa")]
        task: String,
        /// ok or fail (alias falha).
        #[arg(long, alias = "resultado", value_parser = ["ok", "fail", "falha"])]
        result: String,
    },
    /// The gate: exits 0 only with an approved audit and passing tests.
    #[command(alias = "fechar")]
    Close {
        #[arg(long, alias = "tarefa")]
        task: String,
    },
    /// The state of the cycle.
    #[command(alias = "mostrar")]
    Show {
        #[arg(long, alias = "tarefa")]
        task: String,
    },
    /// Payload to persist the result in the graph (nodes and canvas).
    #[command(alias = "resumo")]
    Summary {
        #[arg(long, alias = "tarefa")]
        task: String,
    },
}

/// Who opened or audited: optional, as in the legacy cycle.
fn by(a: &AuthorArgs) -> Option<String> {
    a.by.clone()
        .or_else(|| std::env::var("KG_AGENT").ok().filter(|v| !v.is_empty()))
        .or_else(|| std::env::var("KG_AGENTE").ok().filter(|v| !v.is_empty()))
}

pub async fn run(cmd: Cmd) -> Result<()> {
    let Cmd::Ui { command } = cmd;
    let cycles = UiCycles::from_env();
    match command {
        UiCommand::Detect { text, file } => print(json!({"visual": is_visual(&text, &file)})),
        UiCommand::Open { task, requirements, reference, file, max_cycles, author } => {
            print(cycles.open(&task, &requirements, &reference, &file, max_cycles, by(&author).as_deref())?)
        }
        UiCommand::Audit { task, from_json, author } => {
            print(cycles.record_audit(&task, &read_json(&from_json)?, by(&author).as_deref())?)
        }
        UiCommand::Tests { task, result } => print(cycles.record_tests(&task, result == "ok")?),
        UiCommand::Close { task } => {
            let (ok, reason) = cycles.can_close(&task);
            print(json!({"canClose": ok, "reason": reason}))?;
            if ok { Ok(()) } else { failed() }
        }
        UiCommand::Show { task } => print(cycles.load(&task)?),
        UiCommand::Summary { task } => print(cycles.summary_for_graph(&task)?),
    }
}
