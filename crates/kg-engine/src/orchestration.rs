//! Orchestration: DAG, delegation through the harness's native mechanism, leases, resumption and bounded escalation
//! (port of the legacy `normas/orquestracao.py` and `normas/fases.py`).
//!
//! The kg does not run models. It tells the orchestrator what is ready, with which agent and profile, records the
//! dispatch with a lease, receives the result with the configuration that really ran (or the statement that it cannot
//! be confirmed) and keeps work from being repeated without reconciling the real state. Nothing here grants approval
//! or marks verification.
//!
//! Every write is one `Kg::changes_write` transaction, so two simultaneous dispatches of the same task end with one
//! lease: the loser retries over the winner's revision and finds the lease. What is persisted and what goes on the
//! wire keeps the legacy Portuguese names (`despachada`, `lease`, `tentativas`, `perfilSolicitado`, ...).

use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use kg_core::norms::conformance;
use kg_core::norms::model::{self, arr, s, strs, truthy};
use kg_core::time::{self, Timestamp};
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::changes::{
    Tx, err, pending_dependencies, require_approval, require_revision, task_of, with,
};
use crate::harness::adapters::{Adapters, Scope};
use crate::harness::capabilities::{self, Capabilities, RoleEntry};
use crate::harness::config::Escalation;
use crate::harness::check_harness;
use crate::{Kg, Result, WriteMeta};

pub const RESULTS: [&str; 3] = ["concluida", "falhou", "bloqueada"];
pub const CAUSES: [&str; 5] = ["complexidade", "configuracao", "teste", "ambiente", "outro"];
const EFFORTS: [&str; 8] = [
    "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
];
/// Default lease length, in minutes.
pub const LEASE_MINUTES: i64 = 60;
const MAX_LEASE_MINUTES: i64 = 24 * 60;

/// A "source" that is the request itself or the agent's report about itself does not measure what ran.
static WORTHLESS_SOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)perfil|despacho|solicitad|pedido|configurad|kg:config|comoDelegar|lease|pacote|relatad[oa] pel|autorrelato|pr[oó]prio contexto|self[- ]report",
    )
    .unwrap()
});
/// `(F2 Operação universal)`: the only mention that gives a Change its phase.
static PHASE_MENTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\((F\d+)\s+([^()\n]{1,120})\)").unwrap());

const MECHANISM_CLAUDE: &str = "Use a ferramenta Agent com subagent_type='{agente}' e o pacote como prompt (não passe 'model' nem 'effort': o perfil é o do agente).";
const MECHANISM_CODEX: &str = "Chame spawn_agent com agent_type='{agente}' e o pacote como mensagem, sem sobrescrever modelo nem esforço; use um contexto novo (sem copiar o histórico completo).";
// OpenCode 2.4.2: without `model` the subagent uses the agent's model but loses the variant (it runs as 'default')
const MECHANISM_OPENCODE: &str = "Use a ferramenta subagent com agent='{agente}', o pacote em prompt e model='{modelo}' (é o perfil que o usuário configurou em kg:config; não use outro). O subagente roda em segundo plano: espere o <background-result> antes de registrar o resultado.";

/// How the orchestrator hands the package to the agent, in the harness's own terms.
pub fn how_to_delegate(harness: &str, agent: &str, profile: &Value) -> String {
    let mut model = format!("{}/{}", s(profile, "provedor"), s(profile, "modelo"));
    if truthy(profile.get("esforco")) {
        model.push('#');
        model.push_str(s(profile, "esforco"));
    }
    let template = match harness {
        "claude" => MECHANISM_CLAUDE,
        "codex" => MECHANISM_CODEX,
        _ => MECHANISM_OPENCODE,
    };
    template
        .replace("{agente}", agent)
        .replace("{modelo}", &model)
}

// ------------------------------------------------------------------ scope and readiness

fn parts(scope: &str) -> Vec<&str> {
    scope
        .trim()
        .trim_end_matches('/')
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

fn fixed_prefix<'a>(parts: &[&'a str]) -> Vec<&'a str> {
    parts
        .iter()
        .copied()
        .take_while(|p| !p.contains(['*', '?', '[']))
        .collect()
}

/// One element of a compiled glob (`fnmatch` semantics: `*` also crosses `/`).
enum Glob {
    Star,
    Any,
    Literal(char),
    Set(bool, Vec<(char, char)>),
}

fn compile_glob(pattern: &str) -> Vec<Glob> {
    let p: Vec<char> = pattern.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < p.len() {
        let c = p[i];
        i += 1;
        match c {
            '*' => {
                if !matches!(out.last(), Some(Glob::Star)) {
                    out.push(Glob::Star);
                }
            }
            '?' => out.push(Glob::Any),
            '[' => {
                let mut j = i;
                if j < p.len() && p[j] == '!' {
                    j += 1;
                }
                if j < p.len() && p[j] == ']' {
                    j += 1;
                }
                while j < p.len() && p[j] != ']' {
                    j += 1;
                }
                if j >= p.len() {
                    out.push(Glob::Literal('['));
                    continue;
                }
                let mut body = &p[i..j];
                let negate = body.first() == Some(&'!');
                if negate {
                    body = &body[1..];
                }
                let mut ranges = Vec::new();
                let mut k = 0;
                while k < body.len() {
                    if k + 2 < body.len() && body[k + 1] == '-' {
                        ranges.push((body[k], body[k + 2]));
                        k += 3;
                    } else {
                        ranges.push((body[k], body[k]));
                        k += 1;
                    }
                }
                out.push(Glob::Set(negate, ranges));
                i = j + 1;
            }
            other => out.push(Glob::Literal(other)),
        }
    }
    out
}

/// Python's `fnmatch.fnmatchcase`.
pub fn fnmatch(name: &str, pattern: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let glob = compile_glob(pattern);
    let one = |g: &Glob, c: char| match g {
        Glob::Any => true,
        Glob::Literal(l) => *l == c,
        Glob::Set(negate, ranges) => ranges.iter().any(|(a, b)| *a <= c && c <= *b) != *negate,
        Glob::Star => false,
    };
    let (mut n, mut g) = (0, 0);
    let mut back: Option<(usize, usize)> = None;
    while n < name.len() {
        if g < glob.len() && matches!(glob[g], Glob::Star) {
            back = Some((g, n));
            g += 1;
        } else if g < glob.len() && one(&glob[g], name[n]) {
            n += 1;
            g += 1;
        } else if let Some((bg, bn)) = back {
            back = Some((bg, bn + 1));
            g = bg + 1;
            n = bn + 1;
        } else {
            return false;
        }
    }
    while g < glob.len() && matches!(glob[g], Glob::Star) {
        g += 1;
    }
    g == glob.len()
}

