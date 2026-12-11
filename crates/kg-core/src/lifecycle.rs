//! Review lifecycle: expiry, revalidation, consolidation levels and suspicion propagation.
//!
//! Port of the legacy `ciclo.py`; behaviour is kept identical (see the tests at the bottom).

use std::collections::HashSet;

use crate::model::*;
use crate::schema::{Direction, NON_PROPAGATING, Schema};
use crate::time::Timestamp;

pub const DEPENDENCY_PREFIX: &str = "dependency: ";

pub fn new_cycle(schema: &Schema, now: Timestamp) -> Cycle {
    Cycle {
        created_at: now,
        validated_at: now,
        next_review_at: now + schema.interval(0),
        level: 0,
        stable_streak: 0,
        reviews: 0,
        status: Status::Active,
        history: Vec::new(),
        divergences: Vec::new(),
        suspect_by: Vec::new(),
        status_before_suspect: None,
    }
}

pub fn is_expired(cycle: &Cycle, now: Timestamp) -> bool {
    cycle.status != Status::Obsolete && cycle.next_review_at <= now
}

/// Status as seen by readers: obsolete/suspect as stored, otherwise expired when past due.
pub fn effective_status(cycle: &Cycle, now: Timestamp) -> Status {
    match cycle.status {
        Status::Obsolete | Status::Suspect => cycle.status,
        _ if is_expired(cycle, now) => Status::Expired,
        _ => Status::Active,
    }
}

/// Appends a history entry without touching level, status or due date.
pub fn record_history(
    cycle: &mut Cycle,
    schema: &Schema,
    now: Timestamp,
    kind: HistoryKind,
    actor: &Actor,
    note: Option<&str>,
) {
    cycle.history.push(HistoryEntry {
        at: now,
        result: kind,
        by: actor.by.clone(),
        session: actor.session.clone(),
        note: note.map(str::to_string),
    });
    let max = schema.lifecycle.max_history.max(1);
    if cycle.history.len() > max {
        let drop = cycle.history.len() - max;
        cycle.history.drain(..drop);
    }
}

/// Applies the consolidation rule to an item's cycle.
pub fn revalidate(
    cycle: &mut Cycle,
    result: ReviewResult,
    schema: &Schema,
    now: Timestamp,
    actor: &Actor,
    note: Option<&str>,
) {
    cycle.reviews += 1;
    cycle.validated_at = now;
    match result {
        ReviewResult::Unchanged => {
            cycle.stable_streak += 1;
            if cycle.stable_streak >= schema.lifecycle.reviews_to_promote {
                if cycle.level < schema.max_level() {
                    cycle.level += 1;
                }
                cycle.stable_streak = 0;
            }
        }
        ReviewResult::Changed => {
            cycle.level = cycle
                .level
                .saturating_sub(schema.lifecycle.demotion_on_change);
            cycle.stable_streak = 0;
        }
        ReviewResult::Invalid => {}
    }
    if result == ReviewResult::Invalid {
        cycle.status = Status::Obsolete;
    } else {
        cycle.status = Status::Active;
        cycle.next_review_at = now + schema.interval(cycle.level);
        cycle.divergences.clear();
    }
    // revalidated: any propagated suspicion was settled by the agent
    cycle.suspect_by.clear();
    cycle.status_before_suspect = None;
    record_history(cycle, schema, now, result.into(), actor, note);
}

/// The item's own divergences (sources), without the `dependency: <id>` ones from propagation.
pub fn own_divergences(cycle: &Cycle) -> Vec<&String> {
    cycle
        .divergences
        .iter()
        .filter(|d| !d.starts_with(DEPENDENCY_PREFIX))
        .collect()
}

/// IDs of origins that propagated suspicion to this item.
pub fn suspicion_origins(cycle: &Cycle) -> Vec<&str> {
    cycle
        .suspect_by
        .iter()
        .map(|entry| entry.id.as_str())
        .collect()
}

/// Suspicion from the item's own sources: replaces source divergences, keeps inherited ones.
pub fn mark_suspect(cycle: &mut Cycle, divergences: Vec<String>, now: Timestamp) -> bool {
    if cycle.status == Status::Obsolete {
        return false;
    }
    let inherited: Vec<String> = cycle
        .divergences
        .iter()
        .filter(|d| d.starts_with(DEPENDENCY_PREFIX))
        .cloned()
        .collect();
    cycle.status = Status::Suspect;
    cycle.next_review_at = now;
    let mut all = divergences;
    for d in inherited {
        if !all.contains(&d) {
            all.push(d);
        }
    }
    cycle.divergences = all;
    true
}

