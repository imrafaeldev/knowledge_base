//! `spec`, `change` and `orchestrate`: the normative documents (specs and Changes) and the
//! delegation of their tasks to the agents of a harness.

use anyhow::Result;
use clap::{Args, Subcommand};
use kg_core::KgError;
use kg_engine::changes::{ChangeInput, ReadOptions};
use kg_engine::harness::adapters::Adapters;
use kg_engine::harness::texts::Texts;
use kg_engine::harness::HarnessEnv;
use kg_engine::orchestration::{DispatchRequest, LEASE_MINUTES, ReconcileRequest, ResultRequest};
use kg_engine::WriteMeta;
use serde_json::{Value, json};

use super::{AuthorArgs, Ctx, WriteArgs, failed, print, read_json, read_text, split_list};

#[derive(Subcommand)]
pub enum Cmd {
    /// Current specifications (what the product MUST do).
    Spec {
        #[command(subcommand)]
        command: SpecCommand,
    },
    /// Changes: proposals, approval, execution, conformance and archive.
    Change {
        #[command(subcommand)]
        command: ChangeCommand,
    },
    /// Delegation of the tasks of a Change to the agents of a harness.
    #[command(alias = "orquestrar")]
    Orchestrate {
        #[command(subcommand)]
        command: OrchestrateCommand,
    },
}

#[derive(Subcommand)]
pub enum SpecCommand {
    /// Lists the current capabilities and requirements.
    #[command(alias = "listar")]
    List,
    /// The spec of a capability, or one requirement with traceability and history.
    #[command(alias = "mostrar")]
    Show {
        /// <area>/<capability>.
        capability: String,
        #[arg(long, alias = "requisito")]
        requirement: Option<String>,
        /// Prints the TOON text.
        #[arg(long)]
        toon: bool,
    },
}

/// The revision a Change write expects (the current one).
#[derive(Args, Clone)]
pub struct Rev {
    /// Expected normative revision (the current one).
    #[arg(long, alias = "revisao")]
    revision: i64,
}

/// The human who decided, in their own words.
#[derive(Args, Clone, Default)]
pub struct Human {
    /// Name of the person who decided.
    #[arg(long, alias = "aprovado-por")]
    approved_by: Option<String>,
    /// Their answer, as given in the conversation.
    #[arg(long, alias = "confirmacao")]
    confirmation: Option<String>,
}