/// Can two scopes (lists of paths or patterns) touch the same resource? No scope means exclusive.
pub fn scopes_collide(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return true;
    }
    for x in a {
        for y in b {
            let (px, py) = (parts(x), parts(y));
            let (fx, fy) = (fixed_prefix(&px), fixed_prefix(&py));
            if fx.len() == px.len() && fy.len() == py.len() {
                let n = px.len().min(py.len());
                if px[..n] == py[..n] {
                    return true;
                }
                continue;
            }
            if fnmatch(&px.join("/"), &py.join("/")) || fnmatch(&py.join("/"), &px.join("/")) {
                return true;
            }
            let n = fx.len().min(fy.len());
            if fx[..n] == fy[..n] {
                return true; // a pattern that reaches the same tree: when in doubt, serialize
            }
        }
    }
    false
}

fn expired(lease: &Value, now: Timestamp) -> bool {
    // a lease whose expiry cannot be read counts as expired: the safe side is to reconcile
    time::parse(s(lease, "expira")).map(|t| t <= now).unwrap_or(true)
}

/// What a harness needs to delegate: the adapters (configuration and generated agents) and the directory of the
/// project's files.
struct Context<'a> {
    adapters: &'a Adapters,
    project: &'a str,
    directory: &'a Path,
}

/// The outcome of checking that a harness can delegate to a level.
pub struct DelegationCheck {
    pub profile: Option<RoleEntry>,
    pub agent: String,
    pub problems: Vec<String>,
}

fn check_delegation(
    ctx: &Context,
    harness: &str,
    level: &str,
    caps: &Capabilities,
) -> Result<DelegationCheck> {
    let agent = crate::harness::adapters::agent_name(level);
    let refuse = |problem: String| DelegationCheck {
        profile: None,
        agent: agent.clone(),
        problems: vec![problem],
    };
    if !caps.installed {
        return Ok(refuse(format!(
            "{harness} não está instalado nesta máquina"
        )));
    }
    if !caps.delegation.supported {
        return Ok(refuse(format!(
            "{harness} não oferece delegação para agentes configurados"
        )));
    }
    let roles = ctx
        .adapters
        .config()
        .resolve(harness, Some(ctx.project), None)?;
    let Some(profile) = roles.get(level) else {
        return Ok(refuse(format!(
            "sem perfil configurado para '{level}' em {harness} (abra kg:config)"
        )));
    };
    let entry = profile.entry.clone();
    let mut problems: Vec<String> = capabilities::validate_role(caps, &entry, &format!("{harness}.{level}"))
        .0
        .into_iter()
        .map(|p| p.message)
        .collect();
    let (relative, expected) = ctx.adapters.agent(harness, level, &entry);
    let of_project = ctx
        .adapters
        .base(harness, Scope::Project, Some(ctx.directory))?
        .join(&relative);
    let of_user = ctx.adapters.base(harness, Scope::User, None)?.join(&relative);
    // Codex ignores the project folder until it is trusted: there the file does not count
    let ignored = harness == "codex"
        && of_project.is_file()
        && !capabilities::codex_trusts(ctx.adapters.env(), ctx.directory);
    let candidates = if ignored {
        vec![of_user]
    } else {
        vec![of_project.clone(), of_user]
    };
    // the project's file takes precedence in the harness
    let installed = candidates.into_iter().find(|c| c.is_file());
    match installed {
        None if ignored => problems.push(format!(
            "o Codex ignora {}: o projeto não é confiável (confie nele no Codex, ou aplique no escopo do usuário)",
            of_project.display()
        )),
        None => problems.push(format!(
            "agente {agent} não instalado (kg config aplicar --harness {harness})"
        )),
        Some(file) => {
            let text = std::fs::read(&file)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            if text != expected {
                problems.push(format!(
                    "o agente em {} difere do perfil configurado: aplique a configuração de novo",
                    file.display()
                ));
            }
        }
    }
    Ok(DelegationCheck {
        profile: Some(entry),
        agent,
        problems,
    })
}

/// Why the Change cannot delegate at all, if it cannot.
fn change_situation(c: &Value) -> Option<String> {
    let state = s(&c["estado"], "estado");
    if state != "em-implementacao" {
        return Some(format!(
            "a Change está '{state}': aprove e inicie a implementação antes de delegar"
        ));
    }
    require_approval(c).err().map(|e| e.message)
}

struct Calculation {
    ready: Vec<Value>,
    running: Vec<Value>,
    blocked: Vec<Value>,
    done: Vec<String>,
}

fn scope_of(t: &Value) -> Vec<String> {
    strs(t, "escopo")
}

