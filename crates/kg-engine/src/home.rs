//! Read-only home dashboard, derived from the graph, canvases and journal.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Duration;
use kg_core::{JournalEntry, KgError, time};
use serde_json::{Value, json};

use crate::{Kg, Result, store_error};

fn top(counts: BTreeMap<String, usize>, limit: usize) -> Vec<Value> {
    let mut values: Vec<_> = counts.into_iter().collect();
    values.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    values
        .into_iter()
        .take(limit)
        .map(|(name, events)| json!({"name": name, "events": events}))
        .collect()
}

pub(crate) fn encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Kg {
    /// Activity and graph summary for the last `days` calendar days.
    pub async fn home(&self, project: &str, days: u16) -> Result<Value> {
        if days == 0 {
            return Err(KgError::invalid("days must be positive").at("days"));
        }
        let now = time::now();
        let start = (now.date_naive() - Duration::days(i64::from(days) - 1))
            .and_hms_opt(0, 0, 0)
            .expect("valid midnight")
            .and_utc();
        let previous_start = now - Duration::days(14);
        let week_start = now - Duration::days(7);
        let since = start.min(previous_start);
        let (events, graph, canvases) = tokio::try_join!(
            async {
                self.store.journal_range(project, Some(since), Some(now + Duration::seconds(1)))
                    .await.map_err(store_error)
            },
            async { self.store.home_graph(project).await.map_err(store_error) },
            self.canvases(project),
        )?;
        let mut daily: BTreeMap<String, BTreeMap<String, usize>> = (0..days)
            .map(|i| {
                (
                    (start + Duration::days(i64::from(i)))
                        .format("%Y-%m-%d")
                        .to_string(),
                    BTreeMap::new(),
                )
            })
            .collect();
        let mut domains = BTreeMap::new();
        let mut agents = BTreeMap::new();
        let mut tasks = BTreeMap::new();
        let mut items: BTreeMap<(String, String), Vec<&JournalEntry>> = BTreeMap::new();
        let mut week = Vec::new();
        let mut previous = 0;
        for event in &events {
            if event.at >= week_start && event.at >= start {
                week.push(event);
            } else if event.at >= previous_start
                && (days < 14 || event.at >= start)
                && event.at < week_start
            {
                previous += 1;
            }
            if event.at < start {
                continue;
            }
            if let Some(counts) = daily.get_mut(&event.at.format("%Y-%m-%d").to_string()) {
                *counts.entry(event.nature.clone()).or_default() += 1;
            }
            items
                .entry((event.nature.clone(), event.id.clone()))
                .or_default()
                .push(event);
        }
        for event in &week {
            if let Some(agent) = &event.by {
                *agents.entry(agent.clone()).or_default() += 1;
            }
            if let Some(task) = &event.task {
                *tasks.entry(task.clone()).or_default() += 1;
            }
            let node_ids: Vec<&str> = match event.nature.as_str() {
                "node" | "no" => vec![&event.id],
                "edge" | "aresta" => event.id.split('|').step_by(2).collect(),
                "canvas" => canvases
                    .iter()
                    .find(|(c, _)| c.id == event.id)
                    .map(|(c, _)| c.cites.iter().map(String::as_str).collect())
                    .unwrap_or_default(),
                _ => Vec::new(),
            };
            let event_domains: BTreeSet<&str> = node_ids
                .iter()
                .filter_map(|id| graph.nodes.get(*id))
                .map(|node| node.domain.as_deref().unwrap_or("sem-dominio"))
                .collect();
            for domain in event_domains {
                *domains.entry(domain.to_string()).or_default() += 1;
            }
        }
        let mut recent: Vec<_> = items.into_iter().map(|((nature, id), events)| {
            let last = events.last().expect("nonempty group");
            let mut operations = Vec::new();
            for event in &events {
                if !operations.contains(&event.operation) {
                    operations.push(event.operation.clone());
                }
            }
            let (kind, title, link) = match nature.as_str() {
                "node" | "no" => {
                    let node = graph.nodes.get(&id);
                    (id.split(':').next().unwrap_or("").to_string(), node.map(|n| n.title.clone()).unwrap_or_else(|| id.clone()),
                     node.map(|_| format!("index.html#sel={}", encode(&id))))
                }
                "edge" | "aresta" => {
                    let parts: Vec<&str> = id.split('|').collect();
                    let edge = graph.edges.get(&id);
                    if parts.len() == 3 {
                        let title = |id: &str| graph.nodes.get(id).map(|n| n.title.clone()).unwrap_or_else(|| id.to_string());
                        (parts[1].into(), format!("{} → {} → {}", title(parts[0]), parts[1], title(parts[2])),
                         edge.and_then(|_| graph.nodes.get(parts[0])).map(|_| format!("index.html#sel={}", encode(parts[0]))))
                    } else {
                        (String::new(), id.clone(), None)
                    }
                }
                "canvas" => {
                    let canvas = canvases.iter().find(|(c, _)| c.id == id);
                    ("canvas".into(), canvas.map(|(c, _)| c.title.clone()).unwrap_or_else(|| id.clone()),
                     canvas.map(|_| format!("index.html#c={}", encode(&id))))
                }
                _ => (String::new(), id.clone(), None),
            };
            let removed = match nature.as_str() {
                "node" | "no" => graph.nodes.get(&id).is_none(),
                "edge" | "aresta" => graph.edges.get(&id).is_none(),
                "canvas" => !canvases.iter().any(|(c, _)| c.id == id),
                _ => true,
            };
            json!({"id": id, "nature": nature, "type": kind, "title": title, "operations": operations,
                "events": events.len(), "last": time::format(last.at), "by": last.by, "task": last.task,
                "removed": removed, "link": link})
        }).collect();
        recent.sort_by(|a, b| {
            b["last"]
                .as_str()
                .cmp(&a["last"].as_str())
                .then_with(|| b["id"].as_str().cmp(&a["id"].as_str()))
        });
        recent.truncate(15);
        let by_day: Vec<Value> = daily
            .into_iter()
            .map(|(day, counts)| {
                json!({"day": day,
                "events": counts.values().sum::<usize>(), "byNature": {
                    "node": counts.get("node").unwrap_or(&0) + counts.get("no").unwrap_or(&0),
                    "edge": counts.get("edge").unwrap_or(&0) + counts.get("aresta").unwrap_or(&0),
                    "canvas": counts.get("canvas").unwrap_or(&0)
                }})
            })
            .collect();
        let unique: BTreeSet<_> = week.iter().map(|e| (&e.nature, &e.id)).collect();
        Ok(json!({"generatedAt": time::format(now), "days": days,
            "totals": {"nodes": graph.nodes.len(), "edges": graph.edges.len(), "canvases": canvases.len()},
            "byDay": by_day, "week": {"events": week.len(), "previous": previous, "items": unique.len(),
                "created": week.iter().filter(|e| e.operation == "create" || e.operation == "criar").count(), "agents": agents.len()},
            "byDomain": top(domains, 6), "byAgent": top(agents, 5), "byTask": top(tasks, 5), "recent": recent}))
    }
}
