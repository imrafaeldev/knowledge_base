//! Node merge and edge retype (legacy `modelo.fundir` / `modelo.retipar`).
//!
//! Every check happens before the graph is touched: on error nothing changed.

use serde::Serialize;
use serde_json::Value;

use crate::lifecycle;
use crate::model::*;
use crate::ops::{Ctx, MAX_ALIASES, clean_aliases, new_provenance, touch, validate_node_fields};
use crate::sources;
use crate::text;
use crate::{KgError, Result};

/// Relation the merge creates from the kept node to the absorbed one.
pub const MERGE_RELATION: &str = "replaces";
/// Tag of nodes and edges maintained by structural extraction.
pub const EXTRACTED_TAG: &str = "extracted";
/// Extra field of an absorbed node pointing at the node it was merged into.
pub const MERGED_INTO: &str = "mergedInto";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeOutcome {
    pub kept: Node,
    pub absorbed: Node,
    pub moved_edges: Vec<Moved>,
    pub merged_edges: Vec<Moved>,
    pub obsoleted_edges: Vec<String>,
    pub replaces: String,
    pub warnings: Vec<String>,
}

/// Final node of a merge chain (A merged into B, B into C → C); `None` if `id` was not merged.
pub fn merge_target(graph: &Graph, id: &str) -> Option<String> {
    let mut current = id.to_string();
    let mut seen = std::collections::HashSet::from([current.clone()]);
    while let Some(next) = graph
        .node(&current)
        .and_then(|n| n.extra.get(MERGED_INTO))
        .and_then(Value::as_str)
    {
        current = next.to_string();
        if !seen.insert(current.clone()) {
            break;
        }
    }
    (current != id).then_some(current)
}