/// Sorts the tasks of `tasks` into ready / running / blocked / done.
fn calculate(
    ctx: &Context,
    c: &Value,
    tasks: &[Value],
    harness: &str,
    parallelism: i64,
    now: Timestamp,
) -> Result<Calculation> {
    let state = &c["estado"];
    let (mut running, mut blocked, mut done, mut candidates) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for t in tasks {
        let tid = s(t, "id");
        let op = &state["tarefas"][tid];
        let status = op.get("status").and_then(Value::as_str).unwrap_or("pendente");
        if status == "concluida" {
            done.push(tid.to_string());
        } else if truthy(op.get("lease")) {
            let lease = &op["lease"];
            let stale = expired(lease, now) || status == "reconciliar";
            let item = json!({"tarefa": tid, "agente": lease["agente"], "harness": lease["harness"],
                              "expira": lease["expira"], "reconciliar": stale});
            if stale {
                blocked.push(with(
                    item,
                    "motivo",
                    "lease vencido ou sessão interrompida: reconcilie antes de repetir",
                ));
            } else {
                running.push(item);
            }
        } else if !pending_dependencies(c, t).is_empty() {
            let missing = pending_dependencies(c, t);
            blocked.push(json!({"tarefa": tid, "motivo": format!("depende de: {}", missing.join(", "))}));
        } else if status == "bloqueada" || status == "reconciliar" {
            let reason = match op.get("nota").and_then(Value::as_str).filter(|n| !n.is_empty()) {
                Some(n) => n.to_string(),
                None => format!("estado '{status}'"),
            };
            blocked.push(json!({"tarefa": tid, "motivo": reason}));
        } else if status == "em-andamento" {
            blocked.push(json!({"tarefa": tid, "motivo": "marcada em andamento fora do orquestrador"}));
        } else if !truthy(op.get("nivel")) {
            blocked.push(json!({"tarefa": tid, "motivo": "sem classificação"}));
        } else {
            candidates.push(t);
        }
    }
    let running_ids: Vec<String> = running.iter().map(|x| s(x, "tarefa").to_string()).collect();
    let stale_ids: Vec<String> = blocked
        .iter()
        .filter(|x| x.get("reconciliar") == Some(&Value::Bool(true)))
        .map(|x| s(x, "tarefa").to_string())
        .collect();
    let mut taken: Vec<Vec<String>> = tasks
        .iter()
        .filter(|t| running_ids.iter().any(|r| r == s(t, "id")))
        .map(|t| scope_of(t))
        .collect();
    taken.extend(
        tasks
            .iter()
            .filter(|t| stale_ids.iter().any(|r| r == s(t, "id")))
            .map(|t| scope_of(t)),
    );
    let caps = if candidates.is_empty() {
        None
    } else {
        Some(capabilities::discover(
            ctx.adapters.env(),
            harness,
            Some(ctx.directory),
            false,
        )?)
    };
    let mut ready: Vec<Value> = Vec::new();
    for t in candidates {
        let tid = s(t, "id");
        let level = s(&state["tarefas"][tid], "nivel").to_string();
        let check = check_delegation(ctx, harness, &level, caps.as_ref().expect("discovered"))?;
        if !check.problems.is_empty() {
            blocked.push(json!({"tarefa": tid, "nivel": level, "agente": check.agent, "delegacao": true,
                "motivo": format!("delegação incompatível: {}", check.problems.join("; "))}));
            continue;
        }
        if (ready.len() + running.len()) as i64 >= parallelism {
            blocked.push(json!({"tarefa": tid, "motivo": format!("limite de paralelismo ({parallelism})"), "aguarda": true}));
            continue;
        }
        let scope = scope_of(t);
        if taken.iter().any(|o| scopes_collide(&scope, o)) {
            blocked.push(json!({"tarefa": tid, "motivo": "escopo em uso por outra tarefa (sem escopo = exclusiva)", "aguarda": true}));
            continue;
        }
        taken.push(scope.clone());
        let profile = serde_json::to_value(check.profile.expect("a valid delegation has a profile"))
            .expect("a profile serializes");
        ready.push(json!({"tarefa": tid, "titulo": t["titulo"], "nivel": level, "agente": check.agent,
            "comoDelegar": how_to_delegate(harness, &check.agent, &profile), "perfil": profile, "escopo": scope}));
    }
    Ok(Calculation {
        ready,
        running,
        blocked,
        done,
    })
}

fn tasks_of(c: &Value) -> Vec<Value> {
    arr(&c["contrato"], "tarefas").to_vec()
}

/// The harness the caller named, or the error that lists the known ones.
fn harness_name(harness: &str) -> Result<&'static str> {
    check_harness(harness)
}

// ------------------------------------------------------------------ plan

/// What can be delegated now, and why the rest cannot. Reads only.
pub fn plan(
    tx: &Tx,
    adapters: &Adapters,
    cid: &str,
    harness: &str,
    directory: Option<&Path>,
) -> Result<Value> {
    harness_name(harness)?;
    let c = tx.read_change(cid)?;
    let directory = directory.unwrap_or(&tx.root);
    let ctx = Context {
        adapters,
        project: &tx.project,
        directory,
    };
    let parallelism = adapters.config().read()?.parallelism;
    let mut base = json!({"change": cid, "revisao": c["estado"]["revisao"], "estado": c["estado"]["estado"],
        "harness": harness, "paralelismo": parallelism});
    if let Some(reason) = change_situation(&c) {
        base["bloqueio"] = reason.into();
        for k in ["prontas", "emExecucao", "bloqueadas", "concluidas"] {
            base[k] = json!([]);
        }
        return Ok(base);
    }
    let r = calculate(&ctx, &c, &tasks_of(&c), harness, parallelism, tx.now_ts)?;
    if r.ready.is_empty()
        && r.running.is_empty()
        && let Some(first) = r.blocked.iter().find(|x| truthy(x.get("delegacao")))
    {
        base["bloqueio"] = format!(
            "delegação incompatível: {}. Não substitua o agente nem o modelo sem aprovação do usuário",
            s(first, "motivo").trim_start_matches("delegação incompatível: ")
        )
        .into();
    }
    base["prontas"] = r.ready.into();
    base["emExecucao"] = r.running.into();
    base["bloqueadas"] = r.blocked.into();
    base["concluidas"] = r.done.into();
    Ok(base)
}

// ------------------------------------------------------------------ package

