//! What every extractor hands back to the orchestration (which alone touches the graph), plus the
//! reading helpers they share.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;

use super::lexicon::{self, Scanned};

/// A file bigger than this is not read: the extractor reports it as not interpreted instead of
/// loading it whole (the Python original has no cap; real source files are far below it).
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Extractor names, as persisted in the project configuration.
pub const ROUTES_GO: &str = "rotas-go";
pub const SQL_MIGRATIONS: &str = "migracoes-sql";
pub const KAFKA_TOPICS: &str = "topicos-kafka";

/// A structural element found in the code.
///
/// `key` is the node's stable id; `summary` is the part of the summary that does not depend on who
/// uses the item (the orchestration appends the linked services); `relation` is the type of the
/// service → item edge (`None`: source only); `path`/`lines` point at the declaration.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(rename = "type")]
    pub kind: String,
    pub key: String,
    pub title: String,
    pub summary: String,
    pub path: String,
    pub lines: [u32; 2],
    pub relation: Option<String>,
    pub description: String,
    pub extractor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteInfo>,
}

/// What a route item knows beyond the common fields (used to tell routes apart).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteInfo {
    pub method: String,
    pub route: String,
    pub partial: bool,
}

/// Something an extractor recognized as a candidate but could not interpret (never becomes a node).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Uninterpreted {
    pub extractor: String,
    pub file: String,
    pub line: u32,
    pub snippet: String,
    pub reason: String,
}

/// An extractor's result.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extracted {
    pub items: Vec<Item>,
    pub uninterpreted: Vec<Uninterpreted>,
}

/// Options an extractor may use; each one reads only its own.
#[derive(Debug, Clone, Default)]
pub struct ExtractorOptions {
    /// Repository name (ids and descriptions); defaults to the directory name.
    pub repo: String,
    /// File patterns to leave out.
    pub ignore: Vec<String>,
    /// `rotas-go`: routes (after the group prefixes) to leave out.
    pub ignore_routes: Vec<String>,
    /// `migracoes-sql`: files that count as migrations.
    pub files: Vec<String>,
    /// `topicos-kafka`: directories of the repositories that define topic constants.
    pub constants_dirs: Vec<PathBuf>,
    /// `topicos-kafka`: which constant names declare topics.
    pub constant_pattern: Option<String>,
}

/// Safe id part (kebab-case a-z, 0-9) from a route, table or topic; empty when nothing is left.
pub fn safe_id(text: &str) -> String {
    kg_core::text::slugify(text)
}

/// Files read during one extraction run, shared by the extractors.
#[derive(Default)]
pub struct Cache {
    go: HashMap<PathBuf, Arc<Scanned>>,
    sql: HashMap<PathBuf, Arc<Scanned>>,
    pub(super) constants: HashMap<(PathBuf, Vec<String>), Arc<super::kafka_topics::Constants>>,
}

/// Why a file could not be read.
#[derive(Debug)]
pub enum ReadProblem {
    TooBig(u64),
    Io(String),
}

impl ReadProblem {
    pub fn reason(&self) -> String {
        match self {
            ReadProblem::TooBig(size) => format!(
                "file of {size} bytes is over the {MAX_FILE_BYTES} byte limit and was not read"
            ),
            ReadProblem::Io(e) => format!("file could not be read: {e}"),
        }
    }
}

/// Reads a text file (capped, invalid UTF-8 replaced, line breaks normalized).
pub fn read_text(path: &Path) -> Result<String, ReadProblem> {
    let meta = std::fs::metadata(path).map_err(|e| ReadProblem::Io(e.to_string()))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(ReadProblem::TooBig(meta.len()));
    }
    let bytes = std::fs::read(path).map_err(|e| ReadProblem::Io(e.to_string()))?;
    Ok(lexicon::decode(&bytes))
}

fn has_any(text: &str, indicia: &[&str]) -> bool {
    indicia.iter().any(|i| text.contains(i))
}

impl Cache {
    /// The file scanned with the Go mask when it contains any of the `indicia` (`None` otherwise),
    /// reusing a previous scan of the same file.
    pub fn go(
        &mut self,
        path: &Path,
        indicia: &[&str],
    ) -> Result<Option<Arc<Scanned>>, ReadProblem> {
        if let Some(scanned) = self.go.get(path) {
            return Ok(has_any(&scanned.text, indicia).then(|| scanned.clone()));
        }
        let text = read_text(path)?;
        if !has_any(&text, indicia) {
            return Ok(None);
        }
        let scanned = Arc::new(Scanned::go(text));
        self.go.insert(path.to_path_buf(), scanned.clone());
        Ok(Some(scanned))
    }

    pub fn sql(&mut self, path: &Path) -> Result<Arc<Scanned>, ReadProblem> {
        if let Some(scanned) = self.sql.get(path) {
            return Ok(scanned.clone());
        }
        let scanned = Arc::new(Scanned::sql(read_text(path)?));
        self.sql.insert(path.to_path_buf(), scanned.clone());
        Ok(scanned)
    }
}
