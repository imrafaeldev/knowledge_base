//! Economical reads of the graph and the canvases, shared by every adapter (MCP, CLI): the read
//! itself, the usage it counts and the shaping and paging of `response`.

use serde_json::{Value, json};

use crate::response::{self, ReadOptions};
use crate::usage::{UsageEvent, ids_in};
use crate::{Kg, NeighborOptions, PendingOptions, Result, SearchOptions};

impl Kg {
    /// Search with the envelope `{results, missingTerms, partial, total[, nextCursor]}`. Paged
    /// when `read` asks (`limit`/`cursor`): the search stops at its own limit, so it is asked for
    /// everything up to the end of the page. Counts the search (and its gaps) as usage.
    pub async fn read_search(
        &self,
        project: &str,
        query: &str,
        mut options: SearchOptions,
        read: &ReadOptions,
    ) -> Result<Value> {
        let revision = self.revision(project).await?;
        let position = response::cursor_position(read, revision)?;
        if read.is_paged() {
            options.limit = position + read.limit.unwrap_or(20);
        }
        let mut report = self.search_report(project, query, &options).await?;
        let mut out = json!(report);
        let mut results: Vec<Value> = out["results"].as_array().cloned().unwrap_or_default();
        if options.statuses.is_empty() {
            for item in &mut results {
                if item["status"].as_str().is_some_and(|s| s != "active") {
                    *item = json!({"id":item["id"],"type":item["type"],"status":item["status"],"quarantined":true});
                }
            }
        }
        // Earlier pages and quarantine notices are not fresh deliveries.
        report.results = report.results.into_iter().skip(position)
            .filter(|hit| !options.statuses.is_empty() || hit.status.is_none_or(|s| s == kg_core::Status::Active))
            .collect();
        self.record_search(project, query, &report).await;
        if read.is_paged() {
            let page = response::page(results, read, revision, position, Some(report.total));
            out["results"] = Value::Array(page.items);
            if let Some(cursor) = page.next_cursor {
                out["nextCursor"] = json!(cursor);
            }
        } else {
            out["results"] = Value::Array(response::apply_items(&results, read));
        }
        Ok(out)
    }

    /// The briefing of a task (query, files and task), counted as returned.
    pub async fn read_context(
        &self,
        project: &str,
        query: &str,
        files: &[String],
        task: Option<&str>,
        budget_tokens: usize,
    ) -> Result<Value> {
        self.read_context_with(project, query, files, task, budget_tokens, &crate::ContextOptions::default()).await
    }

    pub async fn read_context_with(
        &self,
        project: &str,
        query: &str,
        files: &[String],
        task: Option<&str>,
        budget_tokens: usize,
        options: &crate::ContextOptions,
    ) -> Result<Value> {
        if !options.also.is_empty() {
            return self.combined_context(project,query,files,task,budget_tokens,options).await;
        }
        let briefing = self.briefing_for(project, query, files, task, budget_tokens, options).await?;
        // Alerts and cache hits are not evidence delivered to the caller.
        let mut ids = ids_in(&briefing["nodes"]);
        ids.extend(ids_in(&briefing["relations"]));
        if !ids.is_empty() {
            self.record_usage(project, UsageEvent::Returned, &ids.into_iter().collect::<Vec<_>>(), None).await;
        }
        Ok(briefing)
    }

    /// A node or an edge (`from|type|to`) in full, with its `etag`; counts as read by `session`.
    pub async fn read_item(
        &self,
        project: &str,
        id: &str,
        read: &ReadOptions,
        session: Option<&str>,
    ) -> Result<Value> {
        let item = self.item_details(project, id).await?;
        self.record_usage(project, UsageEvent::Read, &[id.to_string()], session).await;
        Ok(response::apply_item(&item, read))
    }

    /// The neighborhood of a node, shaped and paged by nodes.
    pub async fn read_neighbors(
        &self,
        project: &str,
        id: &str,
        options: &NeighborOptions,
        read: &ReadOptions,
    ) -> Result<Value> {
        let mut hood = self.neighbors_with(project, id, options).await?;
        let now = kg_core::time::now();
        for node in std::iter::once(&mut hood.center).chain(&mut hood.nodes) {
            node.extra.insert("effectiveStatus".into(), json!(kg_core::lifecycle::effective_status(&node.cycle, now)));
        }
        for edge in &mut hood.edges {
            edge.extra.insert("effectiveStatus".into(), json!(kg_core::lifecycle::effective_status(&edge.cycle, now)));
        }
        let page = response::read_neighborhood(json!(hood), read, self.revision(project).await?)?;
        self.record_usage(project, UsageEvent::Returned, &ids_in(&page).into_iter().collect::<Vec<_>>(), None).await;
        Ok(page)
    }

    /// The review queue, shaped and paged.
    pub async fn read_pending(
        &self,
        project: &str,
        options: &PendingOptions,
        read: &ReadOptions,
    ) -> Result<Value> {
        let items: Vec<Value> = self.pending_with(project, options).await?.iter().map(|i| json!(i)).collect();
        response::read_list(items, read, self.revision(project).await?)
    }

    /// The canvases citing `node` and carrying any of `tags`, shaped and paged.
    pub async fn read_canvas_list(
        &self,
        project: &str,
        node: Option<&str>,
        tags: &[String],
        read: &ReadOptions,
    ) -> Result<Value> {
        let items: Vec<Value> = self.canvas_list(project, node, tags).await?.iter().map(|c| json!(c)).collect();
        response::read_list(items, read, self.revision(project).await?)
    }

    /// A canvas (or a past `revision`, or only some `sections`) with its `etag`; counts as read.
    pub async fn read_canvas(
        &self,
        project: &str,
        id: &str,
        revision: Option<u64>,
        sections: &[String],
        read: &ReadOptions,
        session: Option<&str>,
    ) -> Result<Value> {
        let doc = self.canvas_get_revision(project, id, revision, sections).await?;
        self.record_usage(project, UsageEvent::Read, &[id.to_string()], session).await;
        Ok(response::apply_item(&doc, read))
    }
}