/// Minimum context for the executor: the task, its requirements and scenarios, decisions and earlier results.
pub fn package(c: &Value, tid: &str, specs: &model::Specs) -> Result<Value> {
    let contract = &c["contrato"];
    let state = &c["estado"];
    let t = task_of(c, tid)?;
    let applicable = model::applicable_scenarios(contract);
    let by_ref = |r: &str| applicable.iter().find(|x| s(x, "ref") == r);
    let mut scenarios: Vec<&Value> = strs(t, "cenarios")
        .iter()
        .filter_map(|r| by_ref(r))
        .collect();
    if scenarios.is_empty() {
        scenarios = applicable.iter().collect();
    }
    let mut refs: Vec<&str> = Vec::new();
    for x in &scenarios {
        if !refs.contains(&s(x, "requisito")) {
            refs.push(s(x, "requisito"));
        }
    }
    let mut requirements = Vec::new();
    for r in refs {
        let (cap, rid) = r.split_once('#').unwrap_or((r, ""));
        let Some(d) = arr(contract, "deltas").iter().find(|d| {
            s(d, "capacidade") == cap && s(d, "requisito") == rid && truthy(d.get("conteudo"))
        }) else {
            continue;
        };
        let current = model::requirement_of(specs.get(cap), rid);
        let name = [s(d, "nome"), current.map(|c| s(c, "nome")).unwrap_or(""), rid]
            .into_iter()
            .find(|n| !n.is_empty())
            .unwrap_or(rid);
        requirements.push(json!({"ref": r, "nome": name, "enunciado": d["conteudo"]["enunciado"],
            "nos": d["conteudo"].get("nos").cloned().unwrap_or(json!([])),
            "fontes": d["conteudo"].get("fontes").cloned().unwrap_or(json!([]))}));
    }
    let earlier: Vec<Value> = strs(t, "depende")
        .iter()
        .map(|x| json!({"tarefa": x, "resumo": state["tarefas"][x.as_str()].get("resumo").cloned().unwrap_or(Value::Null)}))
        .collect();
    let mut task = Map::new();
    for k in ["id", "titulo", "descricao", "escopo", "criterios"] {
        if truthy(t.get(k)) {
            task.insert(k.into(), t[k].clone());
        }
    }
    let example = scenarios
        .first()
        .map(|x| Value::from(s(x, "ref")))
        .unwrap_or_else(|| "<ref de cenarios[]>".into());
    Ok(json!({
        "change": contract["id"], "revisao": state["revisao"], "hash": state["hash"],
        "objetivo": contract["objetivo"], "naoObjetivos": contract["naoObjetivos"],
        "tarefa": task, "requisitos": requirements,
        "cenarios": scenarios.iter().map(|x| json!({"ref": x["ref"], "nome": x["cenario"]["nome"], "passos": x["cenario"]["passos"]})).collect::<Vec<_>>(),
        "decisoes": contract["decisoes"], "dependenciasConcluidas": earlier,
        "arquivosNovos": "arquivo do escopo que ainda não existe deve ser criado: o escopo é onde você pode escrever",
        "retorno": {
            "resultado": RESULTS, "causa": CAUSES,
            "configuracaoEfetiva": "{provedor, modelo, esforco, fonte} lidos do harness, ou null",
            "evidencias": [{"cenario": example, "tipo": "teste", "resultado": "aprovado | falhou", "ambiente": "local",
                            "comando": "<o comando que você rodou>", "fontes": ["<arquivo testado, relativo ao workspace>"]}],
            "regrasDeEvidencia": "só cenários de cenarios[]; tipo teste (comando e fontes) ou inspecao (justificativa e fontes); verificação que não rodou não é evidência",
            "resumo": "o que foi feito e o que ficou pendente",
        },
    }))
}

// ------------------------------------------------------------------ dispatch

fn lease_token() -> String {
    let mut bytes = [0u8; 8];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .expect("the system random source is readable");
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("ls-{hex}")
}

/// What a dispatch asks for.
#[derive(Debug, Clone)]
pub struct DispatchRequest {
    pub change: String,
    pub task: String,
    pub harness: String,
    pub revision: Option<i64>,
    /// Lease length in minutes, 1 to 1440 (default [`LEASE_MINUTES`]).
    pub minutes: i64,
    pub directory: Option<std::path::PathBuf>,
}

impl DispatchRequest {
    pub fn new(change: &str, task: &str, harness: &str, revision: Option<i64>) -> Self {
        Self {
            change: change.into(),
            task: task.into(),
            harness: harness.into(),
            revision,
            minutes: LEASE_MINUTES,
            directory: None,
        }
    }
}

/// Opens the lease of a ready task. Repeating the request in the same session returns the same dispatch.
pub fn dispatch(tx: &mut Tx, adapters: &Adapters, req: &DispatchRequest) -> Result<Value> {
    harness_name(&req.harness)?;
    if !(1..=MAX_LEASE_MINUTES).contains(&req.minutes) {
        return Err(err(
            "LEASE_INVALIDO",
            "minutos deve ser de 1 a 1440",
            "minutos",
            "",
        ));
    }
    let (cid, tid, harness) = (req.change.as_str(), req.task.as_str(), req.harness.as_str());
    let directory = req.directory.clone().unwrap_or_else(|| tx.root.clone());
    let mut c = tx.read_change(cid)?;
    require_revision(&c, req.revision)?;
    task_of(&c, tid)?;
    let op = c["estado"]["tarefas"][tid].clone();
    let specs = tx.effective_specs(&c["contrato"])?;
    if let Some(reason) = change_situation(&c) {
        return Err(err("DELEGACAO_BLOQUEADA", reason, "estado", ""));
    }
    if let Some(lease) = op.get("lease").filter(|l| truthy(Some(l))) {
        if s(lease, "harness") == harness
            && s(lease, "sessao") == tx.session
            && !expired(lease, tx.now_ts)
            && s(&op, "status") == "despachada"
        {
            return Ok(json!({"change": cid, "tarefa": tid, "lease": lease["token"], "agente": lease["agente"],
                "perfil": lease["perfil"], "jaDespachada": true, "pacote": package(&c, tid, &specs)?,
                "comoDelegar": how_to_delegate(harness, s(lease, "agente"), &lease["perfil"])}));
        }
        return Err(err(
            "TAREFA_DESPACHADA",
            format!(
                "a tarefa {tid} já tem despacho de {} (expira {})",
                s(lease, "agente"),
                s(lease, "expira")
            ),
            "tarefa",
            "Aguarde o resultado; se a sessão caiu, use kg_orchestrate_resume e reconcilie",
        ));
    }
    // judge the task against what is really running: other candidates reserve neither a slot nor a scope
    let isolated: Vec<Value> = tasks_of(&c)
        .into_iter()
        .filter(|t| s(t, "id") == tid || truthy(c["estado"]["tarefas"][s(t, "id")].get("lease")))
        .collect();
    let ctx = Context {
        adapters,
        project: &tx.project,
        directory: &directory,
    };
    let parallelism = adapters.config().read()?.parallelism;
    let r = calculate(&ctx, &c, &isolated, harness, parallelism, tx.now_ts)?;
    let Some(ready) = r.ready.iter().find(|x| s(x, "tarefa") == tid) else {
        let blocked = r.blocked.iter().find(|x| s(x, "tarefa") == tid);
        let code = if blocked.is_some_and(|b| truthy(b.get("delegacao"))) {
            "DELEGACAO_INCOMPATIVEL"
        } else {
            "TAREFA_NAO_DELEGAVEL"
        };
        let reason = match blocked {
            Some(b) => s(b, "motivo").to_string(),
            None => format!("estado '{}'", s(&op, "status")),
        };
        return Err(err(
            code,
            format!("a tarefa {tid} não pode ser delegada: {reason}"),
            "tarefa",
            "Resolva o bloqueio; não substitua o agente ou o modelo em silêncio",
        ));
    };
    let attempt = arr(&op, "tentativas").len() as i64 + 1;
    let expires = time::format(tx.now_ts + chrono::Duration::minutes(req.minutes));
    let lease = json!({"token": lease_token(), "agente": ready["agente"], "harness": harness, "nivel": ready["nivel"],
        "perfil": ready["perfil"], "em": tx.now, "expira": expires, "sessao": tx.session, "tentativa": attempt});
    let out = json!({"change": cid, "tarefa": tid, "lease": lease["token"], "agente": ready["agente"],
        "perfil": ready["perfil"], "expira": expires, "pacote": Value::Null, "comoDelegar": ready["comoDelegar"]});
    let agent = ready["agente"].clone();
    let entry = &mut c["estado"]["tarefas"][tid];
    entry["lease"] = lease;
    entry["status"] = "despachada".into();
    entry["atualizadoEm"] = tx.now.clone().into();
    entry["atualizadoPor"] = tx.by.clone().into();
    tx.record(
        &mut c["estado"],
        "despachar",
        vec![("tarefa", tid.into()), ("agente", agent), ("harness", harness.into())],
    );
    tx.write_change(&mut c, false)?;
    tx.journal(
        "dispatch",
        cid,
        Map::from_iter([("task".to_string(), Value::from(tid))]),
    );
    let mut out = out;
    out["pacote"] = package(&c, tid, &specs)?;
    Ok(out)
}

