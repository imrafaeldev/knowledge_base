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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::parse;

    fn t(s: &str) -> Timestamp {
        parse(s).unwrap()
    }

    #[test]
    fn promotion_and_demotion() {
        let s = Schema::default();
        let now = t("2026-01-01T00:00:00Z");
        let mut c = new_cycle(&s, now);
        assert_eq!(
            crate::time::format(c.next_review_at),
            "2026-01-08T00:00:00Z"
        );
        let a = Actor::default();
        revalidate(&mut c, ReviewResult::Unchanged, &s, now, &a, None);
        assert_eq!((c.level, c.stable_streak), (0, 1));
        revalidate(&mut c, ReviewResult::Unchanged, &s, now, &a, None);
        assert_eq!((c.level, c.stable_streak), (1, 0));
        assert_eq!(
            crate::time::format(c.next_review_at),
            "2026-01-15T00:00:00Z"
        );
        revalidate(&mut c, ReviewResult::Changed, &s, now, &a, None);
        assert_eq!(c.level, 0);
        revalidate(&mut c, ReviewResult::Invalid, &s, now, &a, None);
        assert_eq!(c.status, Status::Obsolete);
        assert_eq!(c.history.len(), 4);
        assert!(!is_expired(&c, t("2030-01-01T00:00:00Z")));
    }

    #[test]
    fn history_is_capped() {
        let mut s = Schema::default();
        s.lifecycle.max_history = 3;
        let now = t("2026-01-01T00:00:00Z");
        let mut c = new_cycle(&s, now);
        for _ in 0..5 {
            revalidate(
                &mut c,
                ReviewResult::Unchanged,
                &s,
                now,
                &Actor::default(),
                None,
            );
        }
        assert_eq!(c.history.len(), 3);
    }

    #[test]
    fn public_cycle_helpers_match_python_on_the_same_fixture() {
        use std::path::Path;
        use std::process::Command;

        let fixture = serde_json::json!({
            "dates": [
                "2026-02-03T03:04:05+03:00",
                "2026-02-03T00:04:05",
                "2026-02-03"
            ],
            "now": "2026-02-03T00:00:00Z",
            "reviewAt": "2026-02-05T00:00:00Z",
            "schema": {
                "tiposRelacao": ["depende-de", "relacionado-a"],
                "ciclo": {
                    "intervalosDias": [2, 10],
                    "revisoesParaPromover": 1,
                    "rebaixamentoPorAlteracao": 1,
                    "historicoMaximo": 2,
                    "propagacao": {"depende-de": "origem"},
                    "profundidadePropagacao": 1
                }
            }
        });
        let script = r#"
import json, sys
from kglib import ciclo
fixture = json.loads(sys.argv[1])
schema = fixture["schema"]
now = ciclo.parse_data(fixture["now"])
cycle = ciclo.novo_ciclo(schema, now)
initial_cycle = dict(cycle)
item = {"ciclo": cycle}
ciclo.registrar_historico(item, schema, now, "inalterado", "tester", "discarded", "s-1")
ciclo.registrar_historico(item, schema, now, "inalterado", "tester", "history", "s-1")
recorded_history = list(item["ciclo"]["historico"])
ciclo.revalidar(item, "inalterado", schema, ciclo.parse_data(fixture["reviewAt"]), "tester", "review", "s-1")
mark = {"ciclo": {
    "status": "ativo",
    "proximaRevisao": fixture["now"],
    "divergencias": ["dependencia: origin"]
}}
marked = ciclo.marcar_suspeito(mark, ["alterada: file"], now)
suspects = {"ciclo": {"suspeitoPor": [{"id": "origin-1"}, {"id": "origin-2"}]}}
due = {"ciclo": {"status": "ativo", "proximaRevisao": fixture["reviewAt"]}}
suspect = {"ciclo": {"status": "suspeito", "proximaRevisao": fixture["now"]}}
obsolete = {"ciclo": {"status": "obsoleto", "proximaRevisao": fixture["now"]}}
mapa, profundidade = ciclo.config_propagacao(schema)
print(json.dumps({
    "dates": [ciclo.formatar(ciclo.parse_data(value)) for value in fixture["dates"]],
    "levels": [ciclo.nivel_maximo(schema), int(ciclo.intervalo(schema, 1).total_seconds() / 86400)],
    "cycle": {
        "created": initial_cycle["criadoEm"], "validated": initial_cycle["validadoEm"],
        "next": initial_cycle["proximaRevisao"], "level": initial_cycle["nivel"],
        "stable": initial_cycle["sequenciaEstavel"], "reviews": initial_cycle["revisoes"],
        "status": initial_cycle["status"]
    },
    "due": [
        ciclo.esta_vencido(due, ciclo.parse_data(fixture["reviewAt"])),
        ciclo.status_efetivo(due, ciclo.parse_data(fixture["reviewAt"])),
        ciclo.esta_vencido(obsolete, now),
        ciclo.status_efetivo(suspect, now)
    ],
    "review": {
        "validated": item["ciclo"]["validadoEm"],
        "next": item["ciclo"]["proximaRevisao"],
        "level": item["ciclo"]["nivel"],
        "stable": item["ciclo"]["sequenciaEstavel"],
        "reviews": item["ciclo"]["revisoes"],
        "status": item["ciclo"]["status"],
        "history": item["ciclo"]["historico"]
    },
    "recordedHistory": recorded_history,
    "ownDivergences": ciclo.divergencias_proprias({
        "ciclo": {"divergencias": ["alterada: file", "dependencia: origin"]}
    }),
    "marked": [
        marked, mark["ciclo"]["status"], mark["ciclo"]["proximaRevisao"],
        [d.replace("dependencia: ", "dependency: ") for d in mark["ciclo"]["divergencias"]]
    ],
    "origins": ciclo.ids_suspeito_por(suspects),
    "propagation": [mapa["depende-de"], profundidade],
    "configErrors": len(ciclo.erros_config_propagacao(schema))
}))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

        let now = t("2026-02-03T00:00:00Z");
        let review_at = t("2026-02-05T00:00:00Z");
        let schema = Schema {
            relation_types: vec!["depends-on".into(), "related-to".into()],
            lifecycle: crate::schema::LifecycleConfig {
                intervals_days: vec![2, 10],
                reviews_to_promote: 1,
                demotion_on_change: 1,
                max_history: 2,
                propagation: [("depends-on".into(), Direction::Source)].into(),
                propagation_depth: 1,
            },
            ..Default::default()
        };

        let cycle = new_cycle(&schema, now);
        let mut reviewed = cycle.clone();
        let actor = Actor::new("tester", Some("s-1".into()));
        record_history(
            &mut reviewed,
            &schema,
            now,
            HistoryKind::Unchanged,
            &actor,
            Some("discarded"),
        );
        record_history(
            &mut reviewed,
            &schema,
            now,
            HistoryKind::Unchanged,
            &actor,
            Some("history"),
        );
        let recorded_history = reviewed.history.clone();
        revalidate(
            &mut reviewed,
            ReviewResult::Unchanged,
            &schema,
            review_at,
            &actor,
            Some("review"),
        );

        let mut marked = Cycle {
            status: Status::Active,
            next_review_at: now,
            divergences: vec!["dependency: origin".into()],
            ..cycle.clone()
        };
        let did_mark = mark_suspect(&mut marked, vec!["alterada: file".into()], now);
        let suspect_by = vec![
            SuspectBy {
                id: "origin-1".into(),
                cause: SuspicionCause::SourceChanged,
                at: now,
                by: None,
                session: None,
            },
            SuspectBy {
                id: "origin-2".into(),
                cause: SuspicionCause::ContentUpdated,
                at: now,
                by: None,
                session: None,
            },
        ];
        let mut due = cycle.clone();
        due.next_review_at = review_at;
        let mut suspect_cycle = cycle.clone();
        suspect_cycle.status = Status::Suspect;
        let mut obsolete = cycle.clone();
        obsolete.status = Status::Obsolete;
        let actual = serde_json::json!({
            "dates": fixture["dates"].as_array().unwrap().iter().map(|value| {
                crate::time::format(crate::time::parse(value.as_str().unwrap()).unwrap())
            }).collect::<Vec<_>>(),
            "levels": [schema.max_level(), schema.interval(1).num_days()],
            "cycle": {
                "created": crate::time::format(cycle.created_at),
                "validated": crate::time::format(cycle.validated_at),
                "next": crate::time::format(cycle.next_review_at),
                "level": cycle.level,
                "stable": cycle.stable_streak,
                "reviews": cycle.reviews,
                "status": "ativo"
            },
            "due": [
                is_expired(&due, review_at),
                match effective_status(&due, review_at) {
                    Status::Active => "ativo",
                    Status::Expired => "vencido",
                    Status::Suspect => "suspeito",
                    Status::Obsolete => "obsoleto"
                },
                is_expired(&obsolete, now),
                match effective_status(&suspect_cycle, now) {
                    Status::Active => "ativo",
                    Status::Expired => "vencido",
                    Status::Suspect => "suspeito",
                    Status::Obsolete => "obsoleto"
                }
            ],
            "review": {
                "validated": crate::time::format(reviewed.validated_at),
                "next": crate::time::format(reviewed.next_review_at),
                "level": reviewed.level,
                "stable": reviewed.stable_streak,
                "reviews": reviewed.reviews,
                "status": "ativo",
                "history": reviewed.history.iter().map(|entry| serde_json::json!({
                    "em": crate::time::format(entry.at),
                    "resultado": "inalterado",
                    "por": entry.by,
                    "sessao": entry.session,
                    "nota": entry.note
                })).collect::<Vec<_>>()
            },
            "recordedHistory": recorded_history.iter().map(|entry| serde_json::json!({
                "em": crate::time::format(entry.at),
                "resultado": "inalterado",
                "por": entry.by,
                "sessao": entry.session,
                "nota": entry.note
            })).collect::<Vec<_>>(),
            "ownDivergences": own_divergences(&Cycle {
                divergences: vec!["alterada: file".into(), "dependency: origin".into()],
                ..cycle.clone()
            }),
            "marked": [
                did_mark,
                "suspeito",
                crate::time::format(marked.next_review_at),
                marked.divergences
            ],
            "origins": suspicion_origins(&Cycle { suspect_by, ..cycle.clone() }),
            "propagation": ["origem", schema.lifecycle.propagation_depth],
            "configErrors": schema.errors().len()
        });
        assert_eq!(actual, expected);
    }

    #[test]
    fn suspicion_propagation_matches_python_on_the_same_graph() {
        use std::path::Path;
        use std::process::Command;

        let now = t("2026-02-03T00:00:00Z");
        let fixture = serde_json::json!({
            "now": crate::time::format(now),
            "schema": {
                "ciclo": {
                    "propagacao": {"depende-de": "origem"},
                    "profundidadePropagacao": 1
                }
            },
            "graph": {
                "nos": [
                    {"id": "origin", "ciclo": {"status": "ativo"}},
                    {"id": "dependent", "ciclo": {"status": "ativo"}}
                ],
                "arestas": [{
                    "id": "edge-1", "origem": "dependent", "tipo": "depende-de",
                    "destino": "origin", "ciclo": {"status": "ativo"}
                }]
            }
        });
        let script = r#"
import json, sys
from kglib import ciclo
fixture = json.loads(sys.argv[1])
now = ciclo.parse_data(fixture["now"])
graph = fixture["graph"]
marked = ciclo.propagar_suspeita(
    graph, "origin", fixture["schema"], now, "tester", "s-1"
)
def snapshot():
    items = graph["nos"] + graph["arestas"]
    return [{
        "id": item["id"],
        "status": {"ativo": "active", "suspeito": "suspect"}[item["ciclo"]["status"]],
        "divergences": [d.replace("dependencia: ", "dependency: ")
                        for d in item["ciclo"].get("divergencias", [])],
        "origins": ciclo.ids_suspeito_por(item)
    } for item in items]
propagated = snapshot()
withdrawn = ciclo.retirar_suspeita(graph, "origin")
print(json.dumps({"marked": marked, "propagated": propagated,
                  "withdrawn": withdrawn, "after": snapshot()}))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

        let schema = Schema {
            lifecycle: crate::schema::LifecycleConfig {
                propagation: [("depends-on".into(), Direction::Source)].into(),
                propagation_depth: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let cycle = new_cycle(&schema, now);
        let mut graph = Graph {
            nodes: ["origin", "dependent"]
                .into_iter()
                .map(|id| {
                    serde_json::from_value(serde_json::json!({
                        "id": id, "type": "concept", "title": id, "summary": "fixture",
                        "cycle": cycle
                    }))
                    .unwrap()
                })
                .collect(),
            edges: vec![
                serde_json::from_value(serde_json::json!({
                    "id": "edge-1", "from": "dependent", "type": "depends-on", "to": "origin",
                    "description": "fixture", "proximity": 0.5, "cycle": cycle
                }))
                .unwrap(),
            ],
            ..Default::default()
        };
        let actor = Actor::new("tester", Some("s-1".into()));
        let marked = propagate_suspicion(
            &mut graph,
            "origin",
            &schema,
            now,
            &actor,
            SuspicionCause::SourceChanged,
            true,
        );
        let snapshot = |graph: &Graph| {
            graph
                .nodes
                .iter()
                .map(|node| {
                    serde_json::json!({
                        "id": node.id,
                        "status": node.cycle.status.as_str(),
                        "divergences": node.cycle.divergences,
                        "origins": suspicion_origins(&node.cycle)
                    })
                })
                .chain(graph.edges.iter().map(|edge| {
                    serde_json::json!({
                        "id": edge.id,
                        "status": edge.cycle.status.as_str(),
                        "divergences": edge.cycle.divergences,
                        "origins": suspicion_origins(&edge.cycle)
                    })
                }))
                .collect::<Vec<_>>()
        };
        let propagated = snapshot(&graph);
        let withdrawn = withdraw_suspicion(&mut graph, "origin");
        let actual = serde_json::json!({
            "marked": marked,
            "propagated": propagated,
            "withdrawn": withdrawn,
            "after": snapshot(&graph)
        });
        assert_eq!(actual, expected);
    }
}