#[derive(Subcommand)]
pub enum ChangeCommand {
    /// Lists the Changes (revision, progress, presentation, phase, blocking conflicts).
    #[command(alias = "listar")]
    List {
        /// Only these states (repeatable or comma separated).
        #[arg(long, alias = "estado")]
        state: Vec<String>,
    },
    /// Creates a Change (state rascunho) and its canvas from a change.toon or JSON.
    #[command(alias = "criar")]
    Create {
        #[command(flatten)]
        input: InputArgs,
        /// Validates and answers without writing.
        #[arg(long, alias = "simular")]
        dry_run: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Publishes a new revision of the contract.
    #[command(alias = "revisar")]
    Revise {
        id: String,
        #[command(flatten)]
        rev: Rev,
        #[command(flatten)]
        input: InputArgs,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Reads the Change whole, by section or by item.
    #[command(alias = "mostrar")]
    Show {
        id: String,
        /// Sections (repeatable or comma separated).
        #[arg(long = "section", alias = "secao")]
        sections: Vec<String>,
        /// Items: delta:<id>, requisito:<cap>#<req>, cenario:<cap>#<req>#<scn>, tarefa:<id>, decisao:<id>.
        #[arg(long = "item")]
        items: Vec<String>,
        #[arg(long, alias = "revisao")]
        revision: Option<i64>,
        /// Prints the TOON text.
        #[arg(long)]
        toon: bool,
    },
    /// The published canvas, or --resolved the one built from the contract, state and specs.
    Canvas {
        id: String,
        #[arg(long, alias = "resolvido")]
        resolved: bool,
        #[arg(long, alias = "revisao")]
        revision: Option<i64>,
    },
    /// Publishes or regenerates the presentation of the revision.
    #[command(alias = "publicar-canvas")]
    PublishCanvas {
        id: String,
        #[command(flatten)]
        rev: Rev,
        /// Own canvas (JSON file); without it, the presentation is regenerated.
        #[arg(long, alias = "de-json")]
        from_json: Option<String>,
        /// JSON file with explanatory blocks for the 'narrative' section.
        #[arg(long, alias = "narrativa")]
        narrative: Option<String>,
        /// Hash of the current canvas, to replace it.
        #[arg(long)]
        canvas_base: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Semantic differences between revisions of the contract.
    Diff {
        id: String,
        #[arg(long, alias = "de")]
        from: Option<i64>,
        #[arg(long, alias = "para")]
        to: Option<i64>,
    },
    /// What is missing to propose (exits 1 when it is not ready).
    #[command(alias = "validar")]
    Validate { id: String },
    /// How the specs would look if the Change were archived now.
    #[command(alias = "simular")]
    Simulate { id: String },
    /// Conflicts with the baseline and between active Changes.
    #[command(alias = "conflitos")]
    Conflicts { id: String },
    /// Traceability and conformance matrix: scenario to evidence.
    #[command(alias = "conformidade")]
    Conformance { id: String },
    /// Impact report of the revision.
    #[command(alias = "impacto")]
    Impact {
        id: String,
        #[arg(long, alias = "profundidade")]
        depth: Option<i64>,
    },
    /// Divergences between the current specs and their sources (the specs never change).
    Drift {
        /// Keeps the report in the project.
        #[arg(long, alias = "registrar")]
        record: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Moves to 'proposta'.
    #[command(alias = "propor")]
    Propose(IdRev),
    /// Records the HUMAN approval of the revision (only after a clear yes from the person).
    #[command(alias = "aprovar")]
    Approve {
        #[command(flatten)]
        target: IdRev,
        #[command(flatten)]
        human: Human,
    },
    /// Starts implementing the approved revision.
    #[command(alias = "iniciar")]
    Start(IdRev),
    /// Progress of a task.
    #[command(alias = "tarefa")]
    Task {
        id: String,
        #[arg(id = "task_id", value_name = "TASK")]
        task: String,
        /// pendente, em-andamento, concluida, bloqueada or falhou.
        status: String,
        #[command(flatten)]
        rev: Rev,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Sets the planning phase (does not change the revision).
    #[command(alias = "fase")]
    Phase {
        id: String,
        /// Phase id, like F2.
        phase: Option<String>,
        /// Phase name, like 'Operação universal'.
        #[arg(long, alias = "nome")]
        name: Option<String>,
        /// Removes the phase.
        #[arg(long, alias = "remover")]
        remove: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Changes the level of a task before execution.
    #[command(alias = "classificar")]
    Classify {
        id: String,
        #[arg(id = "task_id", value_name = "TASK")]
        task: String,
        /// simples, medio, alto or complexo.
        #[arg(long, alias = "nivel")]
        level: String,
        #[arg(long, alias = "motivo")]
        reason: String,
        #[command(flatten)]
        rev: Rev,
        #[command(flatten)]
        human: Human,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Records the evidence of a scenario; --run executes the test and records its result.
    #[command(alias = "evidencia")]
    Evidence(EvidenceArgs),
    /// Evaluates the conformance: verified only with every task done and every scenario proved.
    #[command(alias = "verificar")]
    Verify(IdRev),
    /// Consolidates the deltas into the specs (one transaction; repeating it changes nothing).
    #[command(alias = "arquivar")]
    Archive(IdRev),
    /// Cancels the Change keeping its history.
    #[command(alias = "cancelar")]
    Cancel {
        id: String,
        #[arg(long, alias = "motivo")]
        reason: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Moves the Change to the current baseline with explicit resolutions.
    Rebase {
        id: String,
        #[command(flatten)]
        rev: Rev,
        /// JSON file {delta: {acao: manter|substituir|descartar, justificativa, delta?}}.
        #[arg(long, alias = "de-json")]
        from_json: String,
        /// Own canvas (JSON file).
        #[arg(long)]
        canvas: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Resolves a conflict between Changes saying which goes first.
    #[command(alias = "resolver")]
    Resolve {
        id: String,
        conflict: String,
        /// The Change that goes first.
        #[arg(long, alias = "precedente")]
        precedent: String,
        #[arg(long, alias = "justificativa")]
        justification: String,
        #[command(flatten)]
        human: Human,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// The address of the Change (or of the list) in the app.
    #[command(alias = "abrir")]
    Open {
        id: Option<String>,
        /// App base URL (default: KG_APP_URL or the local server).
        #[arg(long)]
        base_url: Option<String>,
    },
}

#[derive(Args)]
pub struct IdRev {
    id: String,
    #[command(flatten)]
    rev: Rev,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Args)]
pub struct InputArgs {
    /// Contract: a change.toon or JSON file ('-' = stdin).
    #[arg(long = "from", alias = "de")]
    from: String,
    /// JSON file {task: {nivel, justificativa, criterios?}} (the keys of the stored contract stay in Portuguese).
    #[arg(long, alias = "classificacoes")]
    classifications: Option<String>,
    /// Own canvas.json (default: generated).
    #[arg(long)]
    canvas: Option<String>,
}

#[derive(Args)]
pub struct EvidenceArgs {
    id: String,
    #[command(flatten)]
    rev: Rev,
    /// JSON file with the evidence ('-' = stdin); the options below fill or override it.
    #[arg(long, alias = "de-json")]
    from_json: Option<String>,
    /// Scenario: <capability>#<requirement>#<scenario>.
    #[arg(long, alias = "cenario")]
    scenario: Option<String>,
    /// teste, inspecao or excecao.
    #[arg(long = "kind", alias = "tipo")]
    kind: Option<String>,
    /// aprovado, falhou...
    #[arg(long, alias = "resultado")]
    result: Option<String>,
    /// Where it was evaluated (local, ci).
    #[arg(long, alias = "ambiente")]
    environment: Option<String>,
    #[arg(long, alias = "comando")]
    command: Option<String>,
    #[arg(long, alias = "justificativa")]
    justification: Option<String>,
    #[arg(long)]
    commit: Option<String>,
    #[arg(long = "task", alias = "tarefa")]
    for_task: Option<String>,
    /// Existing source: a path, code:<repo>:<path>[:N-M] or doc:<path> (repeatable).
    #[arg(long = "source", alias = "fonte")]
    sources: Vec<String>,
    #[command(flatten)]
    human: Human,
    /// Directory (inside the workspace) where --run runs the command.
    #[arg(long)]
    dir: Option<String>,
    /// Runs the test and records its result: `--run -- <command> [args]`.
    #[arg(long, alias = "executar")]
    run: bool,
    /// The command of --run, after `--`.
    #[arg(last = true)]
    run_command: Vec<String>,
    #[command(flatten)]
    author: AuthorArgs,
    /// Only after the user explicitly confirms the secret this evidence carries.
    #[arg(long, alias = "segredo-confirmado")]
    secret_confirmed: bool,
}

#[derive(Subcommand)]
pub enum OrchestrateCommand {
    /// What can be delegated now in this harness.
    #[command(alias = "plano")]
    Plan {
        id: String,
        #[arg(long)]
        harness: String,
    },
    /// Opens the lease of a ready task and returns the context package.
    #[command(alias = "despachar")]
    Dispatch {
        id: String,
        #[arg(id = "task_id", value_name = "TASK")]
        task: String,
        #[arg(long)]
        harness: String,
        #[command(flatten)]
        rev: Rev,
        /// Lease length in minutes (1 to 1440).
        #[arg(long, alias = "minutos")]
        minutes: Option<i64>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// End of an attempt.
    #[command(alias = "resultado")]
    Result {
        id: String,
        #[arg(id = "task_id", value_name = "TASK")]
        task: String,
        #[arg(long)]
        lease: String,
        /// concluida, falhou or bloqueada.
        #[arg(long, alias = "resultado")]
        result: Option<String>,
        /// complexidade, configuracao, teste, ambiente or outro.
        #[arg(long, alias = "causa")]
        cause: Option<String>,
        #[arg(long, alias = "resumo")]
        summary: Option<String>,
        /// JSON file {effectiveConfiguration, evidences, acceptDivergence}.
        #[arg(long, alias = "de-json")]
        from_json: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Marks the expired dispatches for reconciliation; nothing is redispatched.
    #[command(alias = "retomar")]
    Resume {
        id: String,
        /// Also the still valid dispatches of other sessions.
        #[arg(long, alias = "assumir")]
        assume: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Closes an interrupted dispatch with what was observed in the workspace.
    #[command(alias = "reconciliar")]
    Reconcile {
        id: String,
        #[arg(id = "task_id", value_name = "TASK")]
        task: String,
        /// concluida or refazer.
        #[arg(long, alias = "decisao")]
        decision: String,
        #[arg(long, alias = "observado")]
        observed: String,
        #[command(flatten)]
        rev: Rev,
        /// JSON file with the list of evidences.
        #[arg(long, alias = "de-json")]
        from_json: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
}

fn adapters() -> Adapters {
    Adapters::new(HarnessEnv::from_process(), Texts::bundled())
}

fn json_file(path: &Option<String>) -> Result<Option<Value>> {
    path.as_deref().map(read_json).transpose()
}

fn input(a: &InputArgs, note: Option<String>) -> Result<ChangeInput> {
    Ok(ChangeInput {
        contract: Value::String(read_text(&a.from)?),
        canvas: json_file(&a.canvas)?,
        classifications: json_file(&a.classifications)?.unwrap_or(Value::Null),
        note,
    })
}

/// The text of a TOON read when asked, else the JSON.
fn print_toon(value: Value, toon: bool) -> Result<()> {
    match value.get("toon").and_then(Value::as_str) {
        Some(text) if toon => {
            println!("{}", text.trim_end_matches('\n'));
            Ok(())
        }
        _ => print(value),
    }
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let p = ctx.project().await?;
    match cmd {
        Cmd::Spec { command } => spec(ctx, &p, command).await,
        Cmd::Change { command } => change(ctx, &p, command).await,
        Cmd::Orchestrate { command } => orchestrate(ctx, &p, command).await,
    }
}

async fn spec(ctx: &Ctx, p: &str, command: SpecCommand) -> Result<()> {
    let kg = &ctx.kg;
    match command {
        SpecCommand::List => print(kg.spec_index(p).await?),
        SpecCommand::Show { capability, requirement, toon } => {
            print_toon(kg.spec_view(p, &capability, requirement.as_deref(), toon).await?, toon)
        }
    }
}

async fn change(ctx: &Ctx, p: &str, command: ChangeCommand) -> Result<()> {
    let kg = &ctx.kg;
    match command {
        ChangeCommand::List { state } => print(kg.changes_index(p, &split_list(&state)).await?),
        ChangeCommand::Create { input: a, dry_run, write } => {
            let meta = ctx.meta(&write)?;
            let i = input(&a, meta.note.clone())?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.create(&i, dry_run)).await?)
        }
        ChangeCommand::Revise { id, rev, input: a, write } => {
            let meta = ctx.meta(&write)?;
            let i = input(&a, meta.note.clone())?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.revise(&id, &i, Some(rev.revision))).await?)
        }
        ChangeCommand::Show { id, sections, items, revision, toon } => {
            let opts = ReadOptions { id, sections: split_list(&sections), items: split_list(&items), revision, toon };
            print_toon(kg.change_read(p, &opts).await?, toon)
        }
        ChangeCommand::Canvas { id, resolved, revision } => {
            if let Some(r) = revision {
                print(json!({"id": id, "revision": r, "canvas": kg.change_revision(p, &id, r).await?["canvas"]}))
            } else if resolved {
                print(kg.changes_read(p, |tx| tx.resolved_canvas(&id)).await?)
            } else {
                print(
                    kg.changes_read(p, |tx| {
                        let c = tx.read_change(&id)?;
                        Ok(json!({"summary": kg_engine::changes::summary(&c, &[]), "canvas": c["canvas"]}))
                    })
                    .await?,
                )
            }
        }
        ChangeCommand::PublishCanvas { id, rev, from_json, narrative, canvas_base, write } => {
            let meta = ctx.meta(&write)?;
            let canvas = json_file(&from_json)?;
            let narrative = json_file(&narrative)?;
            print(
                kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
                    tx.publish(&id, Some(rev.revision), canvas.clone(), narrative.as_ref(), canvas_base.clone())
                })
                .await?,
            )
        }
        ChangeCommand::Diff { id, from, to } => print(kg.change_diff(p, &id, from, to).await?),
        ChangeCommand::Validate { id } => {
            let report = kg.changes_read(p, |tx| tx.validate(&id)).await?;
            let ready = report["ready"] == json!(true)
                || matches!(report["state"].as_str(), Some("arquivada" | "cancelada"));
            print(report)?;
            if ready { Ok(()) } else { failed() }
        }
        ChangeCommand::Simulate { id } => print(kg.changes_read(p, |tx| tx.simulation(&id)).await?),
        ChangeCommand::Conflicts { id } => print(kg.changes_read(p, |tx| tx.conflicts(&id)).await?),
        ChangeCommand::Conformance { id } => print(kg.changes_read(p, |tx| tx.conformance(&id)).await?),
        ChangeCommand::Impact { id, depth } => print(kg.changes_read(p, |tx| tx.impact(&id, depth)).await?),
        ChangeCommand::Drift { record, write } => {
            if record {
                print(kg.drift_report(p, &ctx.meta(&write)?, true).await?)
            } else {
                print(kg.drift_report(p, &WriteMeta::default(), false).await?)
            }
        }
        ChangeCommand::Propose(t) => {
            let meta = ctx.meta(&t.write)?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.propose(&t.id, Some(t.rev.revision))).await?)
        }
        ChangeCommand::Approve { target: t, human } => {
            let meta = ctx.meta(&t.write)?;
            print(
                kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
                    tx.approve(&t.id, Some(t.rev.revision), human.approved_by.as_deref(), human.confirmation.as_deref())
                })
                .await?,
            )
        }
        ChangeCommand::Start(t) => {
            let meta = ctx.meta(&t.write)?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.start(&t.id, Some(t.rev.revision))).await?)
        }
        ChangeCommand::Task { id, task, status, rev, write } => {
            let meta = ctx.meta(&write)?;
            let note = meta.note.clone();
            print(
                kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
                    tx.update_task(&id, &task, &status, Some(rev.revision), note.as_deref())
                })
                .await?,
            )
        }
        ChangeCommand::Phase { id, phase, name, remove, write } => {
            let meta = ctx.meta(&write)?;
            let value = if remove {
                Value::Null
            } else {
                let mut o = serde_json::Map::new();
                o.insert("id".into(), json!(phase.ok_or_else(|| {
                    KgError::invalid("informe o id da fase (ou --remove)").at("phase")
                })?));
                if let Some(n) = name {
                    o.insert("nome".into(), json!(n));
                }
                Value::Object(o)
            };
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.set_phase(&id, &value)).await?)
        }
        ChangeCommand::Classify { id, task, level, reason, rev, human, write } => {
            let meta = ctx.meta(&write)?;
            print(
                kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
                    tx.reclassify(
                        &id,
                        &task,
                        &level,
                        &reason,
                        Some(rev.revision),
                        human.approved_by.as_deref(),
                        human.confirmation.as_deref(),
                    )
                })
                .await?,
            )
        }
        ChangeCommand::Evidence(a) => evidence(ctx, p, a).await,
        ChangeCommand::Verify(t) => {
            let meta = ctx.meta(&t.write)?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.verify(&t.id, Some(t.rev.revision))).await??)
        }
        ChangeCommand::Archive(t) => {
            let meta = ctx.meta(&t.write)?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.archive(&t.id, Some(t.rev.revision))).await??)
        }
        ChangeCommand::Cancel { id, reason, write } => {
            let meta = ctx.meta(&write)?;
            print(kg.changes_write(p, &meta, meta.secret_confirmed, |tx| tx.cancel(&id, &reason)).await?)
        }
        ChangeCommand::Rebase { id, rev, from_json, canvas, write } => {
            let meta = ctx.meta(&write)?;
            let resolutions = read_json(&from_json)?;
            let canvas = json_file(&canvas)?;
            print(
                kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
                    tx.rebase(&id, Some(rev.revision), &resolutions, canvas.clone())
                })
                .await?,
            )
        }
        ChangeCommand::Resolve { id, conflict, precedent, justification, human, write } => {
            let meta = ctx.meta(&write)?;
            print(
                kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
                    tx.resolve_conflict(
                        &id,
                        &conflict,
                        &precedent,
                        &justification,
                        human.approved_by.as_deref(),
                        human.confirmation.as_deref(),
                    )
                })
                .await?,
            )
        }
        ChangeCommand::Open { id, base_url } => {
            let base = base_url
                .or_else(|| std::env::var("KG_APP_URL").ok().filter(|u| !u.is_empty()))
                .unwrap_or_else(|| kg_engine::viewer::DEFAULT_BASE.to_string());
            print(kg.open_change(p, id.as_deref(), base.trim_end_matches('/')).await?)
        }
    }
}

