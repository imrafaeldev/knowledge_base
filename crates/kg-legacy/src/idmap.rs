//! The legacy ↔ current id map of an imported project.
//!
//! Legacy ids carry Portuguese type prefixes (`decisao:x`, `modulo:a|depende-de|conceito:b`); the
//! Rust model uses English ones (`decision:x`, `module:a|depends-on|concept:b`). The importer
//! stores one entry per imported node and edge in the document `legacy/id-map` (identity entries
//! included, so the inverse is exact even for custom node types that already look English). Items
//! created after the import have no entry; for them the prefix translation rules answer, which is
//! also what the importer itself applies, so the two directions always agree.

use std::collections::BTreeMap;

use kg_store::Store;

use super::{ImportError, Result, node_id, relation_type};

pub(crate) const ID_MAP_KIND: &str = "legacy";
pub(crate) const ID_MAP_ID: &str = "id-map";

/// Current (English) node type → legacy (Portuguese) name.
pub(crate) fn legacy_node_type(kind: &str) -> &str {
    match kind {
        "service" => "servico",
        "module" => "modulo",
        "file" => "arquivo",
        "concept" => "conceito",
        "business-rule" => "regra-negocio",
        "flow" => "fluxo",
        "event" => "evento",
        "table" => "tabela",
        "decision" => "decisao",
        "research" => "pesquisa",
        other => other,
    }
}

/// Current (English) relation type → legacy (Portuguese) name.
pub(crate) fn legacy_relation_type(kind: &str) -> &str {
    match kind {
        "depends-on" => "depende-de",
        "calls" => "chama",
        "publishes" => "publica",
        "consumes" => "consome",
        "persists-to" => "persiste-em",
        "implements" => "implementa",
        "applies-rule" => "aplica-regra",
        "documented-in" => "documentado-em",
        "part-of" => "parte-de",
        "exposes" => "expoe",
        "decided-by" => "decidido-por",
        "replaces" => "substitui",
        "related-to" => "relacionado-a",
        other => other,
    }
}

/// Splits `from|kind|to`; node ids never contain `|`.
fn edge_parts(id: &str) -> Option<(&str, &str, &str)> {
    let (from, rest) = id.split_once('|')?;
    let (kind, to) = rest.split_once('|')?;
    Some((from, kind, to))
}

/// Bidirectional id map. Build it with [`IdMap::load`] (from a store) or
/// [`IdMap::from_document`] (from the stored document body).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdMap {
    to_current: BTreeMap<String, String>,
    to_legacy: BTreeMap<String, String>,
}

impl IdMap {
    /// Builds a map from `(legacy id, current id)` pairs.
    pub fn from_pairs<I: IntoIterator<Item = (String, String)>>(pairs: I) -> Self {
        let mut map = IdMap::default();
        for (legacy, current) in pairs {
            map.to_legacy.insert(current.clone(), legacy.clone());
            map.to_current.insert(legacy, current);
        }
        map
    }

    /// Parses the body of the document `legacy/id-map` (`{"<legacy id>": "<current id>", ...}`).
    pub fn from_document(body: &str) -> Result<Self> {
        let pairs: BTreeMap<String, String> = serde_json::from_str(body)
            .map_err(|source| ImportError::Json("legacy/id-map".into(), source))?;
        Ok(Self::from_pairs(pairs))
    }

    /// The map of `project`. A project without the document (never imported, or imported by a
    /// version that did not store it) yields an empty map, which answers by rule only.
    pub async fn load(store: &dyn Store, project: &str) -> Result<Self> {
        if store.get_project(project).await?.is_none() {
            return Err(kg_store::StoreError::ProjectNotFound(project.into()).into());
        }
        match store.get_document(project, ID_MAP_KIND, ID_MAP_ID).await? {
            Some(document) => Self::from_document(&document.body),
            None => Ok(Self::default()),
        }
    }

    /// The document body: legacy id → current id, sorted, pretty-printed.
    pub fn to_document(&self) -> String {
        serde_json::to_string_pretty(&self.to_current).unwrap_or_default()
    }

    /// Number of recorded entries (items imported; Rust-created items are not recorded).
    pub fn len(&self) -> usize {
        self.to_current.len()
    }

    pub fn is_empty(&self) -> bool {
        self.to_current.is_empty()
    }

