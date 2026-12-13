//! Read-only task context. Selection, quarantine and byte accounting share one graph snapshot.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use kg_core::{
    Actor, Cycle, Graph, KgError, Node, Schema, Source, Status, SuspicionCause,
    lifecycle::{self, effective_status},
    sources::{self, SourceState},
    time::{self, Timestamp},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{Kg, Result, SearchOptions, search};

#[derive(Default)]
pub struct ContextOptions {
    pub group: Option<String>,
    pub also: Vec<String>,
    pub delta: bool,
    pub adaptive: bool,
    pub if_none_match: Option<String>,
}

fn member(n: &Node, group: Option<&str>) -> bool {
    let Some(group) = group else { return true };
    // Domain IDs and tags are kebab-case. A path intersects facets without
    // synthesizing parent nodes or forcing a single classification.
    let mut parts = group.split('/');
    let first = parts.next().unwrap_or_default();
    (n.domain.as_deref() == Some(first) || n.tags.iter().any(|t| t == first))
        && parts.all(|part| n.tags.iter().any(|t| t == part))
}

fn matches_file(source: &Source, file: &str, root: &Path) -> bool {
    let Some(path) = source.path.as_deref().filter(|_| source.is_local()) else {
        return false;
    };
    let file = Path::new(file);
    if file.is_absolute() {
        return sources::resolve(root, source) == file;
    }
    file == Path::new(path)
        || source
            .repo
            .as_deref()
            .is_some_and(|r| file.strip_prefix(r).is_ok_and(|p| p == Path::new(path)))
}

// Only inspect explicitly requested local evidence. Do not update reviews, hashes or history.
fn inspect(
    g: &mut Graph,
    schema: &Schema,
    root: &Path,
    files: &[String],
    now: Timestamp,
) -> Vec<Vec<String>> {
    let mut hits = vec![Vec::new(); files.len()];
    if files.is_empty() {
        return hits;
    }
    let canonical = root.canonicalize().ok();
    let mut changed = Vec::new();
    let mut cache = HashMap::new();
    let mut check =
        |id: &str, cycle: &mut Cycle, sources: &mut [Source], endpoints: Option<(&str, &str)>| {
            if cycle.status == Status::Obsolete {
                return;
            }
            let mut reasons = Vec::new();
            for source in sources {
                let mut cited = false;
                for (file, ids) in files.iter().zip(&mut hits) {
                    if matches_file(source, file, root) {
                        cited = true;
                        if let Some((a, b)) = endpoints {
                            ids.extend([a.to_owned(), b.to_owned()])
                        } else {
                            ids.push(id.to_owned())
                        }
                    }
                }
                if !cited {
                    continue;
                }
                let path = sources::resolve(root, source);
                let state = cache
                    .entry((path.clone(), source.lines, source.hash.clone()))
                    .or_insert_with(|| match path.canonicalize() {
                        Ok(real)
                            if canonical.as_ref().is_some_and(|c| real.starts_with(c))
                                && source.hash.is_some()
                                && source.lines.is_none_or(|[a, b]| a > 0 && a <= b) =>
                        {
                            sources::verify(root, source)
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                            sources::verify(root, source)
                        }
                        _ => SourceState::Unavailable,
                    });
                let reason = match state {
                    SourceState::Ok | SourceState::NotLocal => continue,
                    SourceState::Moved(lines) => {
                        source.lines = Some(*lines);
                        continue;
                    }
                    SourceState::Changed => "changed",
                    SourceState::Removed => "removed",
                    SourceState::Unavailable => "unverifiable",
                };
                reasons.push(format!("source {reason}: {}", source.label()));
            }
            if !reasons.is_empty() {
                if endpoints.is_none() {
                    changed.push(id.to_owned())
                }
                for reason in reasons {
                    if !cycle.divergences.contains(&reason) {
                        cycle.divergences.push(reason)
                    }
                }
                cycle.status = Status::Suspect;
            }
        };
    for n in &mut g.nodes {
        check(&n.id, &mut n.cycle, &mut n.sources, None)
    }
    for e in &mut g.edges {
        check(&e.id, &mut e.cycle, &mut e.sources, Some((&e.from, &e.to)))
    }
    for origin in changed {
        lifecycle::propagate_suspicion(
            g,
            &origin,
            schema,
            now,
            &Actor::default(),
            SuspicionCause::SourceChanged,
            true,
        );
    }
    hits
}

