//! Conformance by evidence (requirement/scenario → implementation → proof) and drift of the current specs
//! (port of `normas/conformidade.py`).
//!
//! No proof, no approval: a scenario without evidence is `nao-verificado`; evidence of another revision or from a
//! source that changed is `desatualizado` (unless a valid proof recorded later supersedes it); a manual exception
//! (with a justification and human approval) shows as an exception, never as proof. Drift only reports.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::model::{applicable_scenarios, arr, err, requirement_ref, s, strs};
use crate::{Graph, KgError, Result, Source, Status, lifecycle, secrets, sources, time::Timestamp};

pub const KINDS: &[&str] = &["teste", "inspecao", "excecao"];
pub const RESULTS: &[&str] = &["aprovado", "falhou"];
pub const STATES: &[&str] = &["aprovado", "falhou", "nao-verificado", "desatualizado"];
pub const OUTPUT_MAX: usize = 4000;
const AGENTS: &[&str] = &[
    "claude",
    "codex",
    "opencode",
    "cursor",
    "orquestrador",
    "agente",
    "assistente",
    "ia",
    "kg",
    "llm",
    "bot",
];

fn require_no_secret(fields: &Value, what: &str) -> Result<()> {
    if let Some((path, kind)) = secrets::scan(fields).into_iter().next() {
        return Err(KgError::new(
            "SEGREDO_DETECTADO",
            format!("{what}: possible secret ({kind})"),
        )
        .at(path)
        .hint(secrets::HINT));
    }
    Ok(())
}

/// Approval only counts with the person's name and their answer; the agent does not approve its own work.
pub fn human_approval(
    approved_by: Option<&str>,
    confirmation: Option<&str>,
    agent: &str,
    path: &str,
) -> Result<(String, String)> {
    let name = approved_by.unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err(err(
            "APROVACAO_HUMANA_AUSENTE",
            "say who approved (the person)",
            path,
            "Ask the user and record their name and answer",
        ));
    }
    let low = name.to_lowercase();
    if low == agent.trim().to_lowercase()
        || AGENTS.contains(&low.as_str())
        || ["kg-", "kg_", "gpt-", "claude-"]
            .iter()
            .any(|p| low.starts_with(p))
    {
        return Err(err(
            "APROVACAO_NAO_HUMANA",
            format!("'{name}' is an agent: the approval must come from a person"),
            path,
            "Show the revision to the user and ask for the decision; the orchestrator does not approve",
        ));
    }
    let phrase = confirmation.unwrap_or("").trim().to_string();
    if phrase.chars().count() < 2 {
        return Err(err(
            "APROVACAO_SEM_CONFIRMACAO",
            "record the person's answer in 'confirmacao'",
            "confirmacao",
            "Copy what the user answered when approving",
        ));
    }
    require_no_secret(&json!({"texto": phrase}), "confirmation")?;
    Ok((name, phrase.chars().take(1000).collect()))
}

/// Short notation; a plain path of an existing workspace file counts as `codigo:workspace:<path>`.
fn source_text(root: &Path, text: &str) -> Result<Source> {
    let kind = text.split(':').next().unwrap_or("");
    let known = [
        "codigo",
        "doc",
        "pesquisa",
        "conversa",
        "code",
        "research",
        "conversation",
    ];
    let mut t = text.to_string();
    if !known.contains(&kind) {
        let last = text.rsplit(':').next().unwrap_or("");
        let (path, lines) = if !last.is_empty()
            && last.replace('-', "").chars().all(|c| c.is_ascii_digit())
            && text.contains(':')
        {
            let (p, l) = text.rsplit_once(':').unwrap();
            (p.to_string(), l.to_string())
        } else {
            (text.to_string(), String::new())
        };
        let target = root.join(&path);
        let canon_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        if target.is_file()
            && target
                .canonicalize()
                .is_ok_and(|p| p.starts_with(&canon_root) && p != canon_root)
        {
            t = format!("codigo:workspace:{path}")
                + &if lines.is_empty() {
                    String::new()
                } else {
                    format!(":{lines}")
                };
        }
    }
    sources::parse_short(&t)
}

