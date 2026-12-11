//! Per-project schema: allowed node/relation types, lifecycle tuning, domains and synonyms.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{KgError, Result};

pub const DEFAULT_NODE_TYPES: &[&str] = &[
    "service",
    "module",
    "file",
    "concept",
    "business-rule",
    "flow",
    "endpoint",
    "event",
    "table",
    "decision",
    "research",
    "runbook",
];

pub const DEFAULT_RELATION_TYPES: &[&str] = &[
    "depends-on",
    "calls",
    "publishes",
    "consumes",
    "persists-to",
    "implements",
    "applies-rule",
    "documented-in",
    "part-of",
    "exposes",
    "decided-by",
    "replaces",
    "related-to",
];

/// Relations too generic to pass suspicion on to the neighbouring node (the edge itself is still marked).
pub const NON_PROPAGATING: &[&str] = &["related-to", "part-of"];

/// Which endpoint becomes suspect when the other one changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// The edge's source (e.g. `A depends-on B`: when B changes, A is suspect).
    Source,
    Target,
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleConfig {
    /// Review interval for each consolidation level, in days.
    pub intervals_days: Vec<u32>,
    /// Consecutive `unchanged` reviews needed to go up one level.
    pub reviews_to_promote: u32,
    /// Levels lost on a `changed` review.
    pub demotion_on_change: u32,
    /// History entries kept per item.
    pub max_history: usize,
    #[serde(default = "default_propagation")]
    pub propagation: BTreeMap<String, Direction>,
    #[serde(default = "one")]
    pub propagation_depth: u32,
}

fn one() -> u32 {
    1
}

fn default_propagation() -> BTreeMap<String, Direction> {
    [
        "depends-on",
        "implements",
        "applies-rule",
        "decided-by",
        "consumes",
        "calls",
    ]
    .into_iter()
    .map(|t| (t.to_string(), Direction::Source))
    .collect()
}