/// Merges the node `absorb` into `keep`: edges are redirected (merged with equivalent ones),
/// sources, tags and aliases merged (the absorbed title becomes an alias), the absorbed node
/// becomes obsolete with `mergedInto`, and a `replaces` edge keep → absorb records the merge.
/// Counts as a `changed` review of the kept node.
pub fn merge(
    graph: &mut Graph,
    keep: &str,
    absorb: &str,
    note: Option<&str>,
    ctx: &Ctx,
) -> Result<MergeOutcome> {
    if keep == absorb {
        return Err(KgError::new(
            "MERGE_SAME_NODE",
            format!("cannot merge {keep:?} into itself"),
        )
        .at("absorb")
        .hint("give two different nodes"));
    }
    for (role, id) in [("keep", keep), ("absorb", absorb)] {
        let Some(node) = graph.node(id) else {
            return Err(KgError::not_found(format!(
                "node to {role} not found: {id:?}; nothing changed"
            ))
            .at(role)
            .hint("check the id with kg_search"));
        };
        if node.cycle.status == Status::Obsolete {
            let target = merge_target(graph, id);
            let mut e = KgError::new(
                "MERGE_OBSOLETE_NODE",
                format!(
                    "the node to {role} ({id}) is already obsolete{}; nothing changed",
                    target
                        .as_ref()
                        .map(|t| format!(" (merged into {t})"))
                        .unwrap_or_default()
                ),
            )
            .at(role);
            e = match target {
                Some(t) => e.hint(format!("use the active node {t}")),
                None => e.hint("merge only active nodes; reactivate it first with kg_revalidate"),
            };
            return Err(e);
        }
    }
    if graph
        .node(absorb)
        .is_some_and(|n| n.tags.iter().any(|t| t == EXTRACTED_TAG))
    {
        return Err(KgError::new("MERGE_EXTRACTED_NODE", format!("{absorb} is maintained by structural extraction, which would recreate it; nothing changed"))
            .at("absorb")
            .hint(format!("keep the extracted node and absorb the other into it: merge keep={absorb} absorb={keep}")));
    }
    if !ctx
        .schema
        .relation_types
        .iter()
        .any(|t| t == MERGE_RELATION)
    {
        return Err(KgError::invalid(format!(
            "the schema lacks the relation type '{MERGE_RELATION}', required by merge"
        )));
    }

    let note = note.map(str::trim).filter(|n| !n.is_empty());
    let text = format!("merge of {absorb} into {keep}");
    let kept_before = graph.node(keep).expect("checked").clone();
    let absorbed_before = graph.node(absorb).expect("checked").clone();
    let mut warnings = Vec::new();

    // 2 (validated first). classification content of the kept node
    let mut kept = kept_before.clone();
    kept.sources = sources::merge(&kept_before.sources, &absorbed_before.sources);
    kept.tags = text::tags(kept_before.tags.iter().chain(absorbed_before.tags.iter()));
    let mut aliases = kept_before.aliases.clone();
    for a in std::iter::once(&absorbed_before.title).chain(absorbed_before.aliases.iter()) {
        let len = text::squash(a).chars().count();
        if !(2..=80).contains(&len) {
            warnings.push(format!("alias not kept (use 2 to 80 characters): {a:?}"));
        } else {
            aliases.push(a.clone());
        }
    }
    let mut cleaned = clean_aliases(&aliases, &kept.title);
    if cleaned.len() > MAX_ALIASES {
        warnings.push(format!("only the first {MAX_ALIASES} aliases were kept"));
        cleaned.truncate(MAX_ALIASES);
    }
    kept.aliases = cleaned;
    kept.distinct_from.retain(|d| d != absorb);
    validate_node_fields(&kept, ctx.schema)?;

    // 1. edges of the absorbed node move to the kept one
    let merge_edge_id = edge_id(keep, MERGE_RELATION, absorb);
    let mut moved = Vec::new();
    let mut merged = Vec::new();
    let mut obsoleted = Vec::new();
    let touching: Vec<Edge> = graph
        .edges
        .iter()
        .filter(|e| e.from == absorb || e.to == absorb)
        .cloned()
        .collect();
    for a in touching {
        let from = if a.from == absorb {
            keep.to_string()
        } else {
            a.from.clone()
        };
        let to = if a.to == absorb {
            keep.to_string()
        } else {
            a.to.clone()
        };
        if from == to {
            // an edge between the two loses its meaning after the merge
            if a.id != merge_edge_id && a.cycle.status != Status::Obsolete {
                let e = graph.edge_mut(&a.id).expect("exists");
                lifecycle::revalidate(
                    &mut e.cycle,
                    ReviewResult::Invalid,
                    ctx.schema,
                    ctx.now,
                    &ctx.actor,
                    Some(&text),
                );
                touch(&mut e.provenance, ctx);
                obsoleted.push(a.id.clone());
            }
            continue;
        }
        let new_id = edge_id(&from, &a.kind, &to);
        let existing = graph.edge(&new_id).cloned();
        match existing {
            None => {
                let e = graph.edge_mut(&a.id).expect("exists");
                e.id = new_id.clone();
                e.from = from;
                e.to = to;
                lifecycle::record_history(
                    &mut e.cycle,
                    ctx.schema,
                    ctx.now,
                    HistoryKind::Changed,
                    &ctx.actor,
                    Some(&format!("{text}: redirected from {}", a.id)),
                );
                touch(&mut e.provenance, ctx);
                moved.push(Moved {
                    from: a.id.clone(),
                    to: new_id,
                });
            }
            Some(existing) => {
                // equivalent edge already exists: keep one (the extracted, else the active one) with both sources
                let existing_obsolete = existing.cycle.status == Status::Obsolete;
                let (stays, goes) = if existing.extracted
                    || !existing_obsolete
                    || a.cycle.status == Status::Obsolete
                {
                    (existing.clone(), a.clone())
                } else {
                    (a.clone(), existing.clone())
                };
                let mut fused = stays.clone();
                fused.id = new_id.clone();
                fused.from = from;
                fused.to = to;
                fused.sources = sources::merge(&stays.sources, &goes.sources);
                fused.proximity = stays.proximity.max(goes.proximity);
                lifecycle::record_history(
                    &mut fused.cycle,
                    ctx.schema,
                    ctx.now,
                    HistoryKind::Changed,
                    &ctx.actor,
                    Some(&format!("{text}: {} merged into {new_id}", a.id)),
                );
                touch(&mut fused.provenance, ctx);
                let pos = graph
                    .edges
                    .iter()
                    .position(|e| e.id == existing.id)
                    .expect("exists");
                graph.edges[pos] = fused;
                graph
                    .edges
                    .retain(|e| !(e.id == a.id && e.from == a.from && e.to == a.to));
                merged.push(Moved {
                    from: a.id.clone(),
                    to: new_id,
                });
            }
        }
    }

    // 3. history: the kept node counts as changed; the absorbed one becomes obsolete pointing at the target
    let summary = moved
        .iter()
        .chain(merged.iter())
        .map(|m| format!("{} → {}", m.from, m.to))
        .collect::<Vec<_>>()
        .join(", ");
    let summary = if summary.is_empty() {
        "none".to_string()
    } else {
        summary
    };
    let extra = note.map(|n| format!("; {n}")).unwrap_or_default();
    lifecycle::revalidate(
        &mut kept.cycle,
        ReviewResult::Changed,
        ctx.schema,
        ctx.now,
        &ctx.actor,
        Some(&format!("{text}; edges moved: {summary}{extra}")),
    );
    touch(&mut kept.provenance, ctx);
    *graph.node_mut(keep).expect("exists") = kept;

    let absorbed = graph.node_mut(absorb).expect("exists");
    absorbed.distinct_from.retain(|d| d != keep);
    absorbed
        .extra
        .insert(MERGED_INTO.into(), Value::String(keep.to_string()));
    lifecycle::revalidate(
        &mut absorbed.cycle,
        ReviewResult::Invalid,
        ctx.schema,
        ctx.now,
        &ctx.actor,
        Some(&format!("merged into {keep}{extra}")),
    );
    touch(&mut absorbed.provenance, ctx);

    // 4. replaces edge (kept → absorbed)
    let description = format!(
        "{} ({absorb}) recorded the same fact and was merged into {keep}.",
        absorbed_before.title
    );
    if let Some(e) = graph.edge_mut(&merge_edge_id) {
        e.description = description;
        e.proximity = 0.9;
        lifecycle::revalidate(
            &mut e.cycle,
            ReviewResult::Changed,
            ctx.schema,
            ctx.now,
            &ctx.actor,
            Some(&text),
        );
        touch(&mut e.provenance, ctx);
    } else {
        graph.edges.push(Edge {
            id: merge_edge_id.clone(),
            from: keep.to_string(),
            kind: MERGE_RELATION.into(),
            to: absorb.to_string(),
            description,
            proximity: 0.9,
            sources: Vec::new(),
            extracted: false,
            cycle: lifecycle::new_cycle(ctx.schema, ctx.now),
            provenance: new_provenance(ctx),
            extra: Default::default(),
        });
    }
    Ok(MergeOutcome {
        kept: graph.node(keep).expect("exists").clone(),
        absorbed: graph.node(absorb).expect("exists").clone(),
        moved_edges: moved,
        merged_edges: merged,
        obsoleted_edges: obsoleted,
        replaces: merge_edge_id,
        warnings,
    })
}