fn normalize_sources(root: &Path, list: &[Value], now: Timestamp) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for (i, f) in list.iter().enumerate() {
        let parsed = match f {
            Value::String(t) => source_text(root, t),
            Value::Object(o) => {
                let mut o = o.clone();
                for k in ["hash", "commit", "em"] {
                    o.remove(k);
                }
                sources::from_legacy(&Value::Object(o))
            }
            _ => Err(KgError::invalid("invalid source")),
        };
        let normalized = parsed.and_then(|p| sources::normalize(root, &p, now)).map_err(|e| {
            err(
                "EVIDENCIA_FONTE_INVALIDA",
                e.message,
                &format!("fontes[{i}]"),
                "Cite an existing file: a path relative to the workspace, codigo:<repo>:<path>[:N-M] or doc:<path>",
            )
        })?;
        out.push(sources::to_legacy(&normalized));
    }
    Ok(out)
}

fn random_hex() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seed = format!(
        "{:?}{}{}",
        std::time::SystemTime::now(),
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    super::model::sha(&seed)[7..15].to_string()
}

/// Runs a test command (argument list, no shell) inside the workspace and returns
/// `{codigoSaida, saida, comando, resultado}`. The output keeps the last [`OUTPUT_MAX`] characters and is replaced
/// when it looks like a secret.
pub fn run_command(
    root: &Path,
    command: &[String],
    dir: Option<&str>,
    timeout: std::time::Duration,
) -> Result<Value> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Some((program, args)) = command.split_first() else {
        return Err(err(
            "EVIDENCIA_INCOMPLETA",
            "give the command after '--'",
            "comando",
            "",
        ));
    };
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let cwd = match dir {
        Some(d) if !d.is_empty() => {
            let joined = root.join(d);
            // resolve `..` lexically when the directory does not exist (so it cannot be used to leave the workspace)
            joined.canonicalize().unwrap_or_else(|_| {
                let mut out = std::path::PathBuf::new();
                for c in joined.components() {
                    match c {
                        std::path::Component::ParentDir => {
                            out.pop();
                        }
                        other => out.push(other),
                    }
                }
                out
            })
        }
        _ => root.clone(),
    };
    if !cwd.starts_with(&root) {
        return Err(err(
            "CAMINHO_INVALIDO",
            "the test directory must be inside the workspace",
            "dir",
            "",
        ));
    }
    let (code, mut out) = match Command::new(program)
        .args(args)
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Err(e) => (-1, format!("failed to run: {e}")),
        Ok(mut child) => {
            let read = |mut pipe: Box<dyn Read + Send>| {
                std::thread::spawn(move || {
                    let mut buf = Vec::new();
                    let _ = pipe.read_to_end(&mut buf);
                    String::from_utf8_lossy(&buf).into_owned()
                })
            };
            let stdout = read(Box::new(child.stdout.take().expect("piped")));
            let stderr = read(Box::new(child.stderr.take().expect("piped")));
            let started = std::time::Instant::now();
            let status = loop {
                match child.try_wait() {
                    Ok(Some(s)) => break Some(s),
                    Ok(None) if started.elapsed() >= timeout => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
                    Err(_) => break None,
                }
            };
            let (o, e) = (
                stdout.join().unwrap_or_default(),
                stderr.join().unwrap_or_default(),
            );
            match status {
                Some(s) => (
                    s.code().unwrap_or(-1),
                    if e.is_empty() { o } else { format!("{o}\n{e}") },
                ),
                None => (-1, format!("timed out after {}s", timeout.as_secs())),
            }
        }
    };
    let n = out.chars().count();
    out = out.chars().skip(n.saturating_sub(OUTPUT_MAX)).collect();
    if !secrets::scan(&json!({"saida": out})).is_empty() {
        out = "(output omitted: it contains what looks like a secret)".into();
    }
    Ok(json!({
        "codigoSaida": code, "saida": out, "comando": command.join(" "),
        "resultado": if code == 0 { "aprovado" } else { "falhou" },
    }))
}

/// Output of a test command run by the CLI (`kg change evidence -- <cmd>`).
pub struct Executed {
    pub exit_code: i32,
}