// ------------------------------------------------------------------ result

/// Compares what ran with what was requested; without a source nothing is claimed.
pub fn effective_configuration(requested: &Value, effective: &Value) -> Result<Value> {
    if !truthy(Some(effective)) {
        return Ok(json!({"situacao": "nao-confirmada", "motivo": "o harness não informou o modelo e o esforço usados"}));
    }
    let valid = effective.is_object() && truthy(effective.get("modelo")) && truthy(effective.get("fonte"));
    if !valid {
        return Err(err(
            "CONFIGURACAO_INVALIDA",
            "configuracaoEfetiva exige modelo e fonte (de onde a leu), ou null",
            "configuracaoEfetiva",
            "",
        ));
    }
    let text = |v: &Value| match v {
        Value::String(x) => x.clone(),
        other => other.to_string(),
    };
    let mut clean = Map::new();
    for k in ["provedor", "modelo", "esforco", "fonte"] {
        if let Some(v) = effective.get(k).filter(|v| truthy(Some(v))) {
            clean.insert(k.into(), text(v).chars().take(200).collect::<String>().into());
        }
    }
    // a value that is neither an effort name nor the requested variant (e.g. an internal marker "2") proves nothing
    let mut odd: Option<String> = None;
    if let Some(e) = clean.get("esforco").and_then(Value::as_str)
        && e != s(requested, "esforco")
        && !EFFORTS.contains(&e)
    {
        odd = clean.shift_remove("esforco").map(|v| text(&v));
    }
    let wanted = s(requested, "modelo");
    let got = s(&Value::Object(clean.clone()), "modelo")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("")
        .to_string();
    // aliases (sonnet, haiku...) are confirmed by the full id the harness returns (claude-sonnet-5-5)
    let same_model = got == wanted
        || (capabilities::CLAUDE_ALIASES.contains(&wanted)
            && format!("-{got}-").contains(&format!("-{wanted}-")));
    let mut differences: Vec<String> = if same_model {
        vec![]
    } else {
        vec![format!("modelo {got} em vez de {wanted}")]
    };
    if let Some(p) = clean.get("provedor").and_then(Value::as_str)
        && p != s(requested, "provedor")
    {
        differences.push(format!("provedor {p} em vez de {}", s(requested, "provedor")));
    }
    if let Some(e) = clean.get("esforco").and_then(Value::as_str)
        && truthy(requested.get("esforco"))
        && e != s(requested, "esforco")
    {
        differences.push(format!("esforço {e} em vez de {}", s(requested, "esforco")));
    }
    let source = s(&Value::Object(clean.clone()), "fonte").to_string();
    if WORTHLESS_SOURCE.is_match(&source) {
        // repeating the request confirms nothing; a report that differs from it is doubt, not proof of a swap
        let mut out = json!({"situacao": "nao-confirmada",
            "motivo": format!("a fonte informada não é um metadado do harness: {source}{}",
                if differences.is_empty() { String::new() } else { format!(" (relatou {})", differences.join("; ")) }),
            "relatado": clean});
        out["relatado"] = Value::Object(out["relatado"].as_object().cloned().unwrap_or_default());
        return Ok(out);
    }
    if !differences.is_empty() {
        let mut out = Map::new();
        out.insert("situacao".into(), "divergente".into());
        out.insert("motivo".into(), differences.join("; ").into());
        out.extend(clean);
        return Ok(Value::Object(out));
    }
    let partial = truthy(requested.get("esforco")) && !clean.contains_key("esforco");
    let mut out = Map::new();
    out.insert(
        "situacao".into(),
        if partial { "parcial" } else { "confirmada" }.into(),
    );
    if partial {
        out.insert(
            "motivo".into(),
            match odd {
                Some(o) => format!("valor de esforço não reconhecido, desconsiderado: {o}"),
                None => "esforço não informado pelo harness".into(),
            }
            .into(),
        );
    }
    out.extend(clean);
    Ok(Value::Object(out))
}

/// After a failure: try again, promote a level (only for complexity) or block.
struct NextStep {
    status: &'static str,
    note: Option<String>,
    escalation: Option<Value>,
}

fn next_step(op: &Value, cause: Option<&str>, accepted: bool, policy: &Escalation) -> NextStep {
    let blocked = |note: String| NextStep {
        status: "bloqueada",
        note: Some(note),
        escalation: None,
    };
    let done = arr(op, "tentativas").len() as i64 + 1;
    let promotions = arr(op, "historicoNivel")
        .iter()
        .filter(|h| s(h, "origem") == "escalonamento")
        .count() as i64;
    if !accepted || cause == Some("configuracao") {
        return blocked(
            "problema de configuração: corrija o perfil ou o agente; escalonar não resolve".into(),
        );
    }
    if cause == Some("ambiente") {
        return blocked("problema de ambiente: resolva antes de tentar de novo".into());
    }
    if cause == Some("complexidade") && policy.enabled {
        let level = s(op, "nivel");
        let Some(i) = model::LEVELS.iter().position(|l| *l == level) else {
            return blocked("limite de escalonamento atingido: reclassifique com o usuário".into());
        };
        if s(op, "origemNivel") == "usuario" {
            return blocked(
                "o nível foi escolhido pelo usuário: peça a decisão antes de promover".into(),
            );
        }
        if promotions < policy.max_promotions
            && i + 1 < model::LEVELS.len()
            && done < policy.max_attempts + policy.max_promotions
        {
            return NextStep {
                status: "pendente",
                note: None,
                escalation: Some(json!({"de": level, "para": model::LEVELS[i + 1],
                    "motivo": format!("falha por complexidade na tentativa {done} (promoção {} de {})", promotions + 1, policy.max_promotions)})),
            };
        }
        return blocked("limite de escalonamento atingido: reclassifique com o usuário".into());
    }
    if cause == Some("complexidade") {
        return blocked("falha por complexidade com escalonamento desligado: reclassifique a tarefa (kg_change_classify) com o motivo".into());
    }
    if done >= policy.max_attempts {
        return blocked(format!(
            "{done} tentativas sem sucesso (limite {})",
            policy.max_attempts
        ));
    }
    NextStep {
        status: "pendente",
        note: None,
        escalation: None,
    }
}