async fn evidence(ctx: &Ctx, p: &str, a: EvidenceArgs) -> Result<()> {
    let kg = &ctx.kg;
    let mut meta = ctx.author_meta(&a.author)?;
    meta.secret_confirmed = a.secret_confirmed;
    let mut data = match &a.from_json {
        Some(path) => match read_json(path)? {
            Value::Object(o) => o,
            _ => return Err(KgError::invalid("a evidência deve ser um objeto JSON").at("from-json").into()),
        },
        None => Default::default(),
    };
    let mut set = |key: &str, value: Option<String>| {
        if let Some(v) = value {
            data.insert(key.into(), json!(v));
        }
    };
    set("cenario", a.scenario);
    set("tipo", a.kind);
    set("resultado", a.result);
    set("ambiente", a.environment);
    set("comando", a.command);
    set("justificativa", a.justification);
    set("commit", a.commit);
    set("tarefa", a.for_task);
    set("aprovadoPor", a.human.approved_by);
    set("confirmacao", a.human.confirmation);
    if !a.sources.is_empty() {
        data.insert("fontes".into(), json!(a.sources));
    }
    let data = Value::Object(data);
    let result = if a.run {
        kg.change_evidence_run(p, &meta, meta.secret_confirmed, &a.id, Some(a.rev.revision), data, &a.run_command, a.dir.as_deref())
            .await?
    } else {
        kg.changes_write(p, &meta, meta.secret_confirmed, |tx| {
            tx.record_evidence(&a.id, Some(a.rev.revision), &data, None)
        })
        .await?
    };
    let failed_evidence = result["evidence"]["resultado"] == json!("falhou");
    print(result)?;
    if failed_evidence { failed() } else { Ok(()) }
}

