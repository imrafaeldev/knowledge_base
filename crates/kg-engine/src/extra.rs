//! Use cases beyond the basic graph writes: documents (canvases, specs, Changes), merge and
//! retype, synonyms, journal summaries, session audit, health, maintenance and tasks.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kg_core::lifecycle::{self, effective_status};
use kg_core::merge::{self, MergeOutcome};
use kg_core::ops::Ctx;
use kg_core::sources::{self, SourceState};
use kg_core::tasks::{self, Absorb, CanvasRef, CloseOutcome, LinkPlan, LinkRequest, Synthesis};
use kg_core::time::{self, Timestamp};
use kg_core::{
    Actor, ChangeSet, Cycle, Edge, Graph, JournalEntry, KgError, Nature, Status, SuspicionCause,
    text, toon,
};
use kg_store::StoreError;
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Kg, MAX_ATTEMPTS, Result, WriteMeta, journal_for, store_error};

pub const CANVAS_KIND: &str = "legacy/canvas";
pub const SPEC_KIND: &str = "legacy/specs";
pub const CHANGE_KIND: &str = "legacy/changes";
const ID_MAP: (&str, &str) = ("legacy", "id-map");

pub fn canvas_path(id: &str) -> String {
    format!("canvas/{id}.json")
}

/// Node ids a canvas cites: `nos` plus `no` fields and `grafo.nos` inside blocks.
pub fn cited_nodes(canvas: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(o) => {
                if o.get("tipo").and_then(Value::as_str) == Some("grafo")
                    && let Some(list) = o.get("nos").and_then(Value::as_array)
                {
                    out.extend(list.iter().filter_map(Value::as_str).map(str::to_string));
                }
                if let Some(n) = o.get("no").and_then(Value::as_str) {
                    out.push(n.to_string());
                }
                for (k, x) in o {
                    if k != "nos" || o.get("tipo").is_none() {
                        walk(x, out);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out: Vec<String> = canvas
        .get("nos")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for key in ["secoes", "blocos"] {
        if let Some(v) = canvas.get(key) {
            walk(v, &mut out);
        }
    }
    let mut seen = BTreeSet::new();
    out.retain(|x| seen.insert(x.clone()));
    out
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn journal_kind(id: &str, nature: &str) -> String {
    if nature != "node" {
        return nature.into();
    }
    id.split(':').next().unwrap_or_default().to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasHit {
    pub id: String,
    pub title: String,
    pub description: String,
    pub score: f64,
    pub snippet: String,
    /// Sections that matched, best first.
    pub sections: Vec<crate::SectionHit>,
}

impl Kg {
    // ------------------------------------------------------------------ documents

    /// legacy id → current id (from the import); empty when the project was not imported.
    pub async fn id_map(&self, project: &str) -> Result<HashMap<String, String>> {
        let doc = self
            .store
            .get_document(project, ID_MAP.0, ID_MAP.1)
            .await
            .map_err(store_error)?;
        Ok(doc
            .and_then(|d| serde_json::from_str(&d.body).ok())
            .unwrap_or_default())
    }

    /// Current canvases (revision snapshots excluded) with their task view.
    pub async fn canvases(&self, project: &str) -> Result<Vec<(CanvasRef, Value)>> {
        self.project(project).await?;
        let ids = self.id_map(project).await?;
        let mut out = Vec::new();
        for doc in self
            .store
            .current_documents(project, CANVAS_KIND)
            .await
            .map_err(store_error)?
        {
            let Some(name) = doc.meta
                .id
                .strip_prefix("canvas/")
                .and_then(|r| r.strip_suffix(".json"))
            else {
                continue;
            };
            if name.contains('/') || name.starts_with('.') {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&doc.body) else {
                continue;
            };
            let r = CanvasRef {
                id: v
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or(name)
                    .to_string(),
                title: v
                    .get("titulo")
                    .and_then(Value::as_str)
                    .unwrap_or(name)
                    .to_string(),
                revision: v.get("revisao").and_then(Value::as_u64),
                state: v.get("estado").and_then(Value::as_str).map(str::to_string),
                tags: str_list(v.get("tags")),
                cites: cited_nodes(&v)
                    .into_iter()
                    .map(|c| ids.get(&c).cloned().unwrap_or(c))
                    .collect(),
            };
            out.push((r, v));
        }
        out.sort_by(|a, b| a.0.id.cmp(&b.0.id));
        Ok(out)
    }

    pub async fn canvas(&self, project: &str, id: &str) -> Result<Value> {
        self.project(project).await?;
        let doc = self
            .store
            .get_document(project, CANVAS_KIND, &canvas_path(id))
            .await
            .map_err(store_error)?
            .ok_or_else(|| {
                KgError::not_found(format!("canvas not found: {id}"))
                    .at("id")
                    .hint("list them with canvas_list")
            })?;
        serde_json::from_str(&doc.body)
            .map_err(|e| KgError::invalid(format!("stored canvas is not JSON: {e}")))
    }

    /// Filter canvases by a cited node and/or any of the requested tags.
    pub async fn canvas_list(
        &self,
        project: &str,
        node: Option<&str>,
        tags: &[String],
    ) -> Result<Vec<CanvasRef>> {
        let ids = self.id_map(project).await?;
        let wanted = node.map(|n| ids.get(n).map_or(n, String::as_str));
        let mut docs = self.canvases(project).await?;
        docs.retain(|(canvas, doc)| {
            let node_matches = wanted.is_none_or(|n| {
                canvas.cites.iter().any(|id| id == n)
                    || doc["trilha"]["passos"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|step| {
                            step["no"]
                                .as_str()
                                .is_some_and(|id| ids.get(id).map_or(id, String::as_str) == n)
                        })
            });
            node_matches && (tags.is_empty() || tags.iter().any(|tag| canvas.tags.contains(tag)))
        });
        docs.sort_by(|a, b| {
            b.1["atualizadoEm"]
                .as_str()
                .unwrap_or("")
                .cmp(a.1["atualizadoEm"].as_str().unwrap_or(""))
                .then_with(|| b.0.id.cmp(&a.0.id))
        });
        Ok(docs.into_iter().map(|(reference, _)| reference).collect())
    }

    /// Read a canvas or a projection containing the requested sections.
    pub async fn canvas_get(&self, project: &str, id: &str, sections: &[String]) -> Result<Value> {
        self.canvas_get_revision(project, id, None, sections).await
    }

    /// Read a current or historical canvas, optionally projecting its sections.
    pub async fn canvas_get_revision(
        &self,
        project: &str,
        id: &str,
        revision: Option<u64>,
        sections: &[String],
    ) -> Result<Value> {
        let mut doc = match revision {
            Some(revision) => self.canvas_revision(project, id, revision).await?,
            None => self.canvas(project, id).await?,
        };
        let (graph, _) = self.graph(project).await?;
        let ids = self.id_map(project).await?;
        let suspicious: Vec<Value> = doc["nos"].as_array().into_iter().flatten()
            .filter_map(Value::as_str)
            .filter_map(|id| graph.node(ids.get(id).map_or(id, String::as_str)).map(|node| (id, node)))
            .filter(|(_, node)| lifecycle::effective_status(&node.cycle, time::now()) == Status::Suspect)
            .map(|(id, node)| json!({"id": id, "titulo": node.title, "divergencias": node.cycle.divergences}))
            .collect();
        if sections.is_empty() {
            doc["apoioSuspeito"] = json!(suspicious);
            return Ok(doc);
        }
        let available: Vec<Value> = doc["secoes"].as_array().cloned().unwrap_or_default();
        let missing: Vec<&str> = sections
            .iter()
            .map(String::as_str)
            .filter(|id| !available.iter().any(|section| section["id"] == *id))
            .collect();
        if !missing.is_empty() {
            let existing: Vec<&str> = available
                .iter()
                .filter_map(|section| section["id"].as_str())
                .collect();
            return Err(KgError::not_found(format!(
                "seção inexistente: {} (seções do canvas: {})",
                missing.join(", "),
                if existing.is_empty() {
                    "nenhuma".into()
                } else {
                    existing.join(", ")
                }
            ))
            .at("section"));
        }
        let mut result = serde_json::Map::new();
        for key in ["id", "titulo", "revisao", "estado", "fontes", "nos"] {
            if let Some(value) = doc.get(key) {
                result.insert(key.into(), value.clone());
            }
        }
        if !suspicious.is_empty() {
            result.insert("apoioSuspeito".into(), json!(suspicious));
        }
        result.insert(
            "secoes".into(),
            json!(
                available
                    .into_iter()
                    .filter(|section| section["id"]
                        .as_str()
                        .is_some_and(|id| sections.iter().any(|requested| requested == id)))
                    .collect::<Vec<_>>()
            ),
        );
        Ok(Value::Object(result))
    }

    /// Export a canvas or one of its sections without changing the stored document.
    pub async fn canvas_export(
        &self,
        project: &str,
        id: &str,
        format: &str,
        section: Option<&str>,
        base_url: Option<&str>,
    ) -> Result<Value> {
        use kg_core::canvas_markdown::{self, GraphEdge, GraphNode, GraphView};
        if format != "md" {
            return Err(KgError::invalid(format!(
                "formato de exportação desconhecido: {format:?}; use: md"
            ))
            .at("format"));
        }
        let doc = self.canvas(project, id).await?;
        let (graph, _) = self.graph(project).await?;
        let aliases = self.id_map(project).await?;
        let reverse: HashMap<&str, &str> = aliases
            .iter()
            .map(|(old, current)| (current.as_str(), old.as_str()))
            .collect();
        let nodes = graph
            .nodes
            .iter()
            .map(|node| {
                (
                    node.id.clone(),
                    GraphNode {
                        id: reverse
                            .get(node.id.as_str())
                            .copied()
                            .unwrap_or(&node.id)
                            .to_string(),
                        title: node.title.clone(),
                        active: lifecycle::effective_status(&node.cycle, time::now())
                            != Status::Obsolete,
                    },
                )
            })
            .collect();
        let edges = graph
            .edges
            .iter()
            .map(|edge| {
                let legacy = reverse
                    .get(edge.id.as_str())
                    .and_then(|id| id.split('|').nth(1))
                    .unwrap_or(&edge.kind);
                GraphEdge {
                    from: edge.from.clone(),
                    to: edge.to.clone(),
                    kind: legacy.to_string(),
                    alt_kind: (legacy != edge.kind).then(|| edge.kind.clone()),
                    description: edge.description.clone(),
                    active: lifecycle::effective_status(&edge.cycle, time::now())
                        != Status::Obsolete,
                }
            })
            .collect();
        let view = GraphView {
            nodes,
            aliases,
            edges,
        };
        let markdown = canvas_markdown::export(&doc, section, base_url, Some(&view))?;
        Ok(
            json!({"id": id, "revision": doc["revisao"], "format": format, "section": section, "markdown": markdown}),
        )
    }

    /// Search over canvases with the same engine as `search` (nature `canvas`): score, snippet and
    /// the sections that matched.
    pub async fn canvas_search(
        &self,
        project: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<CanvasHit>> {
        if crate::search::terms(query).is_empty() {
            return Err(KgError::invalid("give at least one term of 2+ characters").at("query"));
        }
        let options = crate::SearchOptions {
            limit,
            natures: vec![crate::SearchNature::Canvas],
            ..Default::default()
        };
        let report = self.search_report(project, query, &options).await?;
        Ok(report
            .results
            .into_iter()
            .map(|h| CanvasHit {
                id: h.id,
                title: h.title,
                description: h.summary,
                score: h.score,
                snippet: h.snippet,
                sections: h.sections,
            })
            .collect())
    }

    async fn toon_document(&self, project: &str, kind: &str, id: &str) -> Result<Option<Value>> {
        match self
            .store
            .get_document(project, kind, id)
            .await
            .map_err(store_error)?
        {
            None => Ok(None),
            Some(d) => toon::decode(&d.body).map(Some).map_err(|e| e.within(id)),
        }
    }

    async fn json_document(&self, project: &str, kind: &str, id: &str) -> Result<Option<Value>> {
        match self
            .store
            .get_document(project, kind, id)
            .await
            .map_err(store_error)?
        {
            None => Ok(None),
            Some(d) => serde_json::from_str(&d.body)
                .map(Some)
                .map_err(|e| KgError::invalid(format!("{id}: {e}"))),
        }
    }

    /// Current capabilities: `[{capability, purpose, revision, requirements}]`.
    pub async fn specs(&self, project: &str) -> Result<Vec<Value>> {
        self.project(project).await?;
        let mut out = Vec::new();
        for meta in self
            .store
            .list_documents(project, Some(SPEC_KIND))
            .await
            .map_err(store_error)?
        {
            let Some(cap) = meta
                .id
                .strip_prefix("specs/")
                .and_then(|r| r.strip_suffix(".toon"))
            else {
                continue;
            };
            let Some(v) = self.toon_document(project, SPEC_KIND, &meta.id).await? else {
                continue;
            };
            out.push(json!({
                "capability": v.get("capacidade").and_then(Value::as_str).unwrap_or(cap),
                "purpose": v.get("proposito").cloned().unwrap_or(Value::Null),
                "revision": v.get("revisao").cloned().unwrap_or(Value::Null),
                "requirements": v.get("requisitos").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
            }));
        }
        Ok(out)
    }

    pub async fn spec(&self, project: &str, capability: &str) -> Result<Value> {
        self.project(project).await?;
        self.toon_document(project, SPEC_KIND, &format!("specs/{capability}.toon"))
            .await?
            .ok_or_else(|| {
                KgError::not_found(format!("capability not found: {capability}"))
                    .at("capability")
                    .hint("list them with kg_spec_list")
            })
    }

    /// Changes with title, state, phase and dates; `state` filters.
    pub async fn changes_list(&self, project: &str, state: Option<&str>) -> Result<Vec<Value>> {
        self.project(project).await?;
        let docs = self
            .store
            .list_documents(project, Some(CHANGE_KIND))
            .await
            .map_err(store_error)?;
        let mut out = Vec::new();
        for meta in &docs {
            let Some(id) = meta
                .id
                .strip_prefix("changes/")
                .and_then(|r| r.strip_suffix("/change.toon"))
            else {
                continue;
            };
            if id.contains('/') {
                continue;
            }
            let change = self
                .toon_document(project, CHANGE_KIND, &meta.id)
                .await?
                .unwrap_or(Value::Null);
            let st = self
                .json_document(project, CHANGE_KIND, &format!("changes/{id}/estado.json"))
                .await?
                .unwrap_or(json!({}));
            let current = st
                .get("estado")
                .and_then(Value::as_str)
                .unwrap_or("proposta")
                .to_string();
            if state.is_some_and(|s| s != current) {
                continue;
            }
            out.push(json!({
                "id": id,
                "title": change.get("titulo"),
                "objective": change.get("objetivo"),
                "phase": change.get("fase"),
                "state": current,
                "createdAt": st.get("criadoEm"),
                "updatedAt": st.get("atualizadoEm"),
                "dependencies": change.get("dependencias"),
            }));
        }
        out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
        Ok(out)
    }

    pub async fn change(&self, project: &str, id: &str) -> Result<Value> {
        self.project(project).await?;
        let change = self
            .toon_document(project, CHANGE_KIND, &format!("changes/{id}/change.toon"))
            .await?
            .ok_or_else(|| {
                KgError::not_found(format!("change not found: {id}"))
                    .at("id")
                    .hint("list them with kg_change_list")
            })?;
        let state = self
            .json_document(project, CHANGE_KIND, &format!("changes/{id}/estado.json"))
            .await?;
        let manifest = self
            .json_document(
                project,
                CHANGE_KIND,
                &format!("changes/{id}/manifesto.json"),
            )
            .await?;
        let has_canvas = self
            .store
            .get_document(project, CHANGE_KIND, &format!("changes/{id}/canvas.json"))
            .await
            .map_err(store_error)?
            .is_some();
        Ok(
            json!({"id": id, "change": change, "state": state, "manifest": manifest, "hasCanvas": has_canvas}),
        )
    }

    // ------------------------------------------------------------------ merge, retype, synonyms

    pub async fn merge(
        &self,
        project: &str,
        keep: &str,
        absorb: &str,
        meta: &WriteMeta,
    ) -> Result<MergeOutcome> {
        self.write(project, meta, false, |g, ctx| {
            merge::merge(g, keep, absorb, meta.note.as_deref(), ctx)
        })
        .await
    }

    pub async fn retype(
        &self,
        project: &str,
        id: &str,
        new_type: &str,
        meta: &WriteMeta,
    ) -> Result<Edge> {
        self.write(project, meta, false, |g, ctx| {
            merge::retype(g, id, new_type, meta.note.as_deref(), ctx)
        })
        .await
    }

    /// Synonym groups worth adding, mined from the titles and aliases (read only; nothing is
    /// saved or applied): the Portuguese ↔ English term pairs that appear together in at least
    /// three nodes and are in no group yet, as `{group: [pt, en], nodes: [ids]}`.
    pub async fn mine_synonyms(&self, project: &str) -> Result<Vec<Value>> {
        let schema = self.schema(project).await?;
        let (graph, _) = self.graph(project).await?;
        let words = |t: &str| -> String {
            let spaced: String = text::normalize(t)
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .collect();
            format!(" {} ", spaced.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        let known: std::collections::HashSet<String> =
            schema.synonyms.iter().flatten().map(|t| text::normalize(t)).collect();
        let texts: Vec<(&str, String)> = graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), words(&format!("{} {}", n.title, n.aliases.join(" ")))))
            .collect();
        let mut out = Vec::new();
        let mut pairs: Vec<(&str, &str)> = kg_core::aliases::translation_pairs().to_vec();
        pairs.sort();
        for (pt, en) in pairs {
            if known.contains(&text::normalize(pt)) || known.contains(&text::normalize(en)) {
                continue;
            }
            let (a, b) = (words(pt), words(en));
            let ids: Vec<&str> = texts
                .iter()
                .filter(|(_, t)| t.contains(&a) && t.contains(&b))
                .map(|(id, _)| *id)
                .collect();
            if ids.len() >= 3 {
                out.push(json!({"group": [pt, en], "nodes": ids}));
            }
        }
        Ok(out)
    }

    /// `list`, `add` (2–12 one-word terms, none already in a group) or `remove` (the group containing the first term).
    pub async fn synonyms(&self, project: &str, action: &str, group: &[String]) -> Result<Value> {
        let mut schema = self.schema(project).await?;
        let terms: Vec<String> = group
            .iter()
            .map(|t| text::normalize(t.trim()))
            .filter(|t| !t.is_empty())
            .collect();
        match action {
            "list" => return Ok(json!({"groups": schema.synonyms})),
            "add" => {
                if !(2..=12).contains(&terms.len()) {
                    return Err(KgError::invalid("a group has 2 to 12 terms").at("group"));
                }
                for (i, t) in terms.iter().enumerate() {
                    if t.split_whitespace().count() != 1 {
                        return Err(KgError::invalid(format!("one word per term: {t:?}"))
                            .at(format!("group[{i}]")));
                    }
                    if terms[..i].contains(t) {
                        return Err(KgError::invalid(format!("repeated term: {t:?}"))
                            .at(format!("group[{i}]")));
                    }
                    if let Some(existing) = schema
                        .synonyms
                        .iter()
                        .find(|g| g.iter().any(|x| text::normalize(x) == *t))
                    {
                        return Err(KgError::conflict(format!(
                            "{t:?} is already in the group {existing:?}"
                        ))
                        .at(format!("group[{i}]"))
                        .hint("remove that group first or drop the term"));
                    }
                }
                schema.synonyms.push(terms.clone());
            }
            "remove" => {
                let Some(first) = terms.first() else {
                    return Err(KgError::invalid("give a term of the group to remove").at("group"));
                };
                let before = schema.synonyms.len();
                schema
                    .synonyms
                    .retain(|g| !g.iter().any(|x| text::normalize(x) == *first));
                if schema.synonyms.len() == before {
                    return Err(
                        KgError::not_found(format!("no group contains {first:?}")).at("group")
                    );
                }
            }
            other => {
                return Err(KgError::invalid(format!(
                    "unknown action: {other:?} (list, add, remove)"
                ))
                .at("action"));
            }
        }
        schema.validate()?;
        self.store
            .put_schema(project, &schema)
            .await
            .map_err(store_error)?;
        Ok(json!({"groups": schema.synonyms}))
    }

    // ------------------------------------------------------------------ journal views

    /// What changed in a period: `{period, events, summary, items}` with counts by operation, type and domain.
    #[allow(clippy::too_many_arguments)]
    pub async fn changes_summary(
        &self,
        project: &str,
        since: Option<Timestamp>,
        until: Option<Timestamp>,
        domains: &[String],
        tasks_filter: &[String],
        by: &[String],
        natures: &[String],
        operations: &[String],
    ) -> Result<Value> {
        self.project(project).await?;
        let since = since.unwrap_or_else(|| time::now() - chrono::Duration::days(7));
        let entries = self
            .store
            .journal_range(project, Some(since), until)
            .await
            .map_err(store_error)?;
        let (graph, _) = self.graph(project).await?;
        let domain_of = |e: &JournalEntry| -> Option<String> {
            match e.nature.as_str() {
                "node" => graph.node(&e.id).and_then(|n| n.domain.clone()),
                "edge" => graph
                    .edge(&e.id)
                    .and_then(|x| graph.node(&x.from))
                    .and_then(|n| n.domain.clone()),
                _ => None,
            }
        };
        let kept: Vec<&JournalEntry> = entries
            .iter()
            .filter(|e| domains.is_empty() || domain_of(e).is_some_and(|d| domains.contains(&d)))
            .filter(|e| {
                tasks_filter.is_empty() || e.task.as_ref().is_some_and(|t| tasks_filter.contains(t))
            })
            .filter(|e| by.is_empty() || e.by.as_ref().is_some_and(|b| by.contains(b)))
            .filter(|e| natures.is_empty() || natures.contains(&e.nature))
            .filter(|e| operations.is_empty() || operations.contains(&e.operation))
            .collect();
        let mut by_op: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_type: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_domain: BTreeMap<String, usize> = BTreeMap::new();
        let mut items: BTreeMap<String, Value> = BTreeMap::new();
        for e in &kept {
            *by_op.entry(e.operation.clone()).or_default() += 1;
            *by_type.entry(journal_kind(&e.id, &e.nature)).or_default() += 1;
            *by_domain
                .entry(domain_of(e).unwrap_or_else(|| "no-domain".into()))
                .or_default() += 1;
            let exists = match e.nature.as_str() {
                "node" => graph.node(&e.id).is_some(),
                "edge" => graph.edge(&e.id).is_some(),
                _ => true,
            };
            let item = items.entry(e.id.clone()).or_insert_with(
                || json!({"id": e.id, "nature": e.nature, "operations": [], "removed": !exists}),
            );
            if let Some(ops) = item["operations"].as_array_mut()
                && !ops.iter().any(|o| o == &json!(e.operation))
            {
                ops.push(json!(e.operation));
            }
            if let Some(t) = match e.nature.as_str() {
                "node" => graph.node(&e.id).map(|n| n.title.clone()),
                _ => None,
            } {
                item["title"] = json!(t);
            }
        }
        Ok(json!({
            "period": {"since": time::format(since), "until": until.map(time::format)},
            "events": kept.len(),
            "summary": {"byOperation": by_op, "byType": by_type, "byDomain": by_domain},
            "items": items.into_values().collect::<Vec<_>>(),
        }))
    }

    /// Items a session created, updated or revalidated, with operation and time.
    pub async fn session_audit(&self, project: &str, session: &str) -> Result<Value> {
        self.project(project).await?;
        let entries = self
            .store
            .journal_range(project, None, None)
            .await
            .map_err(store_error)?;
        let mine: Vec<&JournalEntry> = entries
            .iter()
            .filter(|e| e.session.as_deref() == Some(session))
            .collect();
        let records = self
            .store
            .sessions(project, 10_000)
            .await
            .map_err(store_error)?;
        let declared: Vec<_> = records
            .iter()
            .filter(|r| r.session.as_deref() == Some(session))
            .collect();
        let mut by_nature: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for e in &mine {
            by_nature.entry(e.nature.clone()).or_default().push(json!({"id": e.id, "operation": e.operation, "at": time::format(e.at), "task": e.task}));
        }
        Ok(
            json!({"session": session, "writes": mine.len(), "byNature": by_nature, "nothingToRecord": declared}),
        )
    }

    // ------------------------------------------------------------------ health and maintenance

    /// Integrity of the graph against the schema: `{valid, errors, warnings}`, read-only.
    pub async fn validate(&self, project: &str) -> Result<Value> {
        let (g, revision) = self.graph(project).await?;
        let report = kg_core::ops::validate_graph_report(&g, &self.schema(project).await?);
        Ok(json!({
            "project": project, "revision": revision, "valid": report.errors.is_empty(),
            "errors": report.errors, "warnings": report.warnings,
        }))
    }

    /// Authorship, review backlog, never-reviewed items, obsolete candidates, hubs and usage (most
    /// used items, nodes unread for 90 days, frequent search gaps).
    pub async fn health(&self, project: &str) -> Result<Value> {
        let (mut g, revision) = self.graph(project).await?;
        let now = time::now();
        let schema = self.schema(project).await?;
        let claims = crate::insights::quarantine(&mut g, now, &schema);
        let conflicts = kg_core::measurements::conflicts(&g, now);
        let mut authors: BTreeMap<String, usize> = BTreeMap::new();
        for n in &g.nodes {
            *authors.entry(n.provenance.created_by.clone()).or_default() += 1;
        }
        let unknown = authors.get(kg_core::UNKNOWN_AUTHOR).copied().unwrap_or(0);
        let degrees = g.degrees();
        let mut hubs: Vec<(&str, usize)> = degrees.iter().map(|(k, v)| (*k, *v)).collect();
        hubs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let isolated: Vec<&str> = g
            .nodes
            .iter()
            .filter(|n| n.cycle.status != Status::Obsolete && !degrees.contains_key(n.id.as_str()))
            .map(|n| n.id.as_str())
            .collect();
        let overdue = |days: i64| {
            g.nodes
                .iter()
                .filter(|n| {
                    effective_status(&n.cycle, now) == Status::Expired
                        && now - n.cycle.next_review_at > chrono::Duration::days(days)
                })
                .count()
        };
        let obsolete_candidates: Vec<Value> = g
            .nodes
            .iter()
            .filter(|n| effective_status(&n.cycle, now) == Status::Expired && now - n.cycle.next_review_at > chrono::Duration::days(90) && n.cycle.reviews == 0)
            .map(|n| json!({"id": n.id, "title": n.title, "nextReviewAt": time::format(n.cycle.next_review_at)}))
            .collect();
        let never_reviewed = g
            .nodes
            .iter()
            .filter(|n| n.cycle.reviews == 0 && n.cycle.status != Status::Obsolete)
            .count();
        let without_domain = g
            .nodes
            .iter()
            .filter(|n| n.domain.is_none() && n.cycle.status != Status::Obsolete)
            .count();
        let validation = kg_core::ops::validate_graph_report(&g, &schema);
        let usage = self.usage_report_for(project, &g).await?;
        let active = |cycle: &Cycle| effective_status(cycle, now) == Status::Active;
        let eligible = g.nodes.iter().filter(|n| active(&n.cycle)).collect::<Vec<_>>();
        let mut report = json!({
            "emergingGroups": crate::insights::emerging(&g, now),
            "contradictions": {
                "flaggedNodes": claims.len(),
                "examples": claims.iter().take(12).map(|(id,other)|json!({"id":id,"opposes":other})).collect::<Vec<_>>(),
                "measurements": conflicts.len(),
                "observations": conflicts.iter().take(12).collect::<Vec<_>>()
            },
            "evidence": {
                "activeNodes": eligible.len(),
                "withSource": eligible.iter().filter(|n| !n.sources.is_empty()).count(),
                "withLocalHash": eligible.iter().filter(|n| n.sources.iter().any(|s| s.is_local() && s.hash.is_some())).count(),
                "activeEdges": g.edges.iter().filter(|e| active(&e.cycle)).count(),
                "edgesWithSource": g.edges.iter().filter(|e| active(&e.cycle) && !e.sources.is_empty()).count(),
                "suspectEdges": g.edges.iter().filter(|e| e.cycle.status == Status::Suspect).count(),
                "expiredEdges": g.edges.iter().filter(|e| effective_status(&e.cycle, now) == Status::Expired).count()
            },
            "project": project, "revision": revision, "nodes": g.nodes.len(), "edges": g.edges.len(),
            "authorship": {"byAuthor": authors, "unknown": unknown},
            "review": {"expired": g.nodes.iter().filter(|n| effective_status(&n.cycle, now) == Status::Expired).count(),
                       "suspect": g.nodes.iter().filter(|n| n.cycle.status == Status::Suspect).count(),
                       "overdue30d": overdue(30), "overdue90d": overdue(90), "neverReviewed": never_reviewed},
            "obsoleteCandidates": obsolete_candidates,
            "isolated": isolated, "withoutDomain": without_domain,
            "hubs": hubs.iter().take(10).map(|(id, d)| json!({"id": id, "degree": d})).collect::<Vec<_>>(),
            "validationErrors": validation.errors, "validationWarnings": validation.warnings,
        });
        if let (Some(r), Value::Object(u)) = (report.as_object_mut(), usage) {
            r.extend(u);
        }
        Ok(report)
    }

    /// Mechanical upkeep (no author needed): persists expired statuses, checks local sources
    /// (changed → suspect with the divergence, which propagates to dependents) and validates the graph. `dry_run` only reports.
    pub async fn maintenance(
        &self,
        project: &str,
        by: Option<String>,
        dry_run: bool,
    ) -> Result<Value> {
        let meta = WriteMeta {
            by: by.or_else(|| Some("kg-maintenance".into())),
            session: None,
            task: None,
            note: None,
            secret_confirmed: false,
        };
        let report = self
            .write(project, &meta, dry_run, |g, ctx| {
                let mut expired = Vec::new();
                let mut suspect = Vec::new();
                let mut moved = Vec::new();
                let mut unavailable = Vec::new();
                let mut committed = Vec::new();
                let check = |sources: &mut Vec<kg_core::Source>, id: &str, divergences: &mut Vec<String>, moved: &mut Vec<String>, unavailable: &mut Vec<String>, committed: &mut Vec<Value>| {
                    for s in sources.iter_mut() {
                        let unchanged = match sources::verify(ctx.root, s) {
                            SourceState::Ok => true,
                            SourceState::Moved(lines) => {
                                s.lines = Some(lines);
                                moved.push(format!("{id}: {}", s.label()));
                                true
                            }
                            SourceState::Changed => {
                                divergences.push(format!("source changed: {}", s.label()));
                                false
                            }
                            SourceState::Removed => {
                                divergences.push(format!("source removed: {}", s.label()));
                                false
                            }
                            SourceState::Unavailable => {
                                unavailable.push(format!("{id}: {}", s.label()));
                                false
                            }
                            SourceState::NotLocal => false,
                        };
                        if unchanged && sources::confirm_commit(ctx.root, s) {
                            committed.push(json!({
                                "id": id,
                                "source": s.label(),
                                "commit": s.commit.clone()
                            }));
                        }
                    }
                };
                // Expires or marks one item; returns whether its sources made it suspect just now.
                // A suspicion that only repeats what is recorded does not move the review date.
                let mut settle = |cycle: &mut Cycle, id: &str, div: Vec<String>| {
                    if cycle.status == Status::Active && lifecycle::is_expired(cycle, ctx.now) {
                        cycle.status = Status::Expired;
                        expired.push(id.to_string());
                    }
                    if div.is_empty() {
                        return false;
                    }
                    suspect.push(id.to_string());
                    let known = cycle.status == Status::Suspect
                        && lifecycle::own_divergences(cycle).into_iter().eq(div.iter());
                    !known && lifecycle::mark_suspect(cycle, div, ctx.now)
                };
                let mut newly_suspect = Vec::new();
                for n in g.nodes.iter_mut().filter(|n| n.cycle.status != Status::Obsolete) {
                    let mut div = Vec::new();
                    check(&mut n.sources, &n.id, &mut div, &mut moved, &mut unavailable, &mut committed);
                    if settle(&mut n.cycle, &n.id, div) {
                        newly_suspect.push(n.id.clone());
                    }
                }
                for e in g.edges.iter_mut().filter(|e| e.cycle.status != Status::Obsolete) {
                    let mut div = Vec::new();
                    check(&mut e.sources, &e.id, &mut div, &mut moved, &mut unavailable, &mut committed);
                    settle(&mut e.cycle, &e.id, div);
                }
                // after every source was checked, so a dependent whose own source changed keeps both divergences
                let mut propagated = Vec::new();
                for origin in &newly_suspect {
                    let marked = lifecycle::propagate_suspicion(
                        g, origin, ctx.schema, ctx.now, &Actor::default(), SuspicionCause::SourceChanged, true,
                    );
                    propagated.extend(marked.into_iter().map(|id| json!({"id": id, "dependency": origin})));
                }
                let validation = kg_core::ops::validate_graph_report(g, ctx.schema);
                Ok(json!({"simulated": dry_run, "expired": expired, "suspect": suspect, "propagated": propagated, "sourcesMoved": moved, "sourcesCommitted": committed, "sourcesUnavailable": unavailable, "validationErrors": validation.errors, "validationWarnings": validation.warnings}))
            })
            .await?;
        Ok(report)
    }

    /// All likely duplicate node pairs, read-only.
    pub async fn duplicate_pairs(
        &self,
        project: &str,
    ) -> Result<Vec<kg_core::similarity::PairCandidate>> {
        self.duplicate_pairs_at(project, kg_core::similarity::READ_THRESHOLD).await
    }

    /// [`Kg::duplicate_pairs`] from a similarity threshold in (0, 1].
    pub async fn duplicate_pairs_at(
        &self,
        project: &str,
        threshold: f64,
    ) -> Result<Vec<kg_core::similarity::PairCandidate>> {
        if !(threshold > 0.0 && threshold <= 1.0) {
            return Err(KgError::invalid("threshold must be above 0 and at most 1").at("threshold"));
        }
        let (graph, _) = self.graph(project).await?;
        Ok(kg_core::similarity::pairs(&graph, threshold))
    }

    /// Infers domains for eligible nodes as a batch, without allowing this run's results to cascade.
    pub async fn infer_domains(
        &self,
        project: &str,
        by: Option<String>,
        dry_run: bool,
    ) -> Result<kg_core::domains::BatchInference> {
        let meta = WriteMeta {
            by: by.or_else(|| Some("kg-maintenance".into())),
            ..Default::default()
        };
        self.write(project, &meta, dry_run, kg_core::domains::infer_batch)
            .await
    }

    // ------------------------------------------------------------------ tasks

    pub async fn task_dossier(&self, project: &str, task: &str) -> Result<Value> {
        let (g, _) = self.graph(project).await?;
        let canvases: Vec<CanvasRef> = self
            .canvases(project)
            .await?
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        tasks::dossier(&g, &canvases, task, time::now())
    }

    pub async fn task_report(
        &self,
        project: &str,
        task: &str,
        base_url: Option<&str>,
    ) -> Result<String> {
        let (g, _) = self.graph(project).await?;
        let canvases: Vec<CanvasRef> = self
            .canvases(project)
            .await?
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        tasks::report(&g, &canvases, task, base_url, time::now())
    }

    /// Links (or unlinks) nodes, canvases and specs to a task. Every error at once in `errors`.
    pub async fn task_link(
        &self,
        project: &str,
        task: &str,
        req: &LinkRequest,
        meta: &WriteMeta,
        dry_run: bool,
    ) -> Result<std::result::Result<LinkPlan, Vec<KgError>>> {
        let mut meta = meta.clone();
        meta.task = None;
        let schema = self.schema(project).await?;
        let root = self.root(project).await?;
        for attempt in 1..=MAX_ATTEMPTS {
            let (before, revision) = self.graph(project).await?;
            let canvases = self.canvases(project).await?;
            let refs: Vec<CanvasRef> = canvases.iter().map(|(r, _)| r.clone()).collect();
            let specs: Vec<String> = self
                .specs(project)
                .await?
                .iter()
                .filter_map(|s| s["capability"].as_str().map(str::to_string))
                .collect();
            let known = (!specs.is_empty()).then_some(specs.as_slice());
            let plan = match tasks::plan_link(&before, &refs, task, req, known) {
                Ok(p) => p,
                Err(errors) => return Ok(Err(errors)),
            };
            if dry_run {
                return Ok(Ok(plan));
            }
            let mut graph = before.clone();
            let ctx = Ctx {
                schema: &schema,
                root: &root,
                now: time::now(),
                actor: meta.actor(),
                secret_confirmed: meta.secret_confirmed,
            };
            tasks::apply_link(&mut graph, &plan, &ctx);
            let mut changes = ChangeSet::between(&before, &graph);
            let legacy = format!("tarefa-{}", plan.task);
            for (id, adding) in plan
                .add_canvases
                .iter()
                .map(|c| (c, true))
                .chain(plan.remove_canvases.iter().map(|c| (c, false)))
            {
                let (_, mut v) = canvases
                    .iter()
                    .find(|(r, _)| r.id == *id)
                    .cloned()
                    .expect("validated canvas");
                let mut tags = str_list(v.get("tags"));
                if adding {
                    tags.push(plan.tag.clone());
                } else {
                    tags.retain(|t| *t != plan.tag && *t != legacy);
                }
                v["tags"] = json!(tags);
                changes.put_documents.push(kg_core::DocumentWrite {
                    kind: CANVAS_KIND.into(),
                    id: canvas_path(id),
                    content_type: "application/json".into(),
                    body: serde_json::to_string_pretty(&v)
                        .map_err(|e| KgError::invalid(e.to_string()))?,
                });
            }
            if changes.is_empty() {
                return Ok(Ok(plan));
            }
            let journal = journal_for(&before, &changes, &meta, ctx.now);
            match self
                .store
                .commit(project, revision, &changes, &journal)
                .await
            {
                Ok(_) => return Ok(Ok(plan)),
                Err(StoreError::Conflict { .. }) if attempt < MAX_ATTEMPTS => {
                    tokio::task::yield_now().await;
                }
                Err(e) => return Err(store_error(e)),
            }
        }
        unreachable!("the last attempt returns")
    }

    pub async fn task_close(
        &self,
        project: &str,
        task: &str,
        syntheses: Vec<Synthesis>,
        absorb: Vec<Absorb>,
        meta: &WriteMeta,
        dry_run: bool,
    ) -> Result<CloseOutcome> {
        let canvases: Vec<CanvasRef> = self
            .canvases(project)
            .await?
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        let mut meta = meta.clone();
        meta.task = None;
        self.write(project, &meta, dry_run, |g, ctx| {
            tasks::close(
                g,
                task,
                syntheses.clone(),
                absorb.clone(),
                &canvases,
                meta.note.as_deref(),
                ctx,
            )
        })
        .await
    }

    /// Open and closed tasks with node counts.
    pub async fn tasks(&self, project: &str) -> Result<Vec<Value>> {
        let (g, _) = self.graph(project).await?;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for n in &g.nodes {
            for t in tasks::tasks_of(&n.tags) {
                *counts.entry(t).or_default() += 1;
            }
        }
        let mut ids: BTreeSet<String> = counts.keys().cloned().collect();
        ids.extend(g.tasks.keys().cloned());
        Ok(ids
            .into_iter()
            .map(|id| {
                let rec = g.tasks.get(&id);
                json!({"id": id, "state": rec.map(|t| if t.state == kg_core::TaskState::Closed { "closed" } else { "open" }).unwrap_or("unregistered"),
                       "nodes": counts.get(&id).copied().unwrap_or(0), "openedAt": rec.map(|t| time::format(t.opened_at)),
                       "closedAt": rec.and_then(|t| t.extra.get("closedAt").cloned())})
            })
            .collect())
    }
}

/// Kind of the item an id names in a graph.
pub fn nature(graph: &Graph, id: &str) -> Option<Nature> {
    graph.nature_of(id)
}