// Reserve fixed-width upper bounds for counters, then charge each encoded element and comma.
struct Budget {
    left: usize,
}
impl Budget {
    fn push(&mut self, list: &mut Value, value: Value, reserve: usize) -> bool {
        let list = list.as_array_mut().expect("briefing array");
        let cost = value.to_string().len() + usize::from(!list.is_empty());
        if cost > self.left.saturating_sub(reserve) {
            return false;
        }
        self.left -= cost;
        list.push(value);
        true
    }
}

fn alert(id: &str, cycle: &Cycle, now: Timestamp) -> Value {
    json!({"id":id,"status":effective_status(cycle,now),"divergences":cycle.divergences})
}

impl Kg {
    pub(crate) async fn briefing_for(
        &self,
        project: &str,
        query: &str,
        files: &[String],
        task: Option<&str>,
        budget_tokens: usize,
        options: &ContextOptions,
    ) -> Result<Value> {
        let task = task.map(str::trim).filter(|t| !t.is_empty());
        let task_tag = task.and_then(kg_core::text::task_tag);
        let group = options
            .group
            .as_deref()
            .map(str::trim)
            .filter(|g| !g.is_empty());
        if query.trim().is_empty() && files.is_empty() && task_tag.is_none() && group.is_none() {
            return Err(
                KgError::new("CONTEXT_INPUT_EMPTY", "give query, files, task or group").at("query"),
            );
        }
        let limit = budget_tokens.clamp(500, 20000) * 4;
        let mut out = json!({
            "query": query, "files": files, "task": task, "nodes": [], "relations": [],
            "attention": [], "gaps": {"terms": [], "files": []}, "omitted": [],
            "estimatedTokens": 20000, "etag": "0000000000000000",
            "truncated": {"nodes": usize::MAX, "relations": usize::MAX,
                          "attention": usize::MAX, "gaps": usize::MAX}
        });
        if let Some(group) = group {
            out["group"] = json!(group)
        }
        let mut budget = Budget {
            left: limit.checked_sub(out.to_string().len()).ok_or_else(|| {
                KgError::invalid("shorten context inputs or raise budget").at("budget")
            })?,
        };
        let (mut g, _) = self.graph(project).await?;
        let schema = self.schema(project).await?;
        let now = time::now();
        let files_normalized: Vec<_> = files.iter().map(|f| f.replace('\\', "/")).collect();
        let root = if files.is_empty() {
            Default::default()
        } else {
            self.root(project).await?
        };
        crate::insights::quarantine(&mut g, now, &schema);
        let citations = inspect(&mut g, &schema, &root, &files_normalized, now);
        if let Some(path) = group.filter(|s| s.starts_with('@')) {
            crate::insights::select_cluster(&mut g, path, now);
        } else if group.is_some() {
            g.nodes.retain(|n| member(n, group))
        }
        let index: HashMap<_, _> = g.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut ids: Vec<_> = citations.iter().flatten().cloned().collect();
        if !query.trim().is_empty() {
            let mut hits = search::search(
                &g,
                &schema,
                query,
                &SearchOptions {
                    limit: 12,
                    without_cutoff: true,
                    ..Default::default()
                },
                now,
            );
            if options.adaptive {
                self.rank_by_feedback(project, &mut hits, &index, now).await;
            }
            ids.extend(hits.into_iter().map(|h| h.id));
        }
        if let Some(tag) = &task_tag {
            ids.extend(
                g.nodes
                    .iter()
                    .filter(|n| n.tags.contains(tag))
                    .map(|n| n.id.clone()),
            );
        } else if group.is_some() && files.is_empty() && query.trim().is_empty() {
            ids.extend(g.nodes.iter().map(|n| n.id.clone()));
        }
        let mut seen = HashSet::new();
        let mut active = Vec::new();
        let mut warnings = Vec::new();
        for id in &ids {
            if !seen.insert(id.as_str()) {
                continue;
            }
            let Some(&n) = index.get(id.as_str()) else {
                continue;
            };
            match effective_status(&n.cycle, now) {
                Status::Active => active.push(n),
                Status::Obsolete => (),
                _ => warnings.push(alert(id, &n.cycle, now)),
            }
        }
        let mut hidden = 0;
        let reserve = if active.is_empty() {
            0
        } else {
            budget.left * 3 / 4
        };
        for w in warnings {
            if !budget.push(&mut out["attention"], w, reserve) {
                hidden += 1
            }
        }
        let mut included = HashSet::new();
        let mut omitted = Vec::new();
        let reserve = if g.edges.is_empty() {
            0
        } else {
            budget.left / 5
        };
        for n in active {
            let source = n
                .sources
                .iter()
                .find(|s| files_normalized.iter().any(|f| matches_file(s, f, &root)))
                .or_else(|| n.sources.first())
                .map(|s| {
                    if s.is_local() {
                        s.label()
                    } else {
                        json!(s.kind).as_str().unwrap_or_default().to_owned()
                    }
                });
            let compact = json!({
                "id": n.id, "type": n.kind, "title": n.title, "summary": n.summary,
                "status": "active", "domain": n.domain, "source": source
            });
            if budget.push(
                &mut out["nodes"],
                compact,
                if included.is_empty() { 0 } else { reserve },
            ) {
                included.insert(n.id.as_str());
            } else {
                omitted.push(&n.id)
            }
        }
        let trusted = |id: &str| {
            index
                .get(id)
                .is_some_and(|n| effective_status(&n.cycle, now) == Status::Active)
        };
        let mut skipped = 0;
        let mut sent = 0;
        for e in &g.edges {
            if !(included.contains(e.from.as_str()) || included.contains(e.to.as_str()))
                || e.cycle.status == Status::Obsolete
            {
                continue;
            }
            if !index.contains_key(e.from.as_str()) || !index.contains_key(e.to.as_str()) {
                continue;
            }
            if effective_status(&e.cycle, now) != Status::Active {
                if !budget.push(&mut out["attention"], alert(&e.id, &e.cycle, now), 0) {
                    hidden += 1;
                }
                continue;
            }
            if !trusted(&e.from) || !trusted(&e.to) {
                continue;
            }
            let edge = json!({
                "id": e.id, "from": e.from, "type": e.kind,
                "to": e.to, "description": e.description
            });
            if sent < 40 && budget.push(&mut out["relations"], edge, 0) {
                sent += 1;
            } else {
                skipped += 1;
            }
        }
        let mut gaps = 0;
        for (file, hits) in files.iter().zip(citations) {
            if !hits.iter().any(|id| trusted(id))
                && !budget.push(&mut out["gaps"]["files"], json!(file), 0)
            {
                gaps += 1
            }
        }
        let mut missing = search::terms(query);
        for n in &g.nodes {
            if missing.is_empty() {
                break;
            }
            if effective_status(&n.cycle, now) == Status::Active {
                let text = search::haystack(n);
                missing.retain(|t| !text.contains(t.as_str()));
            }
        }
        for term in missing {
            if !budget.push(&mut out["gaps"]["terms"], json!(term), 0) {
                gaps += 1
            }
        }
        out["truncated"] =
            json!({"nodes":omitted.len(),"relations":skipped,"attention":hidden,"gaps":gaps});
        for id in omitted {
            if !budget.push(&mut out["omitted"], json!(id), 0) {
                break;
            }
        }
        // Hash the complete visible projection, including effective expiry and relations.
        let tag = context_tag(project, &out);
        if options.if_none_match.as_ref() == Some(&tag) {
            return Ok(json!({"unchanged":true,"etag":tag}));
        }
        out["etag"] = json!(tag);
        estimate(&mut out, "estimatedTokens");
        if options.delta {
            return Ok(self
                .deltas
                .deliver(project, out, options.if_none_match.as_deref()));
        }
        Ok(out)
    }
}