    /// Recorded `(legacy id, current id)` pairs, sorted by legacy id.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.to_current
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
    }

    /// Current id for a legacy id (`decisao:x`, `origem|parte-de|destino`). Recorded entries win;
    /// otherwise the prefix translation applies, node endpoints of an edge resolving through the
    /// map first. An id already in the current vocabulary comes back unchanged.
    pub fn current(&self, legacy: &str) -> String {
        if let Some(current) = self.to_current.get(legacy) {
            return current.clone();
        }
        match edge_parts(legacy) {
            Some((from, kind, to)) => kg_core::edge_id(
                &self.current_node(from),
                &relation_type(kind),
                &self.current_node(to),
            ),
            None => node_id(legacy),
        }
    }

    fn current_node(&self, legacy: &str) -> String {
        self.to_current
            .get(legacy)
            .cloned()
            .unwrap_or_else(|| node_id(legacy))
    }

    /// Legacy id for a current id: the inverse of [`IdMap::current`] (recorded entries first,
    /// then the reverse prefix translation).
    pub fn legacy(&self, current: &str) -> String {
        if let Some(legacy) = self.to_legacy.get(current) {
            return legacy.clone();
        }
        match edge_parts(current) {
            Some((from, kind, to)) => format!(
                "{}|{}|{}",
                self.legacy_node(from),
                legacy_relation_type(kind),
                self.legacy_node(to)
            ),
            None => self.legacy_node(current),
        }
    }

    fn legacy_node(&self, current: &str) -> String {
        if let Some(legacy) = self.to_legacy.get(current) {
            return legacy.clone();
        }
        match current.split_once(':') {
            Some((kind, slug)) => format!("{}:{slug}", legacy_node_type(kind)),
            None => current.into(),
        }
    }
}

/// Resolves a legacy id to the current id of `project` (see [`IdMap::current`]). Loads the map on
/// every call; hold an [`IdMap`] when resolving many ids.
pub async fn resolve_legacy_id(store: &dyn Store, project: &str, legacy: &str) -> Result<String> {
    Ok(IdMap::load(store, project).await?.current(legacy))
}

/// The inverse of [`resolve_legacy_id`]: the legacy id of a current id.
pub async fn legacy_id(store: &dyn Store, project: &str, current: &str) -> Result<String> {
    Ok(IdMap::load(store, project).await?.legacy(current))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> IdMap {
        IdMap::from_pairs([
            ("conceito:a".to_string(), "concept:a".to_string()),
            // a custom legacy type that already looks English must come back exactly
            ("service:custom".to_string(), "service:custom".to_string()),
            (
                "conceito:a|relacionado-a|modulo:b".to_string(),
                "concept:a|related-to|module:b".to_string(),
            ),
        ])
    }

    #[test]
    fn resolves_nodes_and_edges_in_both_directions() {
        let ids = map();
        assert_eq!(ids.current("conceito:a"), "concept:a");
        assert_eq!(ids.legacy("concept:a"), "conceito:a");
        assert_eq!(
            ids.current("conceito:a|relacionado-a|modulo:b"),
            "concept:a|related-to|module:b"
        );
        assert_eq!(
            ids.legacy("concept:a|related-to|module:b"),
            "conceito:a|relacionado-a|modulo:b"
        );
        // identity entry: no prefix translation on the way back
        assert_eq!(ids.legacy("service:custom"), "service:custom");
    }

    #[test]
    fn unrecorded_ids_resolve_by_rule_and_are_stable() {
        let ids = map();
        // created in Rust after the import
        assert_eq!(ids.legacy("decision:novo"), "decisao:novo");
        assert_eq!(ids.current("decisao:novo"), "decision:novo");
        assert_eq!(
            ids.legacy("decision:x|decided-by|concept:a"),
            "decisao:x|decidido-por|conceito:a"
        );
        assert_eq!(
            ids.current("decisao:x|decidido-por|conceito:a"),
            "decision:x|decided-by|concept:a"
        );
        // already current / already legacy: unchanged
        assert_eq!(ids.current("decision:novo"), "decision:novo");
        assert_eq!(ids.legacy("decisao:novo"), "decisao:novo");
        assert_eq!(ids.current("sem-prefixo"), "sem-prefixo");
        assert_eq!(IdMap::default().legacy("module:m"), "modulo:m");
    }

    #[test]
    fn document_round_trips() {
        let ids = map();
        assert_eq!(IdMap::from_document(&ids.to_document()).unwrap(), ids);
        assert_eq!(ids.len(), 3);
    }
}