fn suspect(
    cycle: &mut Cycle,
    origin: &str,
    now: Timestamp,
    actor: &Actor,
    cause: SuspicionCause,
) -> bool {
    if cycle.status == Status::Obsolete {
        return false;
    }
    let entry = SuspectBy {
        id: origin.to_string(),
        cause,
        at: now,
        by: actor.by.clone(),
        session: actor.session.clone(),
    };
    if let Some(pos) = cycle.suspect_by.iter().position(|e| e.id == origin) {
        // a withdrawable suspicion (source changed) becomes permanent if the origin turns out changed
        if cycle.suspect_by[pos].cause != SuspicionCause::SourceChanged
            || cause == SuspicionCause::SourceChanged
        {
            return false;
        }
        cycle.suspect_by[pos] = entry;
        return true;
    }
    if cycle.status != Status::Suspect {
        cycle.status_before_suspect = Some(cycle.status);
        cycle.status = Status::Suspect;
    } else if cycle.suspect_by.is_empty()
        && own_divergences(cycle).is_empty()
        && cycle.status_before_suspect.is_none()
    {
        // legacy suspect without a divergence explaining it: withdrawal must not make it active
        cycle.status_before_suspect = Some(Status::Suspect);
    }
    cycle.suspect_by.push(entry);
    let text = format!("{DEPENDENCY_PREFIX}{origin}");
    if !cycle.divergences.contains(&text) {
        cycle.divergences.push(text);
    }
    true
}

/// Propagates suspicion from a changed node to the edges touching each reached node and to its
/// dependents, up to `lifecycle.propagationDepth` hops, following only configured relations.
/// With `mark_origin_edges = false` the origin's own edges are skipped (they are about to become
/// obsolete). Returns the ids marked now, in marking order.
pub fn propagate_suspicion(
    graph: &mut Graph,
    origin: &str,
    schema: &Schema,
    now: Timestamp,
    actor: &Actor,
    cause: SuspicionCause,
    mark_origin_edges: bool,
) -> Vec<String> {
    let mut marked = Vec::new();
    let mut visited: HashSet<String> = HashSet::from([origin.to_string()]);
    let mut frontier = vec![origin.to_string()];
    let node_index: std::collections::HashMap<String, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    for _ in 0..schema.lifecycle.propagation_depth {
        let mut next = Vec::new();
        for nid in &frontier {
            for ei in 0..graph.edges.len() {
                let (from, to, kind) = {
                    let e = &graph.edges[ei];
                    if (e.from != *nid && e.to != *nid) || e.cycle.status == Status::Obsolete {
                        continue;
                    }
                    (e.from.clone(), e.to.clone(), e.kind.clone())
                };
                let touches_origin = from == origin || to == origin;
                if (mark_origin_edges || !touches_origin)
                    && suspect(&mut graph.edges[ei].cycle, origin, now, actor, cause)
                {
                    marked.push(graph.edges[ei].id.clone());
                }
                let direction = if NON_PROPAGATING.contains(&kind.as_str()) {
                    None
                } else {
                    schema.lifecycle.propagation.get(&kind).copied()
                };
                let (neighbour, passes) = if to == *nid {
                    (
                        from,
                        matches!(direction, Some(Direction::Source | Direction::Both)),
                    )
                } else {
                    (
                        to,
                        matches!(direction, Some(Direction::Target | Direction::Both)),
                    )
                };
                if !passes || visited.contains(&neighbour) {
                    continue;
                }
                let Some(&ni) = node_index.get(&neighbour) else {
                    continue;
                };
                visited.insert(neighbour.clone());
                if graph.nodes[ni].cycle.status == Status::Obsolete {
                    continue;
                }
                if suspect(&mut graph.nodes[ni].cycle, origin, now, actor, cause) {
                    marked.push(neighbour.clone());
                }
                next.push(neighbour);
            }
        }
        frontier = next;
    }
    marked
}

/// The origin was confirmed `unchanged`: withdraws the source-change suspicions it caused.
/// Returns the ids that lost the propagated suspicion.
pub fn withdraw_suspicion(graph: &mut Graph, origin: &str) -> Vec<String> {
    let text = format!("{DEPENDENCY_PREFIX}{origin}");
    let mut withdrawn = Vec::new();
    let cycles = graph
        .nodes
        .iter_mut()
        .map(|n| (n.id.clone(), &mut n.cycle))
        .chain(graph.edges.iter_mut().map(|e| (e.id.clone(), &mut e.cycle)));
    for (id, c) in cycles {
        if !c
            .suspect_by
            .iter()
            .any(|e| e.id == origin && e.cause == SuspicionCause::SourceChanged)
        {
            continue;
        }
        c.suspect_by.retain(|e| e.id != origin);
        c.divergences.retain(|d| *d != text);
        if c.divergences.is_empty() && c.status == Status::Suspect {
            c.status = match c.status_before_suspect {
                Some(s @ (Status::Active | Status::Expired | Status::Suspect)) => s,
                _ => Status::Active,
            };
        }
        if c.suspect_by.is_empty() {
            c.status_before_suspect = None;
        }
        withdrawn.push(id);
    }
    withdrawn
}