pub(crate) fn context_tag(project: &str, body: &Value) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(project, body)).unwrap())
    )[..16]
        .to_owned()
}

pub(crate) fn estimate(out: &mut Value, field: &str) {
    let base = out.to_string().len() - 5;
    let mut estimate = base.div_ceil(4);
    loop {
        let next = (base + estimate.to_string().len()).div_ceil(4);
        if next == estimate {
            break;
        }
        estimate = next;
    }
    out[field] = json!(estimate);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NeighborOptions, WriteMeta, response::ReadOptions};
    use kg_core::ops::{NewEdge, NewNode};

    #[tokio::test]
    async fn expiry_invalidates_context_and_projection_cannot_hide_quarantine() {
        let store = kg_store::open("sqlite::memory:", Default::default())
            .await
            .unwrap();
        let kg = Kg::new(store);
        kg.create_project("p", None, None).await.unwrap();
        let meta = WriteMeta {
            by: Some("fixture".into()),
            ..Default::default()
        };
        for title in ["Router", "Gateway"] {
            kg.add_node(
                "p",
                NewNode {
                    kind: "module".into(),
                    title: title.into(),
                    summary: format!("private {title} assertion"),
                    sources: vec![sources::parse_short("conversation:test").unwrap()],
                    tags: vec!["architecture".into()],
                    ..Default::default()
                },
                &meta,
            )
            .await
            .unwrap();
        }
        let router = "module:router";
        let gateway = "module:gateway";
        kg.link(
            "p",
            NewEdge {
                from: gateway.into(),
                kind: "calls".into(),
                to: router.into(),
                description: "private edge assertion".into(),
                sources: vec![],
                proximity: None,
                note: None,
            },
            &meta,
        )
        .await
        .unwrap();
        let mut options = ContextOptions {
            group: Some("architecture".into()),
            ..Default::default()
        };
        let initial = kg
            .briefing_for("p", "", &[], None, 500, &options)
            .await
            .unwrap();
        assert_eq!(initial["relations"].as_array().unwrap().len(), 1);
        options.if_none_match = initial["etag"].as_str().map(String::from);
        assert_eq!(
            kg.briefing_for("p", "", &[], None, 500, &options)
                .await
                .unwrap()["unchanged"],
            true
        );
        kg.write("p", &meta, false, |g, ctx| {
            g.edges[0].cycle.next_review_at = ctx.now;
            Ok(())
        })
        .await
        .unwrap();
        let stale = kg
            .briefing_for("p", "", &[], None, 500, &options)
            .await
            .unwrap();
        assert_eq!(stale["relations"], json!([]));
        assert_eq!(stale["attention"][0]["status"], "expired");
        assert!(!stale.to_string().contains("private edge"));
        kg.write("p", &meta, false, |g, ctx| {
            g.node_mut(router).unwrap().cycle.next_review_at = ctx.now;
            g.edges[0].cycle = lifecycle::new_cycle(ctx.schema, ctx.now);
            Ok(())
        })
        .await
        .unwrap();
        let result = kg
            .briefing_for("p", "", &[], None, 500, &options)
            .await
            .unwrap();
        assert_eq!(result["nodes"].as_array().unwrap().len(), 1);
        assert_eq!(result["relations"], json!([]));
        assert!(!result.to_string().contains("private Router"));
        assert!(
            kg.neighbors_with(
                "p",
                gateway,
                &NeighborOptions {
                    depth: 1,
                    ..Default::default()
                }
            )
            .await
            .unwrap()
            .edges
            .is_empty()
        );
        let read = ReadOptions {
            fields: vec!["summary".into()],
            ..Default::default()
        };
        let hit = kg
            .read_search("p", "router", SearchOptions::default(), &read)
            .await
            .unwrap();
        assert_eq!(hit["results"][0]["status"], "expired");
        assert!(hit["results"][0].get("summary").is_none());
        let view = kg
            .search_view("p", "router", &SearchOptions::default())
            .await
            .unwrap();
        assert!(view.get("featuredNode").is_none());
        let view = kg
            .search_view("p", "gateway", &SearchOptions::default())
            .await
            .unwrap();
        assert_eq!(view["neighbors"], json!([]));
        let item = kg.read_item("p", router, &read, None).await.unwrap();
        assert_eq!(item["effectiveStatus"], "expired");
        assert!(item["summary"].is_string());
        let unicode = kg.context("p", &"á\n".repeat(100), &[], 500).await.unwrap();
        assert_eq!(
            unicode["estimatedTokens"],
            unicode.to_string().len().div_ceil(4)
        );
        assert!(unicode.to_string().len() <= 2000);
        assert!(kg.context("p", &"🧭".repeat(500), &[], 500).await.is_err());
    }
}
