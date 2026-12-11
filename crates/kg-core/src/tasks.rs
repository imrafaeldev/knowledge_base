//! Tasks: what was learned in one unit of agent work (legacy `tarefas.py`).
//!
//! Nodes belong to a task through the tag `task-<id>` (imported data also carries the legacy
//! `tarefa-<id>`). Closing a task consolidates it: synthesis nodes written by the agent absorb
//! research and concept nodes whose edges only point inside the task.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lifecycle;
use crate::model::*;
use crate::ops::{self, Ctx, NewNode, touch};
use crate::sources;
use crate::text;
use crate::time::{self, Timestamp};
use crate::{KgError, Result};

pub const SYNTHESIS_TYPES: [&str; 3] = ["decision", "flow", "concept"];
pub const ABSORBABLE_TYPES: [&str; 2] = ["research", "concept"];
/// The only outward relation that does not block absorption.
pub const GENERIC_RELATION: &str = "related-to";
/// Extra field of a node absorbed by a synthesis.
pub const CONSOLIDATED_INTO: &str = "consolidatedInto";
const LEGACY_PREFIX: &str = "tarefa-";

/// `(id, tag)` of a task: "IE-582", "ie-582", "task-ie-582" and "tarefa-ie-582" give ("ie-582", "task-ie-582").
pub fn task_id(task: &str) -> Result<(String, String)> {
    let slug = text::slugify(task);
    let base = slug
        .strip_prefix("task-")
        .or_else(|| slug.strip_prefix(LEGACY_PREFIX))
        .unwrap_or(&slug)
        .to_string();
    if base.is_empty() {
        return Err(KgError::invalid("task id must not be empty").at("task"));
    }
    let tag = format!("task-{base}");
    Ok((base, tag))
}

/// Tags that tie an item to the task (current and legacy spelling).
pub fn member_tags(id: &str) -> [String; 2] {
    [format!("task-{id}"), format!("{LEGACY_PREFIX}{id}")]
}

pub fn has_task_tag(tags: &[String], id: &str) -> bool {
    let [a, b] = member_tags(id);
    tags.iter().any(|t| *t == a || *t == b)
}

/// Task ids named by a list of tags.
pub fn tasks_of(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        if let Some(id) = t
            .strip_prefix("task-")
            .or_else(|| t.strip_prefix(LEGACY_PREFIX))
            && !id.is_empty()
            && !out.iter().any(|o| o == id)
        {
            out.push(id.to_string());
        }
    }
    out
}

/// Registers the task (by its bare id) as open unless it already has a record.
pub(crate) fn open(graph: &mut Graph, id: &str, ctx: &Ctx) -> Task {
    graph
        .tasks
        .entry(id.to_string())
        .or_insert_with(|| Task {
            id: id.to_string(),
            state: TaskState::Open,
            opened_at: ctx.now,
            opened_by: ctx.actor.by.clone(),
            session: ctx.actor.session.clone(),
            syntheses: Vec::new(),
            extra: Default::default(),
        })
        .clone()
}

/// A write with these tags: opens each task still without a record and returns a warning for each
/// one already closed (the write goes through).
pub fn register_write(graph: &mut Graph, tags: &[String], ctx: &Ctx) -> Vec<String> {
    let mut warnings = Vec::new();
    for id in tasks_of(tags) {
        match graph.tasks.get(&id) {
            None => {
                open(graph, &id, ctx);
            }
            Some(task) if task.state == TaskState::Closed => {
                let since = task
                    .extra
                    .get("closedAt")
                    .and_then(Value::as_str)
                    .unwrap_or("an unknown date");
                warnings.push(format!(
                    "task {id} is closed (since {since}); the write was accepted, but if the work is a follow-up use a new task (e.g. '{id}-2') instead of reopening the closed one"
                ));
            }
            Some(_) => {}
        }
    }
    warnings
}

pub fn is_extracted(n: &Node) -> bool {
    n.tags.iter().any(|t| t == "extracted" || t == "extraido")
}

pub fn consolidated_into(n: &Node) -> Option<&str> {
    n.extra
        .get(CONSOLIDATED_INTO)
        .or_else(|| n.extra.get("legacy:consolidadoEm"))
        .and_then(Value::as_str)
}

/// Ids of the task's nodes (extracted ones excluded).
pub fn task_nodes(graph: &Graph, id: &str) -> BTreeSet<String> {
    graph
        .nodes
        .iter()
        .filter(|n| has_task_tag(&n.tags, id) && !is_extracted(n))
        .map(|n| n.id.clone())
        .collect()
}

fn syntheses_of(task: Option<&Task>) -> Vec<String> {
    task.map(|t| {
        t.syntheses
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

fn other<'a>(e: &'a Edge, id: &str) -> &'a str {
    if e.from == id { &e.to } else { &e.from }
}

fn active_edges_by_node<'a>(
    graph: &'a Graph,
    ids: &BTreeSet<String>,
) -> HashMap<&'a str, Vec<&'a Edge>> {
    let mut out: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for e in graph
        .edges
        .iter()
        .filter(|e| e.cycle.status != Status::Obsolete)
    {
        for end in [&e.from, &e.to] {
            if ids.contains(end) {
                out.entry(end.as_str()).or_default().push(e);
            }
        }
        if e.from == e.to {
            // never happens (link refuses it); avoid counting twice
            continue;
        }
    }
    out
}

/// Active edges of a specific type linking the node to a node outside the task (they block absorption).
fn blockers<'a>(id: &str, edges: &[&'a Edge], members: &BTreeSet<String>) -> Vec<&'a Edge> {
    edges
        .iter()
        .copied()
        .filter(|e| !members.contains(other(e, id)) && e.kind != GENERIC_RELATION)
        .collect()
}

/// A canvas as tasks see it: id, title, revision, state, tags and the node ids it cites.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasRef {
    pub id: String,
    pub title: String,
    pub revision: Option<u64>,
    pub state: Option<String>,
    pub tags: Vec<String>,
    pub cites: Vec<String>,
}

