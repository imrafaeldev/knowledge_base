//! A conditional read never trusts the previous answer for eligibility. Only after
//! recomputing the full projection can the transport reuse unchanged entries.
use crate::{ContextOptions, Kg, Result};
use kg_core::KgError;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

type Fingerprint = [u8; 32];

fn hash(value: &Value) -> Fingerprint {
    Sha256::digest(value.to_string().as_bytes()).into()
}

struct Snapshot {
    project: Fingerprint,
    etag: String,
    nodes: HashMap<Fingerprint, usize>,
    relations: HashMap<Fingerprint, usize>,
    attention: HashMap<Fingerprint, usize>,
}

impl Snapshot {
    fn new(project: &str, value: &Value) -> Option<Self> {
        let positions = |items: &Value| -> Option<_> {
            Some(
                items
                    .as_array()?
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (hash(v), i))
                    .collect::<HashMap<_, _>>(),
            )
        };
        Some(Self {
            project: Sha256::digest(project.as_bytes()).into(),
            etag: value["etag"].as_str()?.to_owned(),
            nodes: positions(&value["nodes"])?,
            relations: positions(&value["relations"])?,
            attention: positions(&value["attention"])?,
        })
    }

    fn encode(&self, full: &Value) -> Value {
        let mut patch = full.clone();
        patch["deltaFrom"] = json!(self.etag);
        for (name, index) in [
            ("nodes", &self.nodes),
            ("relations", &self.relations),
            ("attention", &self.attention),
        ] {
            if let Some(items) = patch[name].as_array_mut() {
                for item in items {
                    if let Some(i) = index.get(&hash(item)) {
                        *item = json!(i)
                    }
                }
            }
        }
        // estimatedTokens belongs to the reconstructed answer. patchTokens is the wire estimate.
        patch["patchTokens"] = json!(20000);
        let bytes = patch.to_string().len();
        if bytes >= full.to_string().len() {
            return full.clone();
        }
        crate::briefing::estimate(&mut patch, "patchTokens");
        patch
    }
}

// Scoped to one engine/store. Never retain text, identifiers, inputs or credentials.
#[derive(Default)]
pub(crate) struct DeltaCache(Mutex<VecDeque<Arc<Snapshot>>>);

impl DeltaCache {
    pub(crate) fn deliver(&self, project: &str, full: Value, base: Option<&str>) -> Value {
        let Some(snapshot) = Snapshot::new(project, &full) else {
            return full;
        };
        let mut cache = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let previous = base.and_then(|tag| {
            cache
                .iter()
                .find(|s| s.project == snapshot.project && s.etag == tag)
                .cloned()
        });
        cache.retain(|s| s.etag != snapshot.etag);
        cache.push_front(Arc::new(snapshot));
        cache.truncate(64);
        drop(cache);
        match previous {
            Some(base) => base.encode(&full),
            None => full,
        }
    }
}

impl Kg {
    /// Seed an ephemeral CLI process from an explicitly supplied, complete local answer.
    pub fn remember_context(&self, project: &str, previous: &Value) -> Result<String> {
        let invalid = || {
            KgError::invalid("expected a complete previous briefing for this project")
                .at("previous")
        };
        let snapshot = Snapshot::new(project, previous).ok_or_else(invalid)?;
        if previous.get("deltaFrom").is_some() || previous.to_string().len() > 80_000 {
            return Err(invalid());
        }
        let mut body = previous.clone();
        body["estimatedTokens"] = json!(20000);
        body["etag"] = json!("0000000000000000");
        if crate::briefing::context_tag(project, &body) != snapshot.etag {
            return Err(invalid());
        }
        let tag = snapshot.etag.clone();
        let mut cache = self.deltas.0.lock().unwrap_or_else(|p| p.into_inner());
        cache.push_front(Arc::new(snapshot));
        cache.truncate(64);
        Ok(tag)
    }

    pub fn context_linked(&self, project: &str, other: &str) -> bool {
        self.context_links
            .iter()
            .any(|(a, b)| a == project && b == other)
    }

    /// A separate, directed allowlist controls combined reads. Do not pass files,
    /// tasks, feedback or usage events across the boundary.
    pub(crate) async fn combined_context(
        &self,
        project: &str,
        query: &str,
        files: &[String],
        task: Option<&str>,
        budget: usize,
        options: &ContextOptions,
    ) -> Result<Value> {
        if !files.is_empty() || task.is_some() || options.delta || options.adaptive {
            return Err(KgError::invalid(
                "combined context accepts only query, group, budget and ifNoneMatch",
            )
            .at("also"));
        }
        let mut names = vec![project];
        if options.also.len() > 3 {
            return Err(KgError::invalid("at most three additional projects").at("also"));
        }
        for other in &options.also {
            if names.contains(&other.as_str()) || !self.context_linked(project, other) {
                return Err(KgError::new(
                    "CONTEXT_SCOPE_DENIED",
                    "duplicate or unauthorized project",
                )
                .at("also"));
            }
            names.push(other);
        }
        let mut out = json!({"projects":{},"etag":"0000000000000000","estimatedTokens":20000});
        for name in &names {
            out["projects"][name] = json!(null)
        }
        let per =
            (budget.clamp(500, 20000) * 4).saturating_sub(out.to_string().len()) / names.len() / 4;
        if per < 500 {
            return Err(KgError::invalid(
                "raise budget to allow at least 500 per project plus envelope",
            )
            .at("budget"));
        }
        let local = ContextOptions {
            group: options.group.clone(),
            ..Default::default()
        };
        for name in names {
            out["projects"][name] = self
                .briefing_for(name, query, &[], None, per, &local)
                .await?;
        }
        let tag = crate::briefing::context_tag(project, &out);
        if options.if_none_match.as_ref() == Some(&tag) {
            return Ok(json!({"unchanged":true,"etag":tag}));
        }
        out["etag"] = json!(tag);
        crate::briefing::estimate(&mut out, "estimatedTokens");
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tag: &str) -> Value {
        json!({"etag":tag, "nodes":[{"id":"module:a","summary":"a".repeat(120)}],
            "relations":[],"attention":[{"id":"module:b","divergences":["source removed"]}]})
    }

    #[test]
    fn delta_cache_is_project_scoped_and_eviction_falls_back_to_full() {
        let cache = DeltaCache::default();
        cache.deliver("a", sample("initial"), None);
        let other = sample("second");
        assert_eq!(cache.deliver("b", other.clone(), Some("initial")), other);
        let mut changed = sample("third");
        changed["attention"][0]["divergences"][0] = json!("different cause");
        let patch = cache.deliver("a", changed.clone(), Some("initial"));
        assert_eq!(patch["nodes"], json!([0]));
        assert_eq!(patch["attention"], changed["attention"]);
        assert_eq!(patch["patchTokens"], patch.to_string().len().div_ceil(4));
        for i in 0..64 {
            cache.deliver("a", sample(&i.to_string()), None);
        }
        assert_eq!(
            cache.deliver("a", changed.clone(), Some("initial")),
            changed
        );
    }
}