/// What a result carries.
#[derive(Debug, Clone, Default)]
pub struct ResultRequest {
    pub change: String,
    pub task: String,
    pub lease: String,
    /// `concluida`, `falhou` or `bloqueada`.
    pub status: String,
    pub cause: Option<String>,
    /// `{provedor?, modelo, esforco?, fonte}` read from the harness, or null when it cannot be confirmed.
    pub configuration: Value,
    pub evidences: Value,
    pub summary: Option<String>,
    /// `{aprovadoPor, confirmacao}` of the person who accepts a result that ran with another profile.
    pub accept_divergence: Option<Value>,
}

/// Records the end of an attempt: completes, goes back to the queue, escalates (if the policy allows) or blocks.
pub fn result(tx: &mut Tx, adapters: &Adapters, req: &ResultRequest) -> Result<Value> {
    if !RESULTS.contains(&req.status.as_str()) {
        return Err(err(
            "RESULTADO_INVALIDO",
            format!("resultado inválido: {:?}", req.status),
            "resultado",
            &format!("Use {}", RESULTS.join(", ")),
        ));
    }
    let mut cause = req.cause.clone().filter(|c| !c.is_empty());
    if req.status != "concluida" && !cause.as_deref().is_some_and(|c| CAUSES.contains(&c)) {
        return Err(err(
            "CAUSA_AUSENTE",
            "informe a causa da falha ou do bloqueio",
            "causa",
            &format!("Use {}", CAUSES.join(", ")),
        ));
    }
    let summary = req.summary.clone().filter(|r| !r.is_empty());
    if let Some(text) = &summary {
        tx.require_no_secret(&json!({"resumo": text}), "resumo")?;
    }
    let (cid, tid) = (req.change.as_str(), req.task.as_str());
    let mut c = tx.read_change(cid)?;
    task_of(&c, tid)?;
    let mut op = c["estado"]["tarefas"][tid].clone();
    let previous = arr(&op, "tentativas")
        .iter()
        .find(|x| s(x, "lease") == req.lease)
        .cloned();
    if let Some(previous) = previous {
        if s(&previous, "resultado") == "descartada" {
            return Err(err(
                "LEASE_INVALIDO",
                "o despacho foi descartado: a Change ganhou uma revisão nova",
                "lease",
                "Despache a tarefa de novo, já na revisão atual aprovada",
            ));
        }
        return Ok(json!({"change": cid, "tarefa": tid, "jaRegistrado": true, "status": op["status"], "tentativa": previous}));
    }
    let current = op.get("lease").filter(|l| truthy(Some(l))).cloned();
    let Some(current) = current.filter(|l| s(l, "token") == req.lease) else {
        return Err(err(
            "LEASE_INVALIDO",
            "o lease não é o despacho atual desta tarefa",
            "lease",
            "A tarefa pode ter sido reconciliada, revisada ou redespachada",
        ));
    };
    if let Some(reason) = change_situation(&c) {
        return Err(err("DELEGACAO_BLOQUEADA", reason, "estado", ""));
    }
    let effective = effective_configuration(&current["perfil"], &req.configuration)?;
    let mut attempt = json!({"n": current["tentativa"], "lease": req.lease, "agente": current["agente"],
        "harness": current["harness"], "nivel": current["nivel"], "perfilSolicitado": current["perfil"],
        "configuracaoEfetiva": effective, "inicio": current["em"], "fim": tx.now, "resultado": req.status,
        "sessao": tx.session, "por": tx.by});
    if let Some(c) = &cause {
        attempt["causa"] = c.clone().into();
    }
    if let Some(r) = &summary {
        attempt["resumo"] = r.chars().take(4000).collect::<String>().into();
    }
    let (mut accepted, mut motive) = (true, None::<String>);
    if s(&effective, "situacao") == "divergente" && req.status == "concluida" {
        if let Some(accept) = req.accept_divergence.as_ref().filter(|a| truthy(Some(a))) {
            let (name, phrase) = conformance::human_approval(
                accept.get("aprovadoPor").and_then(Value::as_str),
                accept.get("confirmacao").and_then(Value::as_str),
                &tx.by,
                "aceitarDivergencia.aprovadoPor",
            )?;
            attempt["divergenciaAceita"] = json!({"por": name, "confirmacao": phrase});
        } else {
            accepted = false;
            cause = Some("configuracao".into());
            motive = Some(format!(
                "o agente não rodou com o perfil pedido ({}): o resultado não é aceito sem aprovação do usuário (aceitarDivergencia)",
                s(&effective, "motivo")
            ));
            attempt["resultado"] = "recusada".into();
            attempt["causa"] = "configuracao".into();
        }
    }
    let new_evidences = conformance::build_evidences(
        &tx.root,
        &c["contrato"],
        &c["estado"],
        &req.evidences,
        tid,
        &tx.by,
        &tx.session,
        tx.now_ts,
    )?;
    if accepted {
        attempt["evidencias"] = new_evidences.iter().map(|e| e["id"].clone()).collect::<Vec<_>>().into();
    }
    let mut escalation: Option<Value> = None;
    if req.status == "concluida" && accepted {
        op["status"] = "concluida".into();
        op["resumo"] = attempt.get("resumo").cloned().unwrap_or(Value::Null);
        op.as_object_mut().unwrap().shift_remove("nota");
    } else {
        let policy = adapters.config().read()?.escalation;
        let step = next_step(&op, cause.as_deref(), accepted, &policy);
        op["status"] = step.status.into();
        if let Some(note) = step.note {
            op["nota"] = note.into();
        }
        if let Some(e) = step.escalation {
            let to = e["para"].clone();
            let mut history: Vec<Value> = arr(&op, "historicoNivel").to_vec();
            history.push(json!({"nivel": to, "motivo": e["motivo"], "em": tx.now, "por": tx.by, "origem": "escalonamento"}));
            op["historicoNivel"] = history.into();
            op["nivel"] = to;
            op["origemNivel"] = "escalonamento".into();
            op["justificativa"] = e["motivo"].clone();
            escalation = Some(e);
        }
    }
    op.as_object_mut().unwrap().shift_remove("lease");
    let mut attempts: Vec<Value> = arr(&op, "tentativas").to_vec();
    attempts.push(attempt.clone());
    op["tentativas"] = attempts.into();
    op["atualizadoEm"] = tx.now.clone().into();
    op["atualizadoPor"] = tx.by.clone().into();
    if accepted {
        c["estado"]["evidencias"]
            .as_array_mut()
            .expect("evidences is a list")
            .extend(new_evidences);
    }
    c["estado"]["tarefas"][tid] = op.clone();
    tx.record(
        &mut c["estado"],
        "resultado",
        vec![
            ("tarefa", tid.into()),
            ("resultado", attempt["resultado"].clone()),
            ("causa", attempt.get("causa").cloned().unwrap_or(Value::Null)),
            ("escalonamento", escalation.clone().unwrap_or(Value::Null)),
        ],
    );
    tx.write_change(&mut c, false)?;
    tx.journal(
        "result",
        cid,
        Map::from_iter([
            ("task".to_string(), Value::from(tid)),
            ("result".to_string(), attempt["resultado"].clone()),
        ]),
    );
    let mut out = json!({"change": cid, "tarefa": tid, "aceito": accepted, "status": op["status"],
        "nivel": op.get("nivel").cloned().unwrap_or(Value::Null), "configuracaoEfetiva": effective,
        "escalonamento": escalation});
    if let Some(m) = motive {
        out["motivo"] = m.into();
    }
    if truthy(op.get("nota")) {
        out["orientacao"] = op["nota"].clone();
    }
    Ok(out)
}