/// Material to consolidate a task (read-only).
pub fn dossier(graph: &Graph, canvases: &[CanvasRef], task: &str, now: Timestamp) -> Result<Value> {
    let (id, tag) = task_id(task)?;
    let members = task_nodes(graph, &id);
    let docs: Vec<&CanvasRef> = canvases
        .iter()
        .filter(|c| has_task_tag(&c.tags, &id))
        .collect();
    let entry = graph.tasks.get(&id);
    if members.is_empty() && docs.is_empty() && entry.is_none() {
        return Err(KgError::new(
            "TASK_UNKNOWN",
            format!("no node, canvas or record of task {id}"),
        )
        .at("task")
        .hint(format!(
            "check the id: the task's nodes carry the tag {tag}"
        )));
    }
    let syntheses: BTreeSet<String> = syntheses_of(entry).into_iter().collect();
    let by_node = active_edges_by_node(graph, &members);
    let mut by_type: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut candidates = Vec::new();
    let mut out_of_the_way = Vec::new();
    let mut all_sources: Vec<Source> = Vec::new();
    for nid in &members {
        let n = graph.node(nid).expect("member");
        all_sources = sources::merge(&all_sources, &n.sources);
        let status = lifecycle::effective_status(&n.cycle, now);
        if status == Status::Obsolete || consolidated_into(n).is_some() {
            out_of_the_way.push(json!({"id": nid, "type": n.kind, "title": n.title, "status": status, "consolidatedInto": consolidated_into(n)}));
            continue;
        }
        let edges = by_node.get(nid.as_str()).cloned().unwrap_or_default();
        let external: Vec<Value> = edges
            .iter()
            .filter(|e| !members.contains(other(e, nid)))
            .map(|e| json!({"id": e.id, "type": e.kind, "direction": if e.from == *nid { "out" } else { "in" }, "other": other(e, nid), "description": e.description}))
            .collect();
        let blocking = blockers(nid, &edges, &members);
        let mut item = json!({
            "id": nid, "title": n.title, "summary": n.summary, "status": status, "level": n.cycle.level,
            "referencedFromOutside": !external.is_empty(), "candidate": false,
            "externalEdges": external, "internalEdges": edges.len() - external.len(),
        });
        if syntheses.contains(nid) {
            item["synthesis"] = json!(true);
            item["reason"] = json!("synthesis of the task");
        } else if !ABSORBABLE_TYPES.contains(&n.kind.as_str()) {
            item["reason"] = json!(format!(
                "type {} is not absorbable (only {})",
                n.kind,
                ABSORBABLE_TYPES.join(", ")
            ));
        } else if !blocking.is_empty() {
            item["reason"] = json!(format!(
                "referenced from outside by a specific edge: {}",
                blocking
                    .iter()
                    .map(|e| e.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        } else {
            item["candidate"] = json!(true);
            candidates.push(nid.clone());
        }
        by_type.entry(n.kind.clone()).or_default().push(item);
    }
    let canvas_list: Vec<Value> = docs
        .iter()
        .map(|c| {
            json!({"id": c.id, "title": c.title, "revision": c.revision, "state": c.state.clone().unwrap_or_else(|| "current".into()),
                   "citesCandidates": c.cites.iter().filter(|x| candidates.contains(x)).collect::<Vec<_>>()})
        })
        .collect();
    let others: Vec<Value> = canvases
        .iter()
        .filter(|c| !has_task_tag(&c.tags, &id))
        .filter_map(|c| {
            let cited: Vec<&String> = c.cites.iter().filter(|x| candidates.contains(x)).collect();
            (!cited.is_empty())
                .then(|| json!({"id": c.id, "title": c.title, "citesCandidates": cited}))
        })
        .collect();
    Ok(json!({
        "task": id, "tag": tag, "record": entry,
        "total": members.len(), "byType": by_type, "candidates": candidates,
        "outOfTheWay": out_of_the_way, "canvases": canvas_list, "otherCanvasesCitingCandidates": others,
        "sources": all_sources, "totalSources": all_sources.len(),
    }))
}

/// A synthesis node written by the agent when closing a task.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Synthesis {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub details: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
}

/// `"node-id"` (absorbed into the first synthesis) or `{id, synthesis}`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Absorb {
    Id(String),
    Into {
        id: String,
        synthesis: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseOutcome {
    pub task: String,
    pub record: Task,
    pub syntheses: Vec<Value>,
    pub absorbed: Vec<String>,
    pub redirected_edges: Vec<Value>,
    pub canvases_citing_absorbed: Vec<Value>,
    pub warnings: Vec<String>,
}

struct Plan {
    id: String,
    data: Synthesis,
    exists: bool,
    path: String,
}

/// Closes a task in one atomic write (see the module docs). Validates everything first; on error
/// the graph is untouched. Re-applying the same close changes nothing.
pub fn close(
    graph: &mut Graph,
    task: &str,
    syntheses: Vec<Synthesis>,
    absorb: Vec<Absorb>,
    canvases: &[CanvasRef],
    note: Option<&str>,
    ctx: &Ctx,
) -> Result<CloseOutcome> {
    let (tid, tag) = task_id(task)?;
    let mut members = task_nodes(graph, &tid);
    let entry = graph.tasks.get(&tid).cloned();
    if members.is_empty() && entry.is_none() {
        return Err(
            KgError::new("TASK_UNKNOWN", format!("no node or record of task {tid}"))
                .at("task")
                .hint(format!("the task's nodes carry the tag {tag}")),
        );
    }
    let registered: BTreeSet<String> = syntheses_of(entry.as_ref()).into_iter().collect();

    // ---- plan syntheses
    let mut plans: Vec<Plan> = Vec::new();
    for (i, s) in syntheses.into_iter().enumerate() {
        let path = format!("syntheses[{i}]");
        if !SYNTHESIS_TYPES.contains(&s.kind.as_str()) {
            return Err(KgError::new(
                "SYNTHESIS_TYPE_INVALID",
                format!("invalid synthesis type: {:?}", s.kind),
            )
            .at(format!("{path}.type"))
            .hint(format!(
                "a synthesis is a {} that sums up what was learned",
                SYNTHESIS_TYPES.join(", ")
            )));
        }
        let id =
            s.id.clone()
                .unwrap_or_else(|| format!("{}:{}", s.kind, text::slugify(&s.title)));
        if plans.iter().any(|p| p.id == id) {
            return Err(
                KgError::new("SYNTHESIS_DUPLICATED", format!("repeated synthesis: {id}"))
                    .at(path)
                    .hint("give the syntheses different titles or ids"),
            );
        }
        let exists = graph.node(&id).is_some();
        if exists && !registered.contains(&id) {
            return Err(KgError::new("SYNTHESIS_EXISTS", format!("the node {id:?} already exists and is not a synthesis of this task"))
                .at(path)
                .hint("pick another title or 'id'; an existing node stays as is and is linked to the synthesis"));
        }
        plans.push(Plan {
            id,
            data: s,
            exists,
            path,
        });
    }

    // ---- plan absorption
    if !absorb.is_empty() && plans.is_empty() {
        return Err(KgError::new("SYNTHESIS_MISSING", "absorbing nodes requires at least one synthesis")
            .at("syntheses")
            .hint("write the synthesis (decision, flow or concept) from the dossier; without one, close without absorbing"));
    }
    let plan_ids: Vec<String> = plans.iter().map(|p| p.id.clone()).collect();
    let mut targets: BTreeMap<String, String> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (j, item) in absorb.iter().enumerate() {
        let path = format!("absorb[{j}]");
        let (aid, sid) = match item {
            Absorb::Id(a) => (a.clone(), plan_ids[0].clone()),
            Absorb::Into { id, synthesis } => (
                id.clone(),
                synthesis.clone().unwrap_or_else(|| plan_ids[0].clone()),
            ),
        };
        let Some(n) = graph.node(&aid) else {
            return Err(
                KgError::not_found(format!("node to absorb not found: {aid:?}"))
                    .at(path)
                    .hint("use the dossier's ids"),
            );
        };
        if !plan_ids.contains(&sid) {
            return Err(KgError::new(
                "SYNTHESIS_UNKNOWN",
                format!("{aid} points at synthesis {sid:?}, which is not in 'syntheses'"),
            )
            .at(format!("{path}.synthesis")));
        }
        if !seen.insert(aid.clone()) {
            return Err(KgError::new(
                "ABSORB_DUPLICATED",
                format!("repeated node in 'absorb': {aid}"),
            )
            .at(path));
        }
        if registered.contains(&aid) || plan_ids.contains(&aid) {
            return Err(KgError::new(
                "ABSORB_INVALID",
                format!("{aid} is a synthesis and cannot be absorbed"),
            )
            .at(path));
        }
        if is_extracted(n) {
            return Err(KgError::new(
                "ABSORB_EXTRACTED",
                format!("{aid} was extracted from code and is not absorbable"),
            )
            .at(path));
        }
        if !members.contains(&aid) {
            return Err(KgError::new(
                "ABSORB_OUTSIDE_TASK",
                format!("{aid} does not belong to the task"),
            )
            .at(path)
            .hint(format!("only nodes tagged {tag} are absorbable")));
        }
        if !ABSORBABLE_TYPES.contains(&n.kind.as_str()) {
            return Err(KgError::new(
                "ABSORB_TYPE_INVALID",
                format!(
                    "{aid} is a {}; only {} are absorbable",
                    n.kind,
                    ABSORBABLE_TYPES.join(", ")
                ),
            )
            .at(path)
            .hint("keep the node: it gets linked to the synthesis when the task closes"));
        }
        if let Some(c) = consolidated_into(n) {
            if c != sid {
                return Err(KgError::new(
                    "ABSORB_ALREADY_CONSOLIDATED",
                    format!("{aid} was already consolidated into {c}"),
                )
                .at(path));
            }
            continue; // idempotent
        }
        if n.cycle.status == Status::Obsolete {
            return Err(
                KgError::new("ABSORB_OBSOLETE", format!("{aid} is already obsolete")).at(path),
            );
        }
        targets.insert(aid, sid);
    }
    let target_ids: BTreeSet<String> = targets.keys().cloned().collect();
    let by_node = active_edges_by_node(graph, &target_ids);
    for (j, item) in absorb.iter().enumerate() {
        let aid = match item {
            Absorb::Id(a) => a,
            Absorb::Into { id, .. } => id,
        };
        if let Some(b) = by_node
            .get(aid.as_str())
            .and_then(|edges| blockers(aid, edges, &members).into_iter().next())
        {
            return Err(KgError::new(
                "ABSORB_REFERENCED",
                format!("{aid} cannot be absorbed: the edge {} ({}) links it to {}, outside the task; nothing changed", b.id, b.kind, other(b, aid)),
            )
            .at(format!("absorb[{j}]"))
            .hint("drop the node from 'absorb' (it stays, linked to the synthesis) or, if the edge only records proximity, retype it to 'related-to'"));
        }
    }
    // validate new syntheses as nodes before touching the graph
    let mut scratch = graph.clone();
    for p in plans.iter().filter(|p| !p.exists) {
        let mut absorbed_sources: Vec<Source> = Vec::new();
        for (aid, _) in targets.iter().filter(|(_, s)| **s == p.id) {
            absorbed_sources = sources::merge(
                &absorbed_sources,
                &graph.node(aid).expect("checked").sources,
            );
        }
        let input = new_synthesis_node(p, &tag, &absorbed_sources);
        ops::add_node(&mut scratch, input, ctx).map_err(|e| {
            KgError::new("SYNTHESIS_INVALID", e.message.clone()).at(match &e.path {
                Some(sub) => format!("{}.{sub}", p.path),
                None => p.path.clone(),
            })
        })?;
    }

    // ---- from here on the graph changes
    let note = note
        .map(str::to_string)
        .unwrap_or_else(|| format!("synthesis of task {tid}"));
    let mut report = Vec::new();
    for p in &plans {
        let mine: Vec<String> = targets
            .iter()
            .filter(|(_, s)| **s == p.id)
            .map(|(a, _)| a.clone())
            .collect();
        let mut absorbed_sources: Vec<Source> = Vec::new();
        for aid in &mine {
            absorbed_sources = sources::merge(
                &absorbed_sources,
                &graph.node(aid).expect("checked").sources,
            );
        }
        if p.exists {
            let n = graph.node_mut(&p.id).expect("exists");
            let merged = sources::merge(&n.sources, &absorbed_sources);
            if merged != n.sources {
                n.sources = merged;
                touch(&mut n.provenance, ctx);
            }
        } else {
            let node = ops::add_node(graph, new_synthesis_node(p, &tag, &absorbed_sources), ctx)?;
            let n = graph.node_mut(&node.id).expect("created");
            lifecycle::record_history(
                &mut n.cycle,
                ctx.schema,
                ctx.now,
                HistoryKind::Created,
                &ctx.actor,
                Some(&format!("{note}; absorbed {} node(s)", mine.len())),
            );
            members.insert(node.id.clone());
        }
        report.push((p.id.clone(), !p.exists, mine));
    }
    for (aid, sid) in &targets {
        let n = graph.node_mut(aid).expect("checked");
        lifecycle::revalidate(
            &mut n.cycle,
            ReviewResult::Invalid,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            Some(&format!("consolidated into {sid} (task {tid})")),
        );
        n.extra.insert(CONSOLIDATED_INTO.into(), json!(sid));
        touch(&mut n.provenance, ctx);
    }
    let redirected = redirect(graph, &targets, &tid, ctx);

    let synthesis_ids: Vec<String> = plans.iter().map(|p| p.id.clone()).collect();
    let mut linked: BTreeMap<String, BTreeSet<String>> = synthesis_ids
        .iter()
        .map(|s| (s.clone(), BTreeSet::new()))
        .collect();
    for e in graph
        .edges
        .iter()
        .filter(|e| e.cycle.status != Status::Obsolete)
    {
        for end in [&e.from, &e.to] {
            if let Some(set) = linked.get_mut(end) {
                set.insert(other(e, end).to_string());
            }
        }
    }
    let syntheses_report: Vec<Value> = report
        .iter()
        .map(|(id, created, absorbed)| {
            json!({"id": id, "created": created, "absorbed": absorbed, "sources": graph.node(id).map(|n| n.sources.len()).unwrap_or(0), "linkedTo": linked[id]})
        })
        .collect();

    let opened_at = graph
        .nodes
        .iter()
        .filter(|n| has_task_tag(&n.tags, &tid) && !is_extracted(n))
        .map(|n| n.cycle.created_at)
        .min()
        .unwrap_or(ctx.now);
    let record = graph.tasks.entry(tid.clone()).or_insert_with(|| Task {
        id: tid.clone(),
        state: TaskState::Open,
        opened_at,
        opened_by: ctx.actor.by.clone(),
        session: ctx.actor.session.clone(),
        syntheses: Vec::new(),
        extra: Default::default(),
    });
    if record.state != TaskState::Closed {
        record.state = TaskState::Closed;
        record
            .extra
            .insert("closedAt".into(), json!(time::format(ctx.now)));
        record.extra.insert(
            "closedBy".into(),
            json!(
                ctx.actor
                    .by
                    .clone()
                    .unwrap_or_else(|| UNKNOWN_AUTHOR.into())
            ),
        );
        if let Some(s) = &ctx.actor.session {
            record.extra.insert("closeSession".into(), json!(s));
        }
    }
    for sid in &synthesis_ids {
        if !record.syntheses.iter().any(|v| v.as_str() == Some(sid)) {
            record.syntheses.push(json!(sid));
        }
    }
    let record = record.clone();

    let all_absorbed: BTreeSet<String> = graph
        .nodes
        .iter()
        .filter(|n| consolidated_into(n).is_some_and(|c| synthesis_ids.iter().any(|s| s == c)))
        .map(|n| n.id.clone())
        .chain(targets.keys().cloned())
        .collect();
    let citing: Vec<Value> = canvases
        .iter()
        .filter_map(|c| {
            let cited: Vec<&String> = c
                .cites
                .iter()
                .filter(|x| all_absorbed.contains(*x))
                .collect();
            (!cited.is_empty()).then(|| json!({"id": c.id, "revision": c.revision, "nodes": cited}))
        })
        .collect();
    let mut warnings: Vec<String> = syntheses_report
        .iter()
        .filter(|r| r["linkedTo"].as_array().is_some_and(|a| a.is_empty()))
        .map(|r| {
            format!(
                "the synthesis {} has no edges: link it to an existing node with kg_link",
                r["id"].as_str().unwrap_or_default()
            )
        })
        .collect();
    if !citing.is_empty() {
        warnings.push(format!(
            "{} canvas(es) cite absorbed nodes ({}); closing does not change canvases: replace the citations with the synthesis if the canvas stays in use",
            citing.len(),
            citing.iter().map(|c| c["id"].as_str().unwrap_or_default()).collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(CloseOutcome {
        task: tid,
        record,
        syntheses: syntheses_report,
        absorbed: targets.keys().cloned().collect(),
        redirected_edges: redirected,
        canvases_citing_absorbed: citing,
        warnings,
    })
}

fn new_synthesis_node(p: &Plan, tag: &str, absorbed_sources: &[Source]) -> NewNode {
    let s = &p.data;
    let mut tags = vec![tag.to_string()];
    tags.extend(s.tags.iter().filter(|t| *t != tag).cloned());
    let mut srcs = s.sources.clone();
    srcs.extend(absorbed_sources.iter().cloned());
    NewNode {
        id: Some(p.id.clone()),
        kind: s.kind.clone(),
        title: s.title.clone(),
        summary: s.summary.clone(),
        details: s.details.clone(),
        tags,
        sources: srcs,
        domain: s.domain.clone(),
        no_domain: false,
        aliases: s.aliases.clone(),
        distinct_from: vec![],
        note: None,
    }
}

/// Every active edge of an absorbed node now links its synthesis (same type, direction,
/// description, sources and lifecycle); the original becomes obsolete. Edges between absorbed
/// nodes only become obsolete.
fn redirect(
    graph: &mut Graph,
    targets: &BTreeMap<String, String>,
    tid: &str,
    ctx: &Ctx,
) -> Vec<Value> {
    let note = format!("consolidation of task {tid}");
    let mut out = Vec::new();
    let candidates: Vec<Edge> = graph
        .edges
        .iter()
        .filter(|e| {
            e.cycle.status != Status::Obsolete
                && (targets.contains_key(&e.from) || targets.contains_key(&e.to))
        })
        .cloned()
        .collect();
    for a in candidates {
        let from = targets
            .get(&a.from)
            .cloned()
            .unwrap_or_else(|| a.from.clone());
        let to = targets.get(&a.to).cloned().unwrap_or_else(|| a.to.clone());
        let between_absorbed = targets.contains_key(&a.from) && targets.contains_key(&a.to);
        let mut new_id = None;
        if !between_absorbed && from != to {
            let id = edge_id(&from, &a.kind, &to);
            if let Some(existing) = graph.edge_mut(&id) {
                if !existing
                    .description
                    .split(" · ")
                    .any(|d| d == a.description)
                {
                    existing.description = format!("{} · {}", existing.description, a.description);
                }
                existing.sources = sources::merge(&existing.sources, &a.sources);
                existing.proximity = existing.proximity.max(a.proximity);
                let n = format!("received {} ({note})", a.id);
                if existing.cycle.status == Status::Obsolete {
                    lifecycle::revalidate(
                        &mut existing.cycle,
                        ReviewResult::Changed,
                        ctx.schema,
                        ctx.now,
                        &ctx.actor,
                        Some(&n),
                    );
                } else {
                    lifecycle::record_history(
                        &mut existing.cycle,
                        ctx.schema,
                        ctx.now,
                        HistoryKind::Changed,
                        &ctx.actor,
                        Some(&n),
                    );
                }
                touch(&mut existing.provenance, ctx);
            } else {
                let mut copy = a.clone();
                copy.id = id.clone();
                copy.from = from;
                copy.to = to;
                for s in copy.cycle.suspect_by.iter_mut() {
                    if let Some(t) = targets.get(&s.id) {
                        s.id = t.clone();
                    }
                }
                lifecycle::record_history(
                    &mut copy.cycle,
                    ctx.schema,
                    ctx.now,
                    HistoryKind::Changed,
                    &ctx.actor,
                    Some(&format!("redirected from {} ({note})", a.id)),
                );
                touch(&mut copy.provenance, ctx);
                graph.edges.push(copy);
            }
            new_id = Some(id);
        }
        let n = match &new_id {
            Some(id) => format!("redirected to {id} ({note})"),
            None => format!("between absorbed nodes ({note})"),
        };
        let e = graph
            .edges
            .iter_mut()
            .find(|e| e.id == a.id && e.cycle.status != Status::Obsolete)
            .expect("exists");
        lifecycle::revalidate(
            &mut e.cycle,
            ReviewResult::Invalid,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            Some(&n),
        );
        touch(&mut e.provenance, ctx);
        out.push(json!({"from": a.id, "to": new_id}));
    }
    out
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRequest {
    #[serde(default)]
    pub nodes: Vec<String>,
    #[serde(default)]
    pub canvases: Vec<String>,
    #[serde(default)]
    pub specs: Vec<String>,
    #[serde(default)]
    pub remove: Option<Box<LinkRequest>>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPlan {
    pub task: String,
    pub tag: String,
    pub add_nodes: Vec<String>,
    pub remove_nodes: Vec<String>,
    pub add_canvases: Vec<String>,
    pub remove_canvases: Vec<String>,
    pub add_specs: Vec<String>,
    pub remove_specs: Vec<String>,
    /// Requested items already in the wanted state.
    pub unchanged: Vec<String>,
}

/// Validates a link request without changing anything; every error at once.
pub fn plan_link(
    graph: &Graph,
    canvases: &[CanvasRef],
    task: &str,
    req: &LinkRequest,
    known_specs: Option<&[String]>,
) -> std::result::Result<LinkPlan, Vec<KgError>> {
    let (tid, tag) = task_id(task).map_err(|e| vec![e])?;
    let mut errors = Vec::new();
    let mut plan = LinkPlan {
        task: tid.clone(),
        tag,
        ..Default::default()
    };
    let empty = LinkRequest::default();
    let remove = req.remove.as_deref().unwrap_or(&empty);
    let mut seen = BTreeSet::new();
    for (field, list, adding) in [
        ("nodes", &req.nodes, true),
        ("remove.nodes", &remove.nodes, false),
    ] {
        for (i, id) in list.iter().enumerate() {
            let at = format!("{field}[{i}]");
            if !seen.insert(("n", id.clone())) {
                errors.push(KgError::invalid(format!("{id} appears twice")).at(at));
                continue;
            }
            let Some(n) = graph.node(id) else {
                errors.push(KgError::not_found(format!("node not found: {id}")).at(at));
                continue;
            };
            if is_extracted(n) {
                errors.push(
                    KgError::invalid(format!(
                        "{id} is extracted from code; extracted nodes never join a task"
                    ))
                    .at(at),
                );
                continue;
            }
            let has = has_task_tag(&n.tags, &tid);
            match (adding, has) {
                (true, false) => plan.add_nodes.push(id.clone()),
                (false, true) => plan.remove_nodes.push(id.clone()),
                _ => plan.unchanged.push(id.clone()),
            }
        }
    }
    for (field, list, adding) in [
        ("canvases", &req.canvases, true),
        ("remove.canvases", &remove.canvases, false),
    ] {
        for (i, id) in list.iter().enumerate() {
            let at = format!("{field}[{i}]");
            if !seen.insert(("c", id.clone())) {
                errors.push(KgError::invalid(format!("{id} appears twice")).at(at));
                continue;
            }
            let Some(c) = canvases.iter().find(|c| c.id == *id) else {
                errors.push(KgError::not_found(format!("canvas not found: {id}")).at(at));
                continue;
            };
            let has = has_task_tag(&c.tags, &tid);
            match (adding, has) {
                (true, false) => plan.add_canvases.push(id.clone()),
                (false, true) => plan.remove_canvases.push(id.clone()),
                _ => plan.unchanged.push(id.clone()),
            }
        }
    }
    let current_specs: Vec<String> = graph
        .tasks
        .get(&tid)
        .and_then(|t| t.extra.get("specs"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for (field, list, adding) in [
        ("specs", &req.specs, true),
        ("remove.specs", &remove.specs, false),
    ] {
        for (i, id) in list.iter().enumerate() {
            let at = format!("{field}[{i}]");
            if !seen.insert(("s", id.clone())) {
                errors.push(KgError::invalid(format!("{id} appears twice")).at(at));
                continue;
            }
            if adding && known_specs.is_some_and(|k| !k.contains(id)) {
                errors.push(
                    KgError::not_found(format!("unknown capability: {id}"))
                        .at(at)
                        .hint("list them with kg_spec_list"),
                );
                continue;
            }
            let has = current_specs.contains(id);
            match (adding, has) {
                (true, false) => plan.add_specs.push(id.clone()),
                (false, true) => plan.remove_specs.push(id.clone()),
                _ => plan.unchanged.push(id.clone()),
            }
        }
    }
    if errors.is_empty() {
        Ok(plan)
    } else {
        Err(errors)
    }
}

/// Applies the node and spec part of a link plan (canvases are documents: the caller updates them).
pub fn apply_link(graph: &mut Graph, plan: &LinkPlan, ctx: &Ctx) {
    let legacy = format!("{LEGACY_PREFIX}{}", plan.task);
    for id in &plan.add_nodes {
        let n = graph.node_mut(id).expect("planned");
        n.tags = text::tags(n.tags.iter().chain(std::iter::once(&plan.tag)));
        touch(&mut n.provenance, ctx);
    }
    for id in &plan.remove_nodes {
        let n = graph.node_mut(id).expect("planned");
        n.tags.retain(|t| *t != plan.tag && *t != legacy);
        touch(&mut n.provenance, ctx);
    }
    let touched = !plan.add_nodes.is_empty()
        || !plan.add_canvases.is_empty()
        || !plan.add_specs.is_empty()
        || !plan.remove_specs.is_empty();
    if touched {
        let t = graph
            .tasks
            .entry(plan.task.clone())
            .or_insert_with(|| Task {
                id: plan.task.clone(),
                state: TaskState::Open,
                opened_at: ctx.now,
                opened_by: ctx.actor.by.clone(),
                session: ctx.actor.session.clone(),
                syntheses: Vec::new(),
                extra: Default::default(),
            });
        if !plan.add_specs.is_empty() || !plan.remove_specs.is_empty() {
            let mut specs: Vec<String> = t
                .extra
                .get("specs")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            specs.retain(|s| !plan.remove_specs.contains(s));
            for s in &plan.add_specs {
                if !specs.contains(s) {
                    specs.push(s.clone());
                }
            }
            if specs.is_empty() {
                t.extra.remove("specs");
            } else {
                t.extra.insert("specs".into(), json!(specs));
            }
        }
    }
}

/// Markdown report of a task (to publish the result in a PR).
pub fn report(
    graph: &Graph,
    canvases: &[CanvasRef],
    task: &str,
    base_url: Option<&str>,
    now: Timestamp,
) -> Result<String> {
    let (tid, tag) = task_id(task)?;
    let members: Vec<&Node> = graph
        .nodes
        .iter()
        .filter(|n| has_task_tag(&n.tags, &tid) && !is_extracted(n))
        .collect();
    let docs: Vec<&CanvasRef> = canvases
        .iter()
        .filter(|c| has_task_tag(&c.tags, &tid))
        .collect();
    let entry = graph.tasks.get(&tid);
    if members.is_empty() && docs.is_empty() && entry.is_none() {
        return Err(KgError::new(
            "TASK_UNKNOWN",
            format!("no node, canvas or record of task {tid}"),
        )
        .at("task")
        .hint(format!("the task's nodes carry the tag {tag}")));
    }
    let active: Vec<&&Node> = members
        .iter()
        .filter(|n| lifecycle::effective_status(&n.cycle, now) != Status::Obsolete)
        .collect();
    let first = members.iter().map(|n| n.cycle.created_at).min();
    let last = members
        .iter()
        .map(|n| n.provenance.updated_at.unwrap_or(n.cycle.created_at))
        .max();
    let mut authors: BTreeSet<String> = members
        .iter()
        .map(|n| n.provenance.created_by.clone())
        .collect();
    authors.extend(
        members
            .iter()
            .filter_map(|n| n.provenance.updated_by.clone()),
    );
    let mut md = format!("## Task {tid}\n\n");
    if let Some(t) = entry {
        md.push_str(&format!(
            "- **State:** {}\n",
            if t.state == TaskState::Closed {
                "closed"
            } else {
                "open"
            }
        ));
    }
    if let (Some(a), Some(b)) = (first, last) {
        md.push_str(&format!(
            "- **Period:** {} → {}\n",
            time::format(a),
            time::format(b)
        ));
    }
    md.push_str(&format!(
        "- **Authors:** {}\n",
        authors.into_iter().collect::<Vec<_>>().join(", ")
    ));
    md.push_str(&format!(
        "- **Knowledge:** {} active node(s), {} total\n\n",
        active.len(),
        members.len()
    ));
    let section = |md: &mut String, title: &str, types: &[&str]| {
        let list: Vec<&&&Node> = active
            .iter()
            .filter(|n| types.contains(&n.kind.as_str()))
            .collect();
        if list.is_empty() {
            return;
        }
        md.push_str(&format!("### {title}\n\n"));
        for n in list {
            md.push_str(&format!("- **{}** — {} (`{}`)\n", n.title, n.summary, n.id));
        }
        md.push('\n');
    };
    section(&mut md, "Decisions", &["decision"]);
    section(&mut md, "Rules and flows", &["business-rule", "flow"]);
    section(
        &mut md,
        "Knowledge",
        &[
            "concept", "research", "service", "module", "file", "endpoint", "event", "table",
            "runbook",
        ],
    );
    let mut all_sources: Vec<Source> = Vec::new();
    for n in &active {
        all_sources = sources::merge(&all_sources, &n.sources);
    }
    if !all_sources.is_empty() {
        md.push_str("### Main sources\n\n");
        for s in all_sources.iter().take(15) {
            md.push_str(&format!("- {}\n", s.label()));
        }
        if all_sources.len() > 15 {
            md.push_str(&format!("- … and {} more\n", all_sources.len() - 15));
        }
        md.push('\n');
    }
    if !docs.is_empty() {
        md.push_str("### Canvases\n\n");
        for c in &docs {
            match base_url {
                Some(b) => md.push_str(&format!(
                    "- [{}]({}/canvas/{})\n",
                    c.title,
                    b.trim_end_matches('/'),
                    c.id
                )),
                None => md.push_str(&format!("- {} (`{}`)\n", c.title, c.id)),
            }
        }
        md.push('\n');
    }
    let pending: Vec<&&&Node> = active
        .iter()
        .filter(|n| {
            matches!(
                lifecycle::effective_status(&n.cycle, now),
                Status::Suspect | Status::Expired
            )
        })
        .collect();
    if !pending.is_empty() {
        md.push_str("### Pending review\n\n");
        for n in pending {
            md.push_str(&format!(
                "- {} (`{}`): {:?}\n",
                n.title,
                n.id,
                lifecycle::effective_status(&n.cycle, now)
            ));
        }
        md.push('\n');
    }
    if let Some(b) = base_url {
        md.push_str(&format!(
            "[Task page]({}/task/{tid})\n",
            b.trim_end_matches('/')
        ));
    }
    Ok(md)
}

/// Integrity checks for task records and their graph tags.
pub fn validate_registry(graph: &Graph) -> (Vec<KgError>, Vec<String>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for (id, task) in &graph.tasks {
        let label = format!("task {id}");
        if id.is_empty() || text::slugify(id) != *id || id.starts_with("task-") {
            errors.push(KgError::invalid(format!(
                "{label}: invalid id (use kebab-case without the 'task-' prefix)"
            )));
        }
        if task.id != *id {
            errors.push(KgError::invalid(format!(
                "{label}: record id does not match its key ({:?})",
                task.id
            )));
        }
        for (field, value) in [
            ("openedBy", task.opened_by.as_deref()),
            ("session", task.session.as_deref()),
        ] {
            if value.is_some_and(|value| value.trim().is_empty()) {
                errors.push(KgError::invalid(format!(
                    "{label}: '{field}' must be non-empty text"
                )));
            }
        }
        let closed_at = task.extra.get("closedAt");
        let closed_at_parsed = closed_at
            .and_then(serde_json::Value::as_str)
            .and_then(|value| time::parse(value).ok());
        if closed_at.is_some() && closed_at_parsed.is_none() {
            errors.push(KgError::invalid(format!(
                "{label}: 'closedAt' must be a valid timestamp"
            )));
        }
        match (task.state, closed_at) {
            (TaskState::Closed, None) => errors.push(KgError::invalid(format!(
                "{label}: closed task has no 'closedAt'"
            ))),
            (TaskState::Open, Some(_)) => errors.push(KgError::invalid(format!(
                "{label}: open task must not have 'closedAt'"
            ))),
            _ => {}
        }
        if closed_at_parsed.is_some_and(|at| at < task.opened_at) {
            errors.push(KgError::invalid(format!(
                "{label}: closedAt is before openedAt"
            )));
        }
        for field in ["closedBy", "closeSession"] {
            if task
                .extra
                .get(field)
                .is_some_and(|value| !value.as_str().is_some_and(|s| !s.trim().is_empty()))
            {
                errors.push(KgError::invalid(format!(
                    "{label}: '{field}' must be non-empty text"
                )));
            }
        }
        if let Some(specs) = task.extra.get("specs") {
            if let Some(specs) = specs.as_array().filter(|specs| {
                specs
                    .iter()
                    .all(|spec| spec.as_str().is_some_and(|value| !value.trim().is_empty()))
            }) {
                let mut seen = BTreeSet::new();
                for spec in specs {
                    let spec = spec.as_str().expect("validated above");
                    if !seen.insert(spec) {
                        errors.push(KgError::invalid(format!(
                            "{label}: 'specs' repeats capability {spec:?}"
                        )));
                    }
                }
            } else {
                errors.push(KgError::invalid(format!(
                    "{label}: 'specs' must be a list of capabilities"
                )));
            }
        }
        for (i, synthesis) in task.syntheses.iter().enumerate() {
            let Some(synthesis) = synthesis.as_str() else {
                errors.push(
                    KgError::invalid(format!("{label}: synthesis must be a node id"))
                        .at(format!("tasks.{id}.syntheses[{i}]")),
                );
                continue;
            };
            match graph.node(synthesis) {
                None => errors.push(KgError::invalid(format!(
                    "{label}: synthesis does not exist ({synthesis})"
                ))),
                Some(node) if !has_task_tag(&node.tags, id) => warnings.push(format!(
                    "{label}: synthesis {synthesis} has no task-{id} tag"
                )),
                Some(_) => {}
            }
        }
    }

    let nodes: HashMap<&str, &Node> = graph
        .nodes
        .iter()
        .map(|node| (node.id.as_str(), node))
        .collect();
    for node in &graph.nodes {
        let consolidated = node
            .extra
            .get(CONSOLIDATED_INTO)
            .or_else(|| node.extra.get("legacy:consolidadoEm"));
        let merged = node
            .extra
            .get(crate::merge::MERGED_INTO)
            .or_else(|| node.extra.get("fundidoEm"));
        for value in [consolidated, merged].into_iter().flatten() {
            let Some(target) = value.as_str() else {
                errors.push(KgError::invalid(format!(
                    "node {}: merge/consolidation target must be a node id",
                    node.id
                )));
                continue;
            };
            let Some(target_node) = nodes.get(target) else {
                errors.push(KgError::invalid(format!(
                    "node {}: merge/consolidation target does not exist ({target})",
                    node.id
                )));
                continue;
            };
            if target == node.id {
                errors.push(KgError::invalid(format!(
                    "node {}: cannot be consolidated into itself",
                    node.id
                )));
                continue;
            }
            if consolidated_into(target_node).is_some()
                || target_node.extra.contains_key(crate::merge::MERGED_INTO)
            {
                warnings.push(format!(
                    "node {}: merged/consolidated into {target}, which was also merged/consolidated",
                    node.id
                ));
            }
            if node.cycle.status != Status::Obsolete {
                warnings.push(format!(
                    "node {}: merged/consolidated into {target} but is not obsolete",
                    node.id
                ));
            }
        }
    }

    let tagged_tasks: BTreeSet<String> = graph
        .nodes
        .iter()
        .filter(|node| !is_extracted(node))
        .flat_map(|node| tasks_of(&node.tags))
        .collect();
    for task_id in tagged_tasks {
        if !graph.tasks.contains_key(&task_id) {
            warnings.push(format!("task {task_id} has no registry record"));
        }
    }
    (errors, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::NewEdge;
    use crate::schema::Schema;
    use std::path::Path;

    fn src(r: &str) -> Source {
        Source {
            kind: SourceKind::Conversation,
            repo: None,
            path: None,
            lines: None,
            url: None,
            reference: Some(r.into()),
            hash: None,
            commit: None,
            uncommitted: false,
            at: None,
        }
    }

    fn add(g: &mut Graph, c: &Ctx, kind: &str, title: &str, tags: &[&str]) -> String {
        ops::add_node(
            g,
            NewNode {
                kind: kind.into(),
                title: title.into(),
                summary: format!("{title}."),
                tags: tags.iter().map(|t| t.to_string()).collect(),
                sources: vec![src(title)],
                ..Default::default()
            },
            c,
        )
        .unwrap()
        .id
    }

    fn link(g: &mut Graph, c: &Ctx, from: &str, kind: &str, to: &str) {
        ops::link(
            g,
            NewEdge {
                from: from.into(),
                kind: kind.into(),
                to: to.into(),
                description: "why".into(),
                ..Default::default()
            },
            c,
        )
        .unwrap();
    }

    #[test]
    fn dossier_close_and_report() {
        let schema = Schema::default();
        let c = Ctx {
            schema: &schema,
            root: Path::new("/"),
            now: time::now(),
            actor: Actor::new("claude", Some("s1".into())),
            secret_confirmed: false,
        };
        let mut g = Graph::default();
        let r1 = add(&mut g, &c, "research", "Probe one", &["task-ie-1"]);
        let r2 = add(&mut g, &c, "research", "Probe two", &["tarefa-ie-1"]);
        let k = add(&mut g, &c, "concept", "Kept fact", &["task-ie-1"]);
        let out = add(&mut g, &c, "service", "Outside", &[]);
        link(&mut g, &c, &r1, "related-to", &out);
        link(&mut g, &c, &r2, "depends-on", &k);
        link(&mut g, &c, &k, "depends-on", &out);

        let d = dossier(&g, &[], "IE-1", c.now).unwrap();
        assert_eq!(d["total"], 3);
        assert_eq!(d["candidates"], json!([r1.clone(), r2.clone()]));
        assert_eq!(d["byType"]["concept"][0]["candidate"], false);

        let syn = Synthesis {
            kind: "decision".into(),
            title: "What we decided".into(),
            summary: "The outcome.".into(),
            ..Default::default()
        };
        // k is referenced from outside by a specific edge: not absorbable
        let err = close(
            &mut g.clone(),
            "ie-1",
            vec![syn.clone()],
            vec![Absorb::Id(k.clone())],
            &[],
            None,
            &c,
        )
        .unwrap_err();
        assert_eq!(err.code, "ABSORB_REFERENCED");
        let res = close(
            &mut g,
            "ie-1",
            vec![syn.clone()],
            vec![Absorb::Id(r1.clone()), Absorb::Id(r2.clone())],
            &[],
            None,
            &c,
        )
        .unwrap();
        let sid = "decision:what-we-decided";
        assert_eq!(res.absorbed.len(), 2);
        assert_eq!(g.node(&r1).unwrap().cycle.status, Status::Obsolete);
        assert_eq!(consolidated_into(g.node(&r2).unwrap()), Some(sid));
        assert!(g.edge(&edge_id(sid, "related-to", &out)).is_some());
        assert!(g.edge(&edge_id(sid, "depends-on", &k)).is_some());
        assert_eq!(g.node(sid).unwrap().sources.len(), 2);
        assert_eq!(g.tasks["ie-1"].state, TaskState::Closed);
        assert!(ops::validate_graph(&g, &schema).is_empty());
        // re-applying changes nothing
        let before = g.clone();
        close(
            &mut g,
            "ie-1",
            vec![syn],
            vec![Absorb::Id(r1.clone())],
            &[],
            None,
            &c,
        )
        .unwrap();
        assert_eq!(ChangeSet::between(&before, &g).upsert_nodes.len(), 0);

        let md = report(&g, &[], "ie-1", Some("http://kg"), c.now).unwrap();
        assert!(md.contains("### Decisions"));
        assert!(md.contains("What we decided"));
    }

    #[test]
    fn task_registry_checks_specs_and_merged_node_targets() {
        let schema = Schema::default();
        let c = Ctx {
            schema: &schema,
            root: Path::new("/"),
            now: time::now(),
            actor: Actor::new("test", None),
            secret_confirmed: false,
        };
        let mut graph = Graph::default();
        let id = add(&mut graph, &c, "concept", "Merged node", &[]);
        graph
            .node_mut(&id)
            .unwrap()
            .extra
            .insert(crate::merge::MERGED_INTO.into(), json!("concept:missing"));
        graph.tasks.insert(
            "a".into(),
            Task {
                id: "a".into(),
                state: TaskState::Open,
                opened_at: c.now,
                opened_by: None,
                session: None,
                syntheses: vec![],
                extra: BTreeMap::from([("specs".into(), json!(["kg/model", "kg/model"]))]),
            },
        );
        let (errors, _) = validate_registry(&graph);
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("repeats capability"))
        );
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("target does not exist"))
        );
    }

    #[test]
    fn link_plan() {
        let schema = Schema::default();
        let c = Ctx {
            schema: &schema,
            root: Path::new("/"),
            now: time::now(),
            actor: Actor::new("claude", None),
            secret_confirmed: false,
        };
        let mut g = Graph::default();
        let a = add(&mut g, &c, "concept", "A", &[]);
        let b = add(&mut g, &c, "concept", "B", &["tarefa-x"]);
        let canvases = vec![CanvasRef {
            id: "cv".into(),
            title: "Cv".into(),
            ..Default::default()
        }];
        let req = LinkRequest {
            nodes: vec![a.clone()],
            canvases: vec!["cv".into()],
            specs: vec!["kg/model".into()],
            remove: Some(Box::new(LinkRequest {
                nodes: vec![b.clone()],
                ..Default::default()
            })),
        };
        let plan = plan_link(&g, &canvases, "x", &req, None).unwrap();
        assert_eq!(plan.add_nodes, vec![a.clone()]);
        assert_eq!(plan.remove_nodes, vec![b.clone()]);
        assert_eq!(plan.add_canvases, vec!["cv".to_string()]);
        apply_link(&mut g, &plan, &c);
        assert!(has_task_tag(&g.node(&a).unwrap().tags, "x"));
        assert!(!has_task_tag(&g.node(&b).unwrap().tags, "x"));
        assert_eq!(g.tasks["x"].extra["specs"], json!(["kg/model"]));
        let bad = LinkRequest {
            nodes: vec!["nope:x".into(), a.clone(), a],
            ..Default::default()
        };
        assert_eq!(
            plan_link(&g, &canvases, "x", &bad, None).unwrap_err().len(),
            2
        );
    }
}