/// Changes the type of an edge, keeping description, sources, proximity and lifecycle (the id
/// changes: it contains the type). Does not revalidate: only appends a `changed` history entry.
pub fn retype(
    graph: &mut Graph,
    id: &str,
    new_type: &str,
    note: Option<&str>,
    ctx: &Ctx,
) -> Result<Edge> {
    let old = graph
        .edge(id)
        .ok_or_else(|| KgError::not_found(format!("edge not found: {id:?}")).at("id"))?
        .clone();
    if !ctx.schema.relation_types.iter().any(|t| t == new_type) {
        return Err(
            KgError::invalid(format!("unknown relation type: {new_type:?}"))
                .at("type")
                .hint(format!("valid: {}", ctx.schema.relation_types.join(", "))),
        );
    }
    if old.cycle.status == Status::Obsolete {
        return Err(KgError::invalid(format!(
            "the edge {id:?} is obsolete; recreate it with kg_link instead of retyping it"
        ))
        .at("id"));
    }
    if old.kind == new_type {
        return Err(
            KgError::invalid(format!("the edge {id:?} already has type {new_type:?}")).at("type"),
        );
    }
    let new_id = edge_id(&old.from, new_type, &old.to);
    if graph.edge(&new_id).is_some() {
        return Err(KgError::conflict(format!(
            "the edge {new_id:?} already exists; nothing changed"
        ))
        .at("type")
        .hint("remove the duplicate or keep the existing edge"));
    }
    let text = format!("type: {} → {new_type}", old.kind);
    let full = match note.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => format!("{text}; {n}"),
        None => text,
    };
    let e = graph.edge_mut(id).expect("exists");
    e.id = new_id;
    e.kind = new_type.to_string();
    lifecycle::record_history(
        &mut e.cycle,
        ctx.schema,
        ctx.now,
        HistoryKind::Changed,
        &ctx.actor,
        Some(&full),
    );
    touch(&mut e.provenance, ctx);
    Ok(e.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{self, NewEdge, NewNode};
    use crate::schema::Schema;
    use std::path::Path;

    fn ctx<'a>(schema: &'a Schema, root: &'a Path) -> Ctx<'a> {
        Ctx {
            schema,
            root,
            now: crate::time::now(),
            actor: Actor::new("claude", Some("s1".into())),
            secret_confirmed: false,
        }
    }

    fn node(kind: &str, title: &str, reference: &str) -> NewNode {
        NewNode {
            kind: kind.into(),
            title: title.into(),
            summary: format!("{title} summary"),
            sources: vec![Source {
                kind: SourceKind::Conversation,
                repo: None,
                path: None,
                lines: None,
                url: None,
                reference: Some(reference.into()),
                hash: None,
                commit: None,
                uncommitted: false,
                at: None,
            }],
            ..Default::default()
        }
    }

    fn edge(from: &str, kind: &str, to: &str) -> NewEdge {
        NewEdge {
            from: from.into(),
            kind: kind.into(),
            to: to.into(),
            description: "why".into(),
            ..Default::default()
        }
    }

    #[test]
    fn merges_and_redirects() {
        let schema = Schema::default();
        let root = Path::new("/");
        let c = ctx(&schema, root);
        let mut g = Graph::default();
        let a = ops::add_node(&mut g, node("concept", "Ledger", "a"), &c)
            .unwrap()
            .id;
        let b = ops::add_node(&mut g, node("concept", "Livro razão", "b"), &c)
            .unwrap()
            .id;
        let s = ops::add_node(&mut g, node("service", "Wallet", "c"), &c)
            .unwrap()
            .id;
        let t = ops::add_node(&mut g, node("service", "Payments", "d"), &c)
            .unwrap()
            .id;
        ops::link(&mut g, edge(&s, "depends-on", &b), &c).unwrap();
        ops::link(&mut g, edge(&s, "depends-on", &a), &c).unwrap();
        ops::link(&mut g, edge(&t, "depends-on", &b), &c).unwrap();
        ops::link(&mut g, edge(&a, "related-to", &b), &c).unwrap();

        let out = merge(&mut g, &a, &b, Some("same thing"), &c).unwrap();
        assert_eq!(out.moved_edges.len(), 1);
        assert_eq!(out.merged_edges.len(), 1);
        assert_eq!(out.obsoleted_edges.len(), 1);
        let kept = g.node(&a).unwrap();
        assert!(kept.aliases.iter().any(|x| x == "Livro razão"));
        assert_eq!(kept.sources.len(), 2);
        let absorbed = g.node(&b).unwrap();
        assert_eq!(absorbed.cycle.status, Status::Obsolete);
        assert_eq!(absorbed.extra[MERGED_INTO], a);
        assert!(g.edge(&edge_id(&t, "depends-on", &a)).is_some());
        assert!(g.edge(&edge_id(&a, MERGE_RELATION, &b)).is_some());
        assert!(
            ops::validate_graph(&g, &schema).is_empty(),
            "{:?}",
            ops::validate_graph(&g, &schema)
        );
        assert_eq!(merge_target(&g, &b), Some(a.clone()));

        let err = merge(&mut g, &a, &b, None, &c).unwrap_err();
        assert_eq!(err.code, "MERGE_OBSOLETE_NODE");
        assert!(err.hint.unwrap().contains(&a));
    }

    #[test]
    fn merge_matches_python_on_final_graph_edges_lifecycle_provenance_and_warnings() {
        use std::process::Command;

        let fixture = serde_json::json!({
            "now": "2026-02-03T00:00:00Z",
            "keep": "concept:kept",
            "absorb": "concept:absorbed",
            "nodes": [
                {
                    "id": "concept:kept", "type": "concept", "title": "Kept Fact",
                    "summary": "The retained fact", "tags": ["keep-tag", "shared"],
                    "sources": ["keep-source"], "aliases": ["Kept Alias"],
                    "distinctFrom": ["concept:absorbed", "service:caller"],
                    "createdBy": "alice", "session": "s-keep"
                },
                {
                    "id": "concept:absorbed", "type": "concept", "title": "Absorbed Fact",
                    "summary": "The duplicate fact", "tags": ["absorb-tag", "shared"],
                    "sources": ["absorb-source"], "aliases": ["Absorbed Alias", "x"],
                    "distinctFrom": ["concept:kept", "service:target"],
                    "createdBy": "bob", "session": "s-absorb"
                },
                {
                    "id": "service:caller", "type": "service", "title": "Caller",
                    "summary": "Calls the fact", "tags": ["caller"],
                    "sources": ["caller-source"], "aliases": [],
                    "distinctFrom": [], "createdBy": "carol", "session": "s-caller"
                },
                {
                    "id": "service:target", "type": "service", "title": "Target",
                    "summary": "Receives the relation", "tags": ["target"],
                    "sources": ["target-source"], "aliases": [],
                    "distinctFrom": [], "createdBy": "dave", "session": "s-target"
                }
            ],
            "edges": [
                {
                    "from": "service:caller", "type": "depends-on", "to": "concept:kept",
                    "description": "existing edge", "proximity": 0.4,
                    "sources": ["existing-edge"], "createdBy": "edge-keep", "session": "s-edge-keep"
                },
                {
                    "from": "service:caller", "type": "depends-on", "to": "concept:absorbed",
                    "description": "redirected duplicate", "proximity": 0.7,
                    "sources": ["absorbed-edge"], "createdBy": "edge-absorb", "session": "s-edge-absorb"
                },
                {
                    "from": "concept:absorbed", "type": "related-to", "to": "service:target",
                    "description": "unique outgoing edge", "proximity": 0.6,
                    "sources": ["move-edge"], "createdBy": "edge-move", "session": "s-edge-move"
                },
                {
                    "from": "concept:kept", "type": "related-to", "to": "concept:absorbed",
                    "description": "self-loop after merge", "proximity": 0.5,
                    "sources": ["obsolete-edge"], "createdBy": "edge-obsolete", "session": "s-edge-obsolete"
                }
            ],
            "schema": {
                "versaoEsquema": 1,
                "tiposNo": ["concept", "service"],
                "tiposRelacao": ["depends-on", "related-to", "substitui"],
                "ciclo": {
                    "intervalosDias": [7, 14, 30, 60, 120, 240],
                    "revisoesParaPromover": 2,
                    "rebaixamentoPorAlteracao": 2,
                    "historicoMaximo": 10,
                    "propagacao": {},
                    "profundidadePropagacao": 1
                },
                "proximidadePadrao": 0.65,
                "resumoMaximo": 280,
                "dominios": []
            }
        });
        let script = r#"
import json, sys
from kglib import ciclo, modelo
f = json.loads(sys.argv[1])
schema = f["schema"]
now = ciclo.parse_data(f["now"])
def source(ref):
    return {"tipo": "conversa", "referencia": ref}
def node(item):
    return {
        "id": item["id"], "tipo": item["type"], "titulo": item["title"],
        "resumo": item["summary"], "tags": item["tags"],
        "fontes": [source(ref) for ref in item["sources"]],
        "apelidos": item["aliases"], "distintoDe": item["distinctFrom"],
        "ciclo": ciclo.novo_ciclo(schema, now),
        "origem": {"criadoPor": item["createdBy"], "sessao": item["session"]}
    }
def edge(item):
    return {
        "id": modelo.id_aresta(item["from"], item["type"], item["to"]),
        "origem": item["from"], "tipo": item["type"], "destino": item["to"],
        "descricao": item["description"], "proximidade": item["proximity"],
        "fontes": [source(ref) for ref in item["sources"]],
        "ciclo": ciclo.novo_ciclo(schema, now),
        "procedencia": {"criadoPor": item["createdBy"], "sessao": item["session"]}
    }
graph = {
    "versaoEsquema": 1,
    "nos": [node(item) for item in f["nodes"]],
    "arestas": [edge(item) for item in f["edges"]]
}
report = modelo.fundir(
    graph, f["keep"], f["absorb"], schema, now, "tester", "merge fixture", "s-merge"
)
def note_en(value):
    if value is None:
        return None
    return (value
        .replace(f"fusão de {f['absorb']} em {f['keep']}",
                 f"merge of {f['absorb']} into {f['keep']}")
        .replace("redirecionada de ", "redirected from ")
        .replace(" mesclada em ", " merged into ")
        .replace(" registrava o mesmo fato e foi fundido em ",
                 " recorded the same fact and was merged into ")
        .replace("fundido em ", "merged into ")
        .replace("; arestas movidas: ", "; edges moved: "))
def cycle_en(item):
    c = item["ciclo"]
    statuses = {"ativo": "active", "vencido": "expired", "suspeito": "suspect", "obsoleto": "obsolete"}
    results = {"inalterado": "unchanged", "alterado": "changed", "invalido": "invalid",
               "criado": "created", "distinto": "distinct"}
    history = [{
        "at": h["em"], "result": results.get(h["resultado"], h["resultado"]),
        **({"by": h["por"]} if "por" in h else {}),
        **({"session": h["sessao"]} if "sessao" in h else {}),
        **({"note": note_en(h["nota"])} if "nota" in h else {})
    } for h in c.get("historico", [])]
    return {
        "createdAt": c["criadoEm"], "validatedAt": c["validadoEm"],
        "nextReviewAt": c["proximaRevisao"], "level": c["nivel"],
        "stableStreak": c["sequenciaEstavel"], "reviews": c["revisoes"],
        "status": statuses.get(c["status"], c["status"]), "history": history,
        **({"divergences": c["divergencias"]} if c.get("divergencias") else {}),
        **({"suspectBy": c["suspeitoPor"]} if c.get("suspeitoPor") else {}),
        **({"statusBeforeSuspect": statuses.get(c["statusAntesSuspeita"], c["statusAntesSuspeita"])}
           if c.get("statusAntesSuspeita") else {})
    }
def provenance_en(item, edge=False):
    p = item.get("procedencia" if edge else "origem", {})
    return {
        "createdBy": p["criadoPor"],
        **({"session": p["sessao"]} if "sessao" in p else {}),
        **({"updatedBy": p["atualizadoPor"]} if "atualizadoPor" in p else {}),
        **({"updatedAt": p["atualizadoEm"]} if "atualizadoEm" in p else {}),
        **({"updateSession": p["sessaoAtualizacao"]} if "sessaoAtualizacao" in p else {})
    }
def source_en(item):
    return [{"kind": "conversation", "reference": s["referencia"]} for s in item.get("fontes", [])]
def node_en(item):
    return {
        "id": item["id"], "type": item["tipo"], "title": item["titulo"],
        "summary": item["resumo"], "tags": item.get("tags", []),
        "sources": source_en(item), "cycle": cycle_en(item),
        "provenance": provenance_en(item),
        **({"aliases": item["apelidos"]} if item.get("apelidos") else {}),
        **({"distinctFrom": item["distintoDe"]} if item.get("distintoDe") else {}),
        **({"mergedInto": item["fundidoEm"]} if item.get("fundidoEm") else {})
    }
def edge_en(item):
    identifier = item["id"].replace("|substitui|", "|replaces|")
    kind = "replaces" if item["tipo"] == "substitui" else item["tipo"]
    return {
        "id": identifier, "from": item["origem"], "type": kind, "to": item["destino"],
        "description": item["descricao"].replace(
            " registrava o mesmo fato e foi fundido em ",
            " recorded the same fact and was merged into "
        ), "proximity": item["proximidade"],
        "sources": source_en(item), "cycle": cycle_en(item),
        "provenance": provenance_en(item, True),
        **({"extracted": True} if item.get("extraido") else {})
    }
warnings = [
    w.replace("apelido não aproveitado (use de 2 a 80 caracteres)",
              "alias not kept (use 2 to 80 characters)").replace("'x'", '"x"')
    for w in report["avisos"]
]
print(json.dumps({
    "graph": {
        "nodes": [node_en(n) for n in graph["nos"]],
        "edges": [edge_en(e) for e in graph["arestas"]],
        "tasks": {}
    },
    "outcome": {
        "movedEdges": [{"from": e["de"], "to": e["para"]} for e in report["arestasMovidas"]],
        "mergedEdges": [{"from": e["de"], "to": e["para"]} for e in report["arestasMescladas"]],
        "obsoletedEdges": report["arestasObsoletas"],
        "replaces": report["substitui"].replace("|substitui|", "|replaces|"),
        "warnings": warnings
    }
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

        let now = crate::time::parse(fixture["now"].as_str().unwrap()).unwrap();
        let schema = Schema {
            node_types: fixture["schema"]["tiposNo"]
                .as_array()
                .unwrap()
                .iter()
                .map(|kind| kind.as_str().unwrap().into())
                .collect(),
            relation_types: vec![
                "depends-on".into(),
                "related-to".into(),
                MERGE_RELATION.into(),
            ],
            default_proximity: fixture["schema"]["proximidadePadrao"].as_f64().unwrap(),
            ..Default::default()
        };

        let sources = |refs: &serde_json::Value| {
            refs.as_array()
                .unwrap()
                .iter()
                .map(|reference| Source {
                    kind: SourceKind::Conversation,
                    repo: None,
                    path: None,
                    lines: None,
                    url: None,
                    reference: Some(reference.as_str().unwrap().into()),
                    hash: None,
                    commit: None,
                    uncommitted: false,
                    at: None,
                })
                .collect()
        };
        let graph = Graph {
            nodes: fixture["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| Node {
                    id: item["id"].as_str().unwrap().into(),
                    kind: item["type"].as_str().unwrap().into(),
                    title: item["title"].as_str().unwrap().into(),
                    summary: item["summary"].as_str().unwrap().into(),
                    details: None,
                    tags: item["tags"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|tag| tag.as_str().unwrap().into())
                        .collect(),
                    sources: sources(&item["sources"]),
                    domain: None,
                    domain_origin: None,
                    aliases: item["aliases"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|alias| alias.as_str().unwrap().into())
                        .collect(),
                    alias_origin: Default::default(),
                    rejected_aliases: Vec::new(),
                    distinct_from: item["distinctFrom"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|id| id.as_str().unwrap().into())
                        .collect(),
                    cycle: lifecycle::new_cycle(&schema, now),
                    provenance: Provenance {
                        created_by: item["createdBy"].as_str().unwrap().into(),
                        session: Some(item["session"].as_str().unwrap().into()),
                        ..Default::default()
                    },
                    extra: Default::default(),
                })
                .collect(),
            edges: fixture["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    let from = item["from"].as_str().unwrap();
                    let kind = item["type"].as_str().unwrap();
                    let to = item["to"].as_str().unwrap();
                    Edge {
                        id: edge_id(from, kind, to),
                        from: from.into(),
                        kind: kind.into(),
                        to: to.into(),
                        description: item["description"].as_str().unwrap().into(),
                        proximity: item["proximity"].as_f64().unwrap(),
                        sources: sources(&item["sources"]),
                        extracted: false,
                        cycle: lifecycle::new_cycle(&schema, now),
                        provenance: Provenance {
                            created_by: item["createdBy"].as_str().unwrap().into(),
                            session: Some(item["session"].as_str().unwrap().into()),
                            ..Default::default()
                        },
                        extra: Default::default(),
                    }
                })
                .collect(),
            ..Default::default()
        };
        let root = tempfile::tempdir().unwrap();
        let ctx = Ctx {
            schema: &schema,
            root: root.path(),
            now,
            actor: Actor::new("tester", Some("s-merge".into())),
            secret_confirmed: false,
        };
        let mut graph = graph;
        let outcome = merge(
            &mut graph,
            fixture["keep"].as_str().unwrap(),
            fixture["absorb"].as_str().unwrap(),
            Some("merge fixture"),
            &ctx,
        )
        .unwrap();
        let actual = serde_json::json!({
            "graph": serde_json::to_value(&graph).unwrap(),
            "outcome": {
                "movedEdges": outcome.moved_edges,
                "mergedEdges": outcome.merged_edges,
                "obsoletedEdges": outcome.obsoleted_edges,
                "replaces": outcome.replaces,
                "warnings": outcome.warnings
            }
        });
        assert_eq!(actual, expected);
    }

    #[test]
    fn retypes_edge() {
        let schema = Schema::default();
        let root = Path::new("/");
        let c = ctx(&schema, root);
        let mut g = Graph::default();
        let a = ops::add_node(&mut g, node("service", "A", "a"), &c)
            .unwrap()
            .id;
        let mut other = node("service", "B", "b");
        other.distinct_from.push("service:a".into());
        other.note = Some("independent test fixture".into());
        let b = ops::add_node(&mut g, other, &c).unwrap().id;
        let e = ops::link(&mut g, edge(&a, "related-to", &b), &c)
            .unwrap()
            .edge;
        let r = retype(&mut g, &e.id, "calls", Some("description says so"), &c).unwrap();
        assert_eq!(r.id, edge_id(&a, "calls", &b));
        assert!(g.edge(&e.id).is_none());
        assert_eq!(
            r.cycle.history.last().unwrap().note.as_deref(),
            Some("type: related-to → calls; description says so")
        );
        assert_eq!(
            retype(&mut g, &r.id, "calls", None, &c).unwrap_err().code,
            "INVALID"
        );
        assert_eq!(
            retype(&mut g, &r.id, "nope", None, &c)
                .unwrap_err()
                .path
                .as_deref(),
            Some("type")
        );
    }
}