/// The first of `names` the object has.
fn pick(o: &serde_json::Map<String, Value>, names: &[&str]) -> Value {
    names.iter().find_map(|n| o.get(*n)).cloned().unwrap_or(Value::Null)
}

async fn orchestrate(ctx: &Ctx, p: &str, command: OrchestrateCommand) -> Result<()> {
    let kg = &ctx.kg;
    let cwd = std::env::current_dir()?;
    match command {
        OrchestrateCommand::Plan { id, harness } => {
            print(kg.orchestrate_plan(&adapters(), p, &id, &harness, Some(&cwd)).await?)
        }
        OrchestrateCommand::Dispatch { id, task, harness, rev, minutes, write } => {
            let meta = ctx.meta(&write)?;
            let mut req = DispatchRequest::new(&id, &task, &harness, Some(rev.revision));
            req.minutes = minutes.unwrap_or(LEASE_MINUTES);
            req.directory = Some(cwd);
            print(kg.orchestrate_dispatch(&adapters(), p, &meta, &req).await?)
        }
        OrchestrateCommand::Result { id, task, lease, result, cause, summary, from_json, write } => {
            let meta = ctx.meta(&write)?;
            let file = match &from_json {
                Some(path) => match read_json(path)? {
                    Value::Object(o) => o,
                    _ => return Err(KgError::invalid("o resultado deve ser um objeto JSON").at("from-json").into()),
                },
                None => Default::default(),
            };
            let text = |key: &str| file.get(key).and_then(Value::as_str).map(str::to_string);
            let req = ResultRequest {
                change: id,
                task,
                lease,
                status: result
                    .or_else(|| text("result"))
                    .or_else(|| text("resultado"))
                    .ok_or_else(|| KgError::invalid("informe --result (concluida, falhou ou bloqueada)").at("result"))?,
                cause: cause.or_else(|| text("cause")).or_else(|| text("causa")),
                configuration: pick(&file, &["effectiveConfiguration", "configuracaoEfetiva"]),
                evidences: pick(&file, &["evidences", "evidencias"]),
                summary: summary.or_else(|| text("summary")).or_else(|| text("resumo")),
                accept_divergence: match pick(&file, &["acceptDivergence", "aceitarDivergencia"]) {
                    Value::Null => None,
                    v => Some(v),
                },
            };
            let out = kg.orchestrate_result(&adapters(), p, &meta, &req).await?;
            let accepted = out.get("aceito").and_then(Value::as_bool).unwrap_or(true);
            print(out)?;
            if accepted { Ok(()) } else { failed() }
        }
        OrchestrateCommand::Resume { id, assume, write } => {
            print(kg.orchestrate_resume(p, &ctx.meta(&write)?, &id, assume).await?)
        }
        OrchestrateCommand::Reconcile { id, task, decision, observed, rev, from_json, write } => {
            let req = ReconcileRequest {
                change: id,
                task,
                decision,
                observed,
                revision: Some(rev.revision),
                evidences: json_file(&from_json)?.unwrap_or(Value::Null),
            };
            print(kg.orchestrate_reconcile(p, &ctx.meta(&write)?, &req).await?)
        }
    }
}