// ------------------------------------------------------------------ resume and reconcile

/// Prepares the resumption: expired leases (or those of another session, with `assume`) go to `reconciliar`.
/// Nothing is redispatched: the orchestrator checks the real state of each and calls [`reconcile`].
pub fn resume(tx: &mut Tx, cid: &str, assume: bool) -> Result<Value> {
    let mut c = tx.read_change(cid)?;
    let (mut marked, mut alive) = (Vec::<Value>::new(), Vec::<Value>::new());
    for t in tasks_of(&c) {
        let tid = s(&t, "id").to_string();
        let op = c["estado"]["tarefas"][tid.as_str()].clone();
        let Some(lease) = op.get("lease").filter(|l| truthy(Some(l))) else {
            continue;
        };
        if s(&op, "status") == "reconciliar"
            || expired(lease, tx.now_ts)
            || (assume && s(lease, "sessao") != tx.session)
        {
            if s(&op, "status") != "reconciliar" {
                let entry = &mut c["estado"]["tarefas"][tid.as_str()];
                entry["status"] = "reconciliar".into();
                entry["atualizadoEm"] = tx.now.clone().into();
                entry["atualizadoPor"] = tx.by.clone().into();
                tx.record(&mut c["estado"], "retomar", vec![("tarefa", tid.as_str().into())]);
                marked.push(tid.into());
            }
            continue;
        }
        alive.push(json!({"tarefa": tid, "sessao": lease["sessao"], "expira": lease["expira"]}));
    }
    if !marked.is_empty() {
        tx.write_change(&mut c, false)?;
        tx.journal(
            "resume",
            cid,
            Map::from_iter([("tasks".to_string(), Value::from(marked.clone()))]),
        );
    }
    let state = &c["estado"];
    let mut pending = Vec::new();
    let mut done = Vec::new();
    for t in tasks_of(&c) {
        let op = &state["tarefas"][s(&t, "id")];
        match s(op, "status") {
            "reconciliar" => pending.push(json!({"tarefa": t["id"], "escopo": t.get("escopo").cloned().unwrap_or(json!([])),
                "lease": op.get("lease").cloned().unwrap_or(Value::Null), "tentativas": arr(op, "tentativas").len(),
                "conferir": "veja o que já existe no escopo (git status/diff, testes) antes de decidir entre 'concluida' e 'refazer'"})),
            "concluida" => done.push(t["id"].clone()),
            _ => {}
        }
    }
    Ok(json!({"change": cid, "revisao": state["revisao"], "reconciliar": pending, "emExecucao": alive,
        "concluidas": done, "marcadas": marked}))
}

/// What a reconciliation carries.
#[derive(Debug, Clone, Default)]
pub struct ReconcileRequest {
    pub change: String,
    pub task: String,
    /// `concluida` or `refazer`.
    pub decision: String,
    /// What was seen in the real workspace.
    pub observed: String,
    pub revision: Option<i64>,
    pub evidences: Value,
}