/// A validated evidence stamped with the evaluated revision.
#[allow(clippy::too_many_arguments)]
pub fn build_evidence(
    root: &Path,
    contract: &Value,
    state: &Value,
    data: &Value,
    by: &str,
    session: &str,
    now: Timestamp,
    executed: Option<&Executed>,
) -> Result<Value> {
    let applicable: Vec<String> = applicable_scenarios(contract)
        .iter()
        .map(|c| s(c, "ref").to_string())
        .collect();
    let r = data.get("cenario").and_then(Value::as_str).unwrap_or("");
    if !applicable.iter().any(|a| a == r) {
        let mut sorted = applicable.clone();
        sorted.sort();
        return Err(err(
            "CENARIO_NAO_APLICAVEL",
            format!(
                "scenario outside this revision: {:?}",
                data.get("cenario").cloned().unwrap_or(Value::Null)
            ),
            "cenario",
            &format!(
                "Use one of: {}",
                sorted
                    .iter()
                    .take(10)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    let kind = data
        .get("tipo")
        .and_then(Value::as_str)
        .filter(|k| KINDS.contains(k));
    let Some(kind) = kind else {
        return Err(err(
            "EVIDENCIA_INVALIDA",
            format!(
                "invalid kind: {:?}",
                data.get("tipo").cloned().unwrap_or(Value::Null)
            ),
            "tipo",
            &format!("Use: {}", KINDS.join(", ")),
        ));
    };
    let task = data
        .get("tarefa")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty());
    if let Some(t) = task
        && !arr(contract, "tarefas").iter().any(|x| s(x, "id") == t)
    {
        return Err(err(
            "EVIDENCIA_INVALIDA",
            format!("unknown task: {t}"),
            "tarefa",
            "",
        ));
    }
    let mut ev = Map::new();
    ev.insert("id".into(), format!("ev-{}", random_hex()).into());
    ev.insert("cenario".into(), r.into());
    ev.insert("tipo".into(), kind.into());
    ev.insert("revisao".into(), state["revisao"].clone());
    ev.insert("hash".into(), state["hash"].clone());
    ev.insert("por".into(), by.into());
    ev.insert("sessao".into(), session.into());
    ev.insert("em".into(), crate::time::format(now).into());
    ev.insert(
        "origem".into(),
        if executed.is_some() {
            "executado"
        } else {
            "declarado"
        }
        .into(),
    );
    if let Some(t) = task {
        ev.insert("tarefa".into(), t.into());
    }
    let mut texts = Map::new();
    for k in ["ambiente", "comando", "saida", "justificativa", "commit"] {
        match data.get(k) {
            None | Some(Value::Null) => {}
            Some(Value::String(v)) if v.is_empty() => {}
            Some(Value::String(v)) => {
                texts.insert(k.into(), v.clone().into());
            }
            Some(v) if super::model::truthy(Some(v)) => {
                return Err(err(
                    "EVIDENCIA_INVALIDA",
                    format!("'{k}' must be text"),
                    k,
                    "",
                ));
            }
            _ => {}
        }
    }
    if let Some(Value::String(out)) = texts.get("saida") {
        let n = out.chars().count();
        let tail: String = out.chars().skip(n.saturating_sub(OUTPUT_MAX)).collect();
        texts.insert("saida".into(), tail.into());
    }
    require_no_secret(&Value::Object(texts.clone()), "evidence")?;
    for (k, v) in &texts {
        ev.insert(k.clone(), v.clone());
    }
    let has = |k: &str| texts.get(k).is_some();
    if kind == "excecao" {
        if !has("justificativa") {
            return Err(err(
                "EVIDENCIA_INCOMPLETA",
                "an exception needs a justification",
                "justificativa",
                "",
            ));
        }
        let (name, phrase) = human_approval(
            data.get("aprovadoPor").and_then(Value::as_str),
            data.get("confirmacao").and_then(Value::as_str),
            by,
            "aprovadoPor",
        )?;
        ev.insert("aprovadoPor".into(), name.into());
        ev.insert("confirmacao".into(), phrase.into());
        ev.insert("resultado".into(), "excecao".into());
        return Ok(Value::Object(ev));
    }
    let result = data
        .get("resultado")
        .and_then(Value::as_str)
        .filter(|r| RESULTS.contains(r));
    let Some(result) = result else {
        return Err(err(
            "EVIDENCIA_INVALIDA",
            format!(
                "invalid result: {:?}",
                data.get("resultado").cloned().unwrap_or(Value::Null)
            ),
            "resultado",
            &format!("Use: {}", RESULTS.join(", ")),
        ));
    };
    ev.insert("resultado".into(), result.into());
    if !has("ambiente") {
        return Err(err(
            "EVIDENCIA_INCOMPLETA",
            "say which environment was evaluated",
            "ambiente",
            "E.g. local, ci",
        ));
    }
    let srcs = normalize_sources(root, arr(data, "fontes"), now)?;
    ev.insert("fontes".into(), srcs.clone().into());
    if kind == "teste" {
        if !has("comando") {
            return Err(err(
                "EVIDENCIA_INCOMPLETA",
                "a test evidence needs the command that ran",
                "comando",
                "",
            ));
        }
        if srcs.is_empty() && !has("commit") {
            return Err(err(
                "EVIDENCIA_INCOMPLETA",
                "cite the tested source (file/lines) or the commit",
                "fontes",
                "",
            ));
        }
    } else if !has("justificativa") || srcs.is_empty() {
        return Err(err(
            "EVIDENCIA_INCOMPLETA",
            "an inspection needs a justification and at least one source",
            if !has("justificativa") {
                "justificativa"
            } else {
                "fontes"
            },
            "",
        ));
    }
    if let Some(x) = executed {
        ev.insert("codigoSaida".into(), x.exit_code.into());
    }
    Ok(Value::Object(ev))
}

/// The evidences of a task; instead of stopping at the first error, returns all of them at once with the index.
#[allow(clippy::too_many_arguments)]
pub fn build_evidences(
    root: &Path,
    contract: &Value,
    state: &Value,
    list: &Value,
    task: &str,
    by: &str,
    session: &str,
    now: Timestamp,
) -> Result<Vec<Value>> {
    if !list.is_null() && !list.is_array() {
        return Err(err(
            "EVIDENCIA_INVALIDA",
            "evidencias must be a list",
            "evidencias",
            "",
        ));
    }
    let mut new = Vec::new();
    let mut errors = Vec::new();
    for (i, data) in list
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let r = match data.as_object() {
            None => Err(err(
                "EVIDENCIA_INVALIDA",
                "each evidence is an object",
                "",
                "",
            )),
            Some(o) => {
                let mut o = o.clone();
                o.insert("tarefa".into(), task.into());
                build_evidence(
                    root,
                    contract,
                    state,
                    &Value::Object(o),
                    by,
                    session,
                    now,
                    None,
                )
            }
        };
        match r {
            Ok(ev) => new.push(ev),
            Err(e) => {
                let path = format!("evidencias[{i}]")
                    + &e.path
                        .as_deref()
                        .filter(|p| !p.is_empty())
                        .map(|p| format!(".{p}"))
                        .unwrap_or_default();
                errors.push(json!({"code": e.code, "message": e.message, "hint": e.hint.unwrap_or_default(), "path": path}));
            }
        }
    }
    super::model::refuse(&errors)?;
    Ok(new)
}

/// Why a source of the evidence no longer matches the disk, if it does not.
pub fn sources_changed(root: &Path, ev: &Value) -> Option<String> {
    for f in arr(ev, "fontes") {
        let Ok(src) = sources::from_legacy(f) else {
            continue;
        };
        if !src.is_local() {
            continue;
        }
        let state = match sources::verify(root, &src) {
            sources::SourceState::Changed => "alterada",
            sources::SourceState::Removed => "removida",
            sources::SourceState::Unavailable => "indisponivel",
            _ => continue,
        };
        return Some(format!(
            "fonte {state}: {}:{}",
            src.repo.as_deref().unwrap_or("workspace"),
            src.path.as_deref().unwrap_or("")
        ));
    }
    None
}

/// Traceability and conformance matrix of the current revision.
pub fn matrix(root: &Path, contract: &Value, state: &Value) -> Value {
    let mut rows = Vec::new();
    let evidences = arr(state, "evidencias");
    for item in applicable_scenarios(contract) {
        let r = s(&item, "ref");
        let all: Vec<&Value> = evidences.iter().filter(|e| s(e, "cenario") == r).collect();
        let current: Vec<&Value> = all
            .iter()
            .copied()
            .filter(|e| e["revisao"] == state["revisao"] && e["hash"] == state["hash"])
            .collect();
        let mut latest: Vec<((String, Value, Value), &Value)> = Vec::new();
        for e in &current {
            if s(e, "tipo") != "excecao" {
                let k = (
                    s(e, "tipo").to_string(),
                    e.get("ambiente").cloned().unwrap_or(Value::Null),
                    e.get("comando").cloned().unwrap_or(Value::Null),
                );
                match latest.iter_mut().find(|(x, _)| *x == k) {
                    Some(slot) => slot.1 = e,
                    None => latest.push((k, e)),
                }
            }
        }
        let mut valid: Vec<&Value> = Vec::new();
        let mut stale: Vec<(&Value, String)> = Vec::new();
        for (_, e) in &latest {
            match sources_changed(root, e) {
                Some(why) => stale.push((e, why)),
                None => valid.push(e),
            }
        }
        // A proof whose source changed must be redone unless a valid proof of this revision was recorded after it.
        let superseded: Vec<String> = stale
            .iter()
            .filter(|(e, _)| valid.iter().any(|v| s(v, "em") > s(e, "em")))
            .map(|(e, _)| s(e, "id").to_string())
            .collect();
        stale.retain(|(e, _)| !superseded.iter().any(|x| x == s(e, "id")));
        let (status, reason): (&str, Option<String>) =
            if valid.iter().any(|e| s(e, "resultado") == "falhou") {
                (
                    "falhou",
                    Some("há resultado de verificação com falha".into()),
                )
            } else if let Some((_, why)) = stale.first() {
                ("desatualizado", Some(why.clone()))
            } else if !valid.is_empty() {
                ("aprovado", None)
            } else if all.iter().any(|e| s(e, "tipo") != "excecao") {
                (
                    "desatualizado",
                    Some("as evidências são de outra revisão".into()),
                )
            } else {
                ("nao-verificado", Some("sem evidência".into()))
            };
        let exception = current.iter().rev().find(|e| s(e, "tipo") == "excecao");
        let mut row = Map::new();
        row.insert("ref".into(), r.into());
        row.insert("requisito".into(), item["requisito"].clone());
        row.insert("delta".into(), item["delta"].clone());
        row.insert(
            "obrigatorio".into(),
            item["cenario"]
                .get("obrigatorio")
                .and_then(Value::as_bool)
                .unwrap_or(true)
                .into(),
        );
        row.insert("estado".into(), status.into());
        row.insert(
            "tarefas".into(),
            json!(
                arr(contract, "tarefas")
                    .iter()
                    .filter(|t| strs(t, "cenarios").iter().any(|c| c == r))
                    .map(|t| s(t, "id"))
                    .collect::<Vec<_>>()
            ),
        );
        let evs: Vec<Value> = all
            .iter()
            .map(|e| {
                let mut m = Map::new();
                for k in [
                    "id",
                    "tipo",
                    "resultado",
                    "por",
                    "em",
                    "revisao",
                    "origem",
                    "ambiente",
                    "comando",
                    "fontes",
                ] {
                    if let Some(v) = e.get(k) {
                        m.insert(k.into(), v.clone());
                    }
                }
                if superseded.iter().any(|x| x == s(e, "id")) {
                    m.insert("superada".into(), true.into());
                }
                Value::Object(m)
            })
            .collect();
        row.insert("evidencias".into(), evs.into());
        if let Some(why) = reason {
            row.insert("motivo".into(), why.into());
        }
        if let Some(x) = exception
            && matches!(status, "nao-verificado" | "desatualizado")
        {
            let mut m = Map::new();
            for k in ["id", "justificativa", "aprovadoPor", "confirmacao", "em"] {
                m.insert(k.into(), x.get(k).cloned().unwrap_or(Value::Null));
            }
            row.insert("excecao".into(), Value::Object(m));
        }
        rows.push(Value::Object(row));
    }
    let pending: Vec<&str> = arr(contract, "tarefas")
        .iter()
        .filter(|t| {
            t.get("obrigatoria")
                .and_then(Value::as_bool)
                .unwrap_or(true)
                && state["tarefas"].get(s(t, "id")).map(|x| s(x, "status")) != Some("concluida")
        })
        .map(|t| s(t, "id"))
        .collect();
    let no_proof: Vec<&str> = rows
        .iter()
        .filter(|x| {
            x["obrigatorio"] == true && s(x, "estado") != "aprovado" && x.get("excecao").is_none()
        })
        .map(|x| s(x, "ref"))
        .collect();
    let mut summary = Map::new();
    for st in STATES {
        summary.insert(
            (*st).into(),
            rows.iter().filter(|x| s(x, "estado") == *st).count().into(),
        );
    }
    summary.insert(
        "excecoes".into(),
        rows.iter()
            .filter(|x| x.get("excecao").is_some())
            .count()
            .into(),
    );
    let verifiable = pending.is_empty() && no_proof.is_empty();
    json!({
        "change": s(contract, "id"), "revisao": state["revisao"], "hash": state["hash"], "cenarios": rows, "resumo": summary,
        "tarefasPendentes": pending, "semProva": no_proof, "verificavel": verifiable,
    })
}

// ------------------------------------------------------------------ traceability and drift

/// `{requirement: {change, em, nos, fontes}}` recorded when archiving: what proved and implements each requirement.
pub fn consolidated_trace(
    root: &Path,
    contract: &Value,
    state: &Value,
    graph: &Graph,
    now: &str,
) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for d in arr(contract, "deltas") {
        if s(d, "operacao") == "remover" {
            continue;
        }
        let r = requirement_ref(s(d, "capacidade"), s(d, "requisito"));
        let content = d.get("conteudo").cloned().unwrap_or(json!({}));
        let mut all: Vec<Source> = Vec::new();
        for t in strs(&content, "fontes") {
            if let Ok(parsed) = sources::parse_short(&t) {
                // a future or missing source is recorded without a hash
                all.push(sources::normalize(root, &parsed, crate::time::now()).unwrap_or(parsed));
            }
        }
        for e in arr(state, "evidencias") {
            if s(e, "cenario").starts_with(&format!("{r}#"))
                && e["revisao"] == state["revisao"]
                && s(e, "tipo") != "excecao"
            {
                all.extend(
                    arr(e, "fontes")
                        .iter()
                        .filter_map(|f| sources::from_legacy(f).ok()),
                );
            }
        }
        for n in strs(&content, "nos") {
            if let Some(node) = graph.nodes.iter().find(|x| x.id == n) {
                all.extend(node.sources.iter().filter(|f| f.is_local()).cloned());
            }
        }
        let merged: Vec<Value> = sources::merge(&[], &all)
            .iter()
            .map(sources::to_legacy)
            .collect();
        out.push((r, json!({"change": s(contract, "id"), "em": now, "nos": strs(&content, "nos"), "fontes": merged})));
    }
    out
}

/// Divergences between the current specs and the sources linked to them. Reports only; never edits a requirement.
pub fn drift(
    root: &Path,
    specs: &super::model::Specs,
    trace: &Value,
    graph: &Graph,
    now: Timestamp,
) -> Value {
    let mut found = Vec::new();
    let mut caps: Vec<&String> = specs.keys().collect();
    caps.sort();
    for cap in caps {
        let spec = &specs[cap.as_str()];
        for r in arr(spec, "requisitos") {
            let rr = requirement_ref(cap, s(r, "id"));
            let trail = trace.get(&rr).cloned().unwrap_or(json!({}));
            let mut srcs: Vec<Source> = arr(&trail, "fontes")
                .iter()
                .filter_map(|f| sources::from_legacy(f).ok())
                .collect();
            let mut ids = strs(r, "nos");
            ids.extend(strs(&trail, "nos"));
            let mut seen_ids = std::collections::HashSet::new();
            ids.retain(|x| seen_ids.insert(x.clone()));
            for nid in ids {
                let Some(node) = graph.nodes.iter().find(|n| n.id == nid) else {
                    found.push(json!({"requisito": rr, "tipo": "divergencia", "contexto": format!("nó ligado removido: {nid}"), "acao": "Religue o requisito por uma Change ou restaure o nó"}));
                    continue;
                };
                let st = lifecycle::effective_status(&node.cycle, now);
                if matches!(st, Status::Suspect | Status::Obsolete) {
                    found.push(json!({"requisito": rr, "tipo": "suspeita", "contexto": format!("nó ligado {nid} está {}", node.cycle.status.as_str()),
                        "acao": "Confira a fonte do nó e revalide-o antes de confiar no requisito"}));
                }
                srcs.extend(node.sources.iter().cloned());
            }
            let mut seen = std::collections::HashSet::new();
            for f in srcs {
                if !f.is_local() || f.hash.is_none() {
                    continue;
                }
                let key = (
                    f.repo.clone(),
                    f.path.clone(),
                    format!("{:?}", f.lines),
                    f.hash.clone(),
                );
                if !seen.insert(key) {
                    continue;
                }
                let state = match sources::verify(root, &f) {
                    sources::SourceState::Changed => "alterada",
                    sources::SourceState::Removed => "removida",
                    sources::SourceState::Unavailable => "indisponivel",
                    _ => continue,
                };
                let by = trail
                    .get("change")
                    .and_then(Value::as_str)
                    .map(|c| format!(" (consolidado pela Change {c})"))
                    .unwrap_or_default();
                found.push(json!({
                    "requisito": rr, "nome": r["nome"], "revisao": r["revisao"],
                    "tipo": if state == "indisponivel" { "suspeita" } else { "divergencia" },
                    "fonte": format!("{}:{}", f.repo.as_deref().unwrap_or("workspace"), f.path.as_deref().unwrap_or("")), "linhas": f.lines, "situacao": state,
                    "contexto": format!("fonte ligada ao requisito está {state}{by}"),
                    "acao": "Compare o código com o requisito: se o comportamento mudou de propósito, abra uma Change; se não, corrija o código. A spec não é reescrita automaticamente",
                }));
            }
        }
    }
    let total: usize = specs.values().map(|sp| arr(sp, "requisitos").len()).sum();
    let mut untraced: Vec<String> = specs
        .iter()
        .flat_map(|(cap, sp)| arr(sp, "requisitos").iter().map(move |r| (cap, r)))
        .filter(|(cap, r)| {
            arr(r, "nos").is_empty()
                && trace
                    .get(requirement_ref(cap, s(r, "id")))
                    .map(|t| arr(t, "fontes").is_empty())
                    .unwrap_or(true)
        })
        .map(|(cap, r)| requirement_ref(cap, s(r, "id")))
        .collect();
    untraced.sort();
    json!({"achados": found, "requisitos": total, "semRastreio": untraced})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.rs"), "fn a() {}\n").unwrap();
        d
    }

    fn source(root: &Path, file: &str) -> Value {
        let hash = sources::file_hash(&root.join(file), None).unwrap();
        json!({"tipo": "codigo", "repo": "workspace", "caminho": file, "hash": hash})
    }

    /// Ports `EvidenciaSuperadaTest`: the evidence whose source aged is replaced when a valid one is newer.
    fn aged(root: &Path) {
        std::fs::write(root.join("old.rs"), "fn old() {}\n").unwrap();
    }

    fn age(root: &Path) {
        std::fs::write(root.join("old.rs"), "fn old() { changed }\n").unwrap();
    }

    #[test]
    fn aged_with_a_newer_valid_proof_passes() {
        let d = tmp();
        aged(d.path());
        let stale_source = source(d.path(), "old.rs");
        age(d.path());
        let contract = json!({"id": "c", "deltas": [{"id": "d", "capacidade": "x/y", "operacao": "adicionar", "requisito": "r",
            "conteudo": {"enunciado": "DEVE", "cenarios": [{"id": "s", "nome": "S", "passos": []}]}}], "tarefas": []});
        let ev = |id: &str, cmd: &str, res: &str, at: &str, src: Value| {
            json!({"id": id, "cenario": "x/y#r#s", "tipo": "teste", "resultado": res, "revisao": 1, "hash": "h",
                "em": at, "ambiente": "local", "comando": cmd, "fontes": [src]})
        };
        let line = |evs: Vec<Value>| {
            matrix(
                d.path(),
                &contract,
                &json!({"revisao": 1, "hash": "h", "evidencias": evs}),
            )["cenarios"][0]
                .clone()
        };
        let fresh = source(d.path(), "a.rs");
        // newer valid proof supersedes the aged one
        let l = line(vec![
            ev(
                "ev-velha",
                "cargo test antigo",
                "aprovado",
                "2026-01-01T00:00:00Z",
                stale_source.clone(),
            ),
            ev(
                "ev-nova",
                "cargo test novo",
                "aprovado",
                "2026-01-02T00:00:00Z",
                fresh.clone(),
            ),
        ]);
        assert_eq!(l["estado"], "aprovado");
        assert!(l.get("motivo").is_none(), "{l}");
        let marks: Vec<(String, bool)> = l["evidencias"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["id"].as_str().unwrap().into(),
                    e.get("superada").and_then(Value::as_bool).unwrap_or(false),
                )
            })
            .collect();
        assert_eq!(
            marks,
            [
                ("ev-velha".to_string(), true),
                ("ev-nova".to_string(), false)
            ]
        );
        // an older valid proof does not
        let l = line(vec![
            ev(
                "ev-valida",
                "cargo test outro",
                "aprovado",
                "2026-01-01T00:00:00Z",
                fresh.clone(),
            ),
            ev(
                "ev-velha",
                "cargo test antigo",
                "aprovado",
                "2026-01-02T00:00:00Z",
                stale_source.clone(),
            ),
        ]);
        assert_eq!(l["estado"], "desatualizado");
        assert!(l["motivo"].as_str().unwrap().contains("old.rs"), "{l}");
        assert!(
            !l["evidencias"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e.get("superada") == Some(&json!(true)))
        );
        // only the aged one
        let l = line(vec![ev(
            "ev-velha",
            "x",
            "aprovado",
            "2026-01-01T00:00:00Z",
            stale_source.clone(),
        )]);
        assert_eq!(l["estado"], "desatualizado");
        assert_eq!(l["evidencias"].as_array().unwrap().len(), 1);
        // a valid failure prevails, whichever came first
        let l = line(vec![
            ev(
                "ev-velha",
                "x",
                "aprovado",
                "2026-01-01T00:00:00Z",
                stale_source.clone(),
            ),
            ev(
                "ev-falha",
                "y",
                "falhou",
                "2026-01-02T00:00:00Z",
                fresh.clone(),
            ),
        ]);
        assert_eq!(l["estado"], "falhou");
        let l = line(vec![
            ev("ev-falha", "y", "falhou", "2026-01-01T00:00:00Z", fresh),
            ev(
                "ev-velha",
                "x",
                "aprovado",
                "2026-01-02T00:00:00Z",
                stale_source,
            ),
        ]);
        assert_eq!(l["estado"], "falhou");
    }

    #[test]
    fn commands_run_inside_the_workspace_and_hide_secrets() {
        let d = tmp();
        let r = |cmd: &[&str], dir: Option<&str>| {
            run_command(
                d.path(),
                &cmd.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                dir,
                std::time::Duration::from_secs(20),
            )
        };
        assert_eq!(
            r(&["true"], Some("../..")).unwrap_err().code,
            "CAMINHO_INVALIDO"
        );
        assert_eq!(
            r(&["true"], Some("a/../../x")).unwrap_err().code,
            "CAMINHO_INVALIDO"
        );
        let token = format!("ghp_{}", "abcdefghijklmnopqrstuvwxyz0123456789");
        let out = r(&["sh", "-c", &format!("echo token={token}")], None).unwrap();
        assert!(!out["saida"].as_str().unwrap().contains("ghp_abc"), "{out}");
        assert_eq!(
            r(&["comando-que-nao-existe"], None).unwrap()["resultado"],
            "falhou"
        );
        let ok = r(&["sh", "-c", "echo oi; echo erro >&2; exit 0"], None).unwrap();
        assert_eq!(
            (ok["codigoSaida"].as_i64(), ok["resultado"].as_str()),
            (Some(0), Some("aprovado"))
        );
        assert_eq!(ok["saida"], "oi\n\nerro\n");
        assert_eq!(r(&["sh", "-c", "exit 3"], None).unwrap()["codigoSaida"], 3);
        assert_eq!(r(&[], None).unwrap_err().code, "EVIDENCIA_INCOMPLETA");
        let slow = run_command(
            d.path(),
            &["sleep".into(), "5".into()],
            None,
            std::time::Duration::from_millis(100),
        )
        .unwrap();
        assert_eq!(slow["codigoSaida"], -1);
        assert!(slow["saida"].as_str().unwrap().contains("timed out"));
    }
}