impl Default for LifecycleConfig {
    fn default() -> Self {
        Self {
            intervals_days: vec![7, 14, 30, 60, 120, 240],
            reviews_to_promote: 2,
            demotion_on_change: 2,
            max_history: 10,
            propagation: default_propagation(),
            propagation_depth: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Domain {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    pub schema_version: u32,
    pub node_types: Vec<String>,
    pub relation_types: Vec<String>,
    #[serde(default)]
    pub lifecycle: LifecycleConfig,
    #[serde(default = "half")]
    pub default_proximity: f64,
    #[serde(default = "max_summary")]
    pub max_summary: usize,
    #[serde(default)]
    pub domains: Vec<Domain>,
    /// Groups of equivalent search terms.
    #[serde(default, deserialize_with = "deserialize_synonyms")]
    pub synonyms: Vec<Vec<String>>,
    /// Settings not modelled yet (search tuning, …), kept verbatim.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn half() -> f64 {
    0.5
}

fn max_summary() -> usize {
    280
}

fn deserialize_synonyms<'de, D>(deserializer: D) -> std::result::Result<Vec<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<Vec<Vec<String>>>::deserialize(deserializer)?.unwrap_or_default())
}

impl Default for Schema {
    fn default() -> Self {
        Self {
            schema_version: 1,
            node_types: DEFAULT_NODE_TYPES.iter().map(|s| s.to_string()).collect(),
            relation_types: DEFAULT_RELATION_TYPES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            lifecycle: LifecycleConfig::default(),
            default_proximity: 0.5,
            max_summary: 280,
            domains: Vec::new(),
            synonyms: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl Schema {
    pub fn max_level(&self) -> u32 {
        self.lifecycle.intervals_days.len().saturating_sub(1) as u32
    }

    pub fn interval(&self, level: u32) -> chrono::Duration {
        let days = self
            .lifecycle
            .intervals_days
            .get(level as usize)
            .copied()
            .unwrap_or(7);
        chrono::Duration::days(days as i64)
    }

    pub fn has_domain(&self, id: &str) -> bool {
        self.domains.iter().any(|d| d.id == id)
    }

    /// Returns every problem at once (an empty list means valid).
    pub fn errors(&self) -> Vec<KgError> {
        let mut errors = Vec::new();
        let mut push = |path: &str, msg: String| errors.push(KgError::invalid(msg).at(path));
        if self.relation_types.is_empty() {
            push(
                "relationTypes",
                "schema: relationTypes must not be empty".into(),
            );
        }
        let lc = &self.lifecycle;
        if lc.intervals_days.is_empty() || lc.intervals_days.contains(&0) {
            push(
                "lifecycle.intervalsDays",
                "schema: intervalsDays must be a non-empty list of positive days".into(),
            );
        }
        if lc.reviews_to_promote == 0 {
            push(
                "lifecycle.reviewsToPromote",
                "schema: reviewsToPromote must be >= 1".into(),
            );
        }
        if lc.max_history == 0 {
            push(
                "lifecycle.maxHistory",
                "schema: maxHistory must be >= 1".into(),
            );
        }
        for t in lc.propagation.keys() {
            if !self.relation_types.contains(t) {
                push(
                    &format!("lifecycle.propagation.{t}"),
                    format!("schema: unknown relation type in propagation: {t:?}"),
                );
            } else if NON_PROPAGATING.contains(&t.as_str()) {
                push(
                    &format!("lifecycle.propagation.{t}"),
                    format!("schema: '{t}' does not propagate suspicion to nodes; remove it"),
                );
            }
        }
        if !(0.0..=1.0).contains(&self.default_proximity) {
            push(
                "defaultProximity",
                "schema: defaultProximity must be between 0 and 1".into(),
            );
        }
        let id_re = regex::Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").expect("regex");
        let mut seen = std::collections::HashSet::new();
        for (i, d) in self.domains.iter().enumerate() {
            if !id_re.is_match(&d.id) {
                push(
                    &format!("domains[{i}].id"),
                    format!("schema: invalid domain id {:?} (kebab-case)", d.id),
                );
            }
            if d.id == "sem-dominio" {
                push(
                    &format!("domains[{i}].id"),
                    "schema: the domain id 'sem-dominio' is reserved".into(),
                );
            }
            if !seen.insert(d.id.as_str()) {
                push(
                    &format!("domains[{i}].id"),
                    format!("schema: duplicated domain {:?}", d.id),
                );
            }
            if d.name.trim().is_empty() {
                push(
                    &format!("domains[{i}].name"),
                    format!("schema: domain {:?} requires 'name'", d.id),
                );
            }
        }
        let mut owners: std::collections::HashMap<String, usize> = Default::default();
        for (i, group) in self.synonyms.iter().enumerate() {
            if !(2..=12).contains(&group.len()) {
                push(
                    &format!("synonyms[{i}]"),
                    "schema: a synonym group needs 2 to 12 terms".into(),
                );
                continue;
            }
            let mut within = std::collections::HashSet::new();
            for t in group {
                let normalized = crate::text::normalize(t);
                let tokens: Vec<_> = normalized
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .filter(|term| !term.is_empty())
                    .collect();
                if tokens.len() != 1 {
                    push(
                        &format!("synonyms[{i}]"),
                        format!("schema: {t:?} must be a single word"),
                    );
                    continue;
                }
                let k = tokens[0].to_string();
                if !within.insert(k.clone()) {
                    push(
                        &format!("synonyms[{i}]"),
                        format!("schema: repeated term {t:?}"),
                    );
                    continue;
                }
                if let Some(j) = owners.get(&k).filter(|j| **j != i) {
                    push(
                        &format!("synonyms[{i}]"),
                        format!("schema: {t:?} is already in synonyms[{j}]"),
                    );
                } else {
                    owners.insert(k, i);
                }
            }
        }
        if let Some(relations) = self.extra.get("relacoes") {
            if let Some(relations) = relations.as_object() {
                if let Some(maximum) = relations.get("genericaMaxima")
                    && !maximum
                        .as_f64()
                        .is_some_and(|value| (0.0..=1.0).contains(&value))
                {
                    push(
                        "relacoes.genericaMaxima",
                        "schema: generic relation maximum must be between 0 and 1".into(),
                    );
                }
            } else {
                push("relacoes", "schema: 'relacoes' must be an object".into());
            }
        }
        if let Some(search) = self.extra.get("search").or_else(|| self.extra.get("busca")) {
            if let Some(search) = search.as_object() {
                if let Some(boost) = search.get("reforcoUso")
                    && !boost
                        .as_f64()
                        .is_some_and(|value| (0.0..=1.0).contains(&value))
                {
                    push(
                        "search.reforcoUso",
                        "schema: usage reinforcement must be between 0 and 1".into(),
                    );
                }
            } else {
                push("search", "schema: 'search' must be an object".into());
            }
        }
        errors.extend(crate::domains::repository_errors(self));
        errors.extend(crate::measurements::catalog_errors(self));
        errors
    }

    pub fn validate(&self) -> Result<()> {
        match self.errors().into_iter().next() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_valid_and_round_trips() {
        let s = Schema::default();
        assert!(s.errors().is_empty());
        let json = serde_json::to_string(&s).unwrap();
        let back: Schema = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
        assert_eq!(s.max_level(), 5);
    }

    #[test]
    fn rejects_bad_propagation() {
        let mut s = Schema::default();
        s.lifecycle
            .propagation
            .insert("related-to".into(), Direction::Source);
        s.lifecycle
            .propagation
            .insert("nope".into(), Direction::Both);
        assert_eq!(s.errors().len(), 2);
    }

    #[test]
    fn rejects_reserved_domain_ids_and_empty_names() {
        let mut schema = Schema::default();
        schema.domains.push(Domain {
            id: "sem-dominio".into(),
            name: " ".into(),
            description: String::new(),
            extra: BTreeMap::new(),
        });
        let errors = schema.errors();
        assert!(
            errors
                .iter()
                .any(|e| e.path.as_deref() == Some("domains[0].id"))
        );
        assert!(
            errors
                .iter()
                .any(|e| e.path.as_deref() == Some("domains[0].name"))
        );
    }

    #[test]
    fn synonym_schema_requires_unique_single_words_and_caps_group_size() {
        let schema = Schema {
            synonyms: vec![
                vec!["same".into(), "same".into()],
                vec!["two words".into(), "valid".into()],
                (0..13).map(|i| format!("word{i}")).collect(),
            ],
            ..Default::default()
        };
        let errors = schema.errors();
        assert!(errors.iter().any(|e| e.message.contains("repeated term")));
        assert!(errors.iter().any(|e| e.message.contains("single word")));
        assert!(errors.iter().any(|e| e.message.contains("2 to 12")));
    }

    #[test]
    fn validates_relation_and_search_tuning_ranges() {
        let mut schema = Schema::default();
        schema.extra.insert(
            "relacoes".into(),
            serde_json::json!({"genericaMaxima": 1.1}),
        );
        schema
            .extra
            .insert("search".into(), serde_json::json!({"reforcoUso": -0.1}));
        let errors = schema.errors();
        assert!(
            errors
                .iter()
                .any(|e| e.path.as_deref() == Some("relacoes.genericaMaxima"))
        );
        assert!(
            errors
                .iter()
                .any(|e| e.path.as_deref() == Some("search.reforcoUso"))
        );
    }
}