/// Closes an interrupted dispatch from what was observed in the workspace.
pub fn reconcile(tx: &mut Tx, req: &ReconcileRequest) -> Result<Value> {
    if !["concluida", "refazer"].contains(&req.decision.as_str()) {
        return Err(err(
            "DECISAO_INVALIDA",
            "decisao deve ser 'concluida' ou 'refazer'",
            "decisao",
            "",
        ));
    }
    let observed = req.observed.trim();
    if observed.is_empty() {
        return Err(err(
            "RECONCILIACAO_SEM_OBSERVACAO",
            "descreva o que foi observado no estado real",
            "observado",
            "",
        ));
    }
    tx.require_no_secret(&json!({"observado": observed}), "observação")?;
    let (cid, tid) = (req.change.as_str(), req.task.as_str());
    let mut c = tx.read_change(cid)?;
    require_revision(&c, req.revision)?;
    let t = task_of(&c, tid)?.clone();
    let mut op = c["estado"]["tarefas"][tid].clone();
    let lease = op.get("lease").filter(|l| truthy(Some(l))).cloned();
    let Some(lease) = lease.filter(|_| s(&op, "status") == "reconciliar") else {
        return Err(err(
            "NADA_A_RECONCILIAR",
            format!("a tarefa {tid} não está aguardando reconciliação"),
            "tarefa",
            "Rode kg_orchestrate_resume primeiro",
        ));
    };
    tx.require_executing(&mut c, "reconciliar")?;
    let new_evidences = conformance::build_evidences(
        &tx.root,
        &c["contrato"],
        &c["estado"],
        &req.evidences,
        tid,
        &tx.by,
        &tx.session,
        tx.now_ts,
    )?;
    let summary: String = observed.chars().take(4000).collect();
    if req.decision == "concluida" {
        let missing = pending_dependencies(&c, &t);
        if !missing.is_empty() {
            return Err(err(
                "DEPENDENCIA_PENDENTE",
                format!("dependências pendentes: {}", missing.join(", ")),
                "tarefa",
                "",
            ));
        }
        op["resumo"] = summary.clone().into();
    }
    let ids: Vec<Value> = new_evidences.iter().map(|e| e["id"].clone()).collect();
    c["estado"]["evidencias"]
        .as_array_mut()
        .expect("evidences is a list")
        .extend(new_evidences);
    op.as_object_mut().unwrap().shift_remove("lease");
    let mut attempts: Vec<Value> = arr(&op, "tentativas").to_vec();
    attempts.push(json!({"n": lease["tentativa"], "lease": lease["token"], "agente": lease["agente"],
        "harness": lease["harness"], "nivel": lease["nivel"], "perfilSolicitado": lease["perfil"], "inicio": lease["em"],
        "fim": tx.now, "resultado": format!("reconciliada-{}", req.decision), "resumo": summary, "por": tx.by,
        "sessao": tx.session, "configuracaoEfetiva": {"situacao": "nao-confirmada", "motivo": "sessão interrompida"},
        "evidencias": ids}));
    op["tentativas"] = attempts.into();
    op["status"] = if req.decision == "concluida" { "concluida" } else { "pendente" }.into();
    op["atualizadoEm"] = tx.now.clone().into();
    op["atualizadoPor"] = tx.by.clone().into();
    c["estado"]["tarefas"][tid] = op.clone();
    tx.record(
        &mut c["estado"],
        "reconciliar",
        vec![("tarefa", tid.into()), ("decisao", req.decision.as_str().into())],
    );
    tx.write_change(&mut c, false)?;
    tx.journal(
        "reconcile",
        cid,
        Map::from_iter([("task".to_string(), Value::from(tid))]),
    );
    Ok(json!({"change": cid, "tarefa": tid, "status": op["status"]}))
}

// ------------------------------------------------------------------ phases

/// `(phase, reason)` from the motivation; no phase unless exactly one is mentioned.
pub fn infer_phase_of(contract: &Value) -> (Option<Value>, Option<String>) {
    let mut found: Vec<(String, String)> = Vec::new();
    for m in PHASE_MENTION.captures_iter(s(contract, "motivacao")) {
        if !found.iter().any(|(id, _)| id == &m[1]) {
            found.push((m[1].to_string(), m[2].trim().to_string()));
        }
    }
    match found.len() {
        0 => (None, Some("a motivação não cita '(F<n> <nome>)'".into())),
        1 => {
            let phase = model::normalize_phase(&json!({"id": found[0].0, "nome": found[0].1}), "fase")
                .ok()
                .flatten();
            (phase, None)
        }
        _ => (
            None,
            Some(format!(
                "a motivação cita mais de uma fase: {}",
                found.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", ")
            )),
        ),
    }
}

/// `{simulado, inferidas: [{id, fase}], mantidas: [{id, fase, inferida?}], semFase: [{id, motivo}]}`. Applying never
/// overwrites a phase that is already set.
pub fn infer_phases(tx: &mut Tx, apply: bool) -> Result<Value> {
    let (mut inferred, mut kept, mut without) = (Vec::new(), Vec::new(), Vec::new());
    for c in tx.all_changes()? {
        let cid = s(&c["contrato"], "id").to_string();
        let current = c["estado"].get("fase").filter(|f| truthy(Some(f))).cloned();
        let (phase, reason) = infer_phase_of(&c["contrato"]);
        if let Some(current) = current {
            let mut item = json!({"id": cid, "fase": current});
            if let Some(p) = phase.filter(|p| *p != current) {
                item["inferida"] = p;
            }
            kept.push(item);
        } else if let Some(phase) = phase {
            inferred.push(json!({"id": cid, "fase": phase}));
        } else {
            without.push(json!({"id": cid, "motivo": reason}));
        }
    }
    if apply {
        for item in &inferred {
            tx.set_phase(s(item, "id"), &item["fase"])?;
        }
    }
    Ok(json!({"simulado": !apply, "inferidas": inferred, "mantidas": kept, "semFase": without}))
}

// ------------------------------------------------------------------ Kg

impl Kg {
    /// What can be delegated now (read only).
    pub async fn orchestrate_plan(
        &self,
        adapters: &Adapters,
        project: &str,
        cid: &str,
        harness: &str,
        directory: Option<&Path>,
    ) -> Result<Value> {
        self.changes_read(project, |tx| plan(tx, adapters, cid, harness, directory))
            .await
    }

    /// Opens the lease of a task; two simultaneous requests for the same task end with one lease.
    pub async fn orchestrate_dispatch(
        &self,
        adapters: &Adapters,
        project: &str,
        meta: &WriteMeta,
        req: &DispatchRequest,
    ) -> Result<Value> {
        self.changes_write(project, meta, false, |tx| dispatch(tx, adapters, req))
            .await
    }

    pub async fn orchestrate_result(
        &self,
        adapters: &Adapters,
        project: &str,
        meta: &WriteMeta,
        req: &ResultRequest,
    ) -> Result<Value> {
        self.changes_write(project, meta, false, |tx| result(tx, adapters, req))
            .await
    }

    pub async fn orchestrate_resume(
        &self,
        project: &str,
        meta: &WriteMeta,
        cid: &str,
        assume: bool,
    ) -> Result<Value> {
        self.changes_write(project, meta, false, |tx| resume(tx, cid, assume))
            .await
    }

    pub async fn orchestrate_reconcile(
        &self,
        project: &str,
        meta: &WriteMeta,
        req: &ReconcileRequest,
    ) -> Result<Value> {
        self.changes_write(project, meta, false, |tx| reconcile(tx, req))
            .await
    }

    /// Infers the phase of the Changes from the explicit `(F<n> <name>)` mention; simulation unless `apply`.
    pub async fn infer_phases(
        &self,
        project: &str,
        meta: &WriteMeta,
        apply: bool,
    ) -> Result<Value> {
        self.changes_write(project, meta, false, |tx| infer_phases(tx, apply))
            .await
    }
}
