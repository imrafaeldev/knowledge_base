//! What the graph knows about a file or directory, with the current state of each cited source.

use std::path::{Path, PathBuf};

use kg_core::lifecycle::effective_status;
use kg_core::sources::{self, SourceState};
use kg_core::{KgError, Source, Status, time};
use serde_json::{Value, json};

use crate::{Kg, Result};

/// Sources checked against the disk in one answer.
const MAX_SOURCES: usize = 20;

/// Where a requested path points: an absolute file or directory, or a path inside a repository.
enum Target {
    Absolute(PathBuf),
    Relative { repo: Option<String>, path: PathBuf },
}

fn state_name(state: &SourceState) -> &'static str {
    match state {
        SourceState::Ok => "ok",
        SourceState::Moved(_) => "moved",
        SourceState::Changed => "changed",
        SourceState::Removed => "removed",
        SourceState::Unavailable | SourceState::NotLocal => "unavailable",
    }
}

fn priority(source: &Source, lines: Option<[u32; 2]>) -> u8 {
    match (lines, source.lines) {
        (None, _) => 0,
        (Some(_), None) => 1,
        (Some(wanted), Some(cited)) if cited[0] <= wanted[1] && wanted[0] <= cited[1] => 0,
        _ => 2,
    }
}

impl Kg {
    /// Nodes, edges and canvases that cite `path` (a file or a directory), best match first, each
    /// with the current state of the sources that match (`ok`, `moved` with `currentLines`,
    /// `changed`, `removed`, `unavailable`); `confirm` marks the ones whose source changed or is
    /// gone. `path` is absolute or `repo/path` or relative to the project root; `lines`
    /// (`40-80`) puts the citations that touch those lines first. Read only: nothing is saved.
    pub async fn about_file_report(
        &self,
        project: &str,
        repo: Option<&str>,
        path: &str,
        lines: Option<&str>,
    ) -> Result<Value> {
        let text = path.replace('\\', "/");
        let text = text.trim();
        if text.is_empty() {
            return Err(KgError::invalid("give the path of the file or directory").at("path"));
        }
        let lines = sources::parse_optional_lines(lines).map_err(|e| e.at("lines"))?;
        let root = self.root(project).await?;
        let (graph, _) = self.evidence_graph(project).await?;
        let canvases = self.canvases(project).await?;

        let mut items: Vec<(&'static str, String, String, String, Vec<Source>, Value)> = Vec::new();
        let now = time::now();
        for n in &graph.nodes {
            let status = effective_status(&n.cycle, now);
            if status != Status::Obsolete {
                let extra = json!({"type": n.kind, "summary": n.summary});
                items.push(("node", n.id.clone(), n.title.clone(), status.as_str().into(), n.sources.clone(), extra));
            }
        }
        for e in &graph.edges {
            let status = effective_status(&e.cycle, now);
            if status != Status::Obsolete {
                items.push(("edge", e.id.clone(), e.description.clone(), status.as_str().into(), e.sources.clone(), json!({})));
            }
        }
        for (_, doc) in &canvases {
            if doc["estado"] == "obsoleto" {
                continue;
            }
            let cited: Vec<Source> = doc["fontes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| sources::from_legacy(s).ok())
                .collect();
            items.push((
                "canvas",
                doc["id"].as_str().unwrap_or_default().into(),
                doc["titulo"].as_str().unwrap_or_default().into(),
                doc["estado"].as_str().unwrap_or_default().into(),
                cited,
                json!({}),
            ));
        }

        let repos = {
            let mut all = std::collections::BTreeSet::new();
            for (_, _, _, _, srcs, _) in &items {
                all.extend(sources::repos(srcs));
            }
            all
        };
        let target = if Path::new(text).is_absolute() {
            Target::Absolute(Path::new(text).canonicalize().unwrap_or_else(|_| PathBuf::from(text)))
        } else {
            let relative = Path::new(text.trim_matches('/'));
            if relative.components().any(|c| c.as_os_str() == "..") {
                return Err(KgError::invalid("the path cannot leave the workspace").at("path"));
            }
            let first = relative.components().next().map(|c| c.as_os_str().to_string_lossy().to_string());
            match (repo, first) {
                (Some(r), _) => Target::Relative {
                    repo: Some(r.to_string()),
                    path: relative.strip_prefix(r).unwrap_or(relative).to_path_buf(),
                },
                (None, Some(first)) if repos.contains(&first) => Target::Relative {
                    repo: Some(first.clone()),
                    path: relative.strip_prefix(&first).unwrap_or(relative).to_path_buf(),
                },
                _ => Target::Relative { repo: None, path: relative.to_path_buf() },
            }
        };
        let matches = |s: &Source| -> bool {
            if !s.is_local() || s.path.is_none() {
                return false;
            }
            match &target {
                Target::Absolute(abs) => sources::resolve(&root, s)
                    .canonicalize()
                    .is_ok_and(|p| p.starts_with(abs)),
                Target::Relative { repo, path } => {
                    if repo.is_some() && s.repo != *repo {
                        return false;
                    }
                    let cited = Path::new(s.path.as_deref().unwrap_or_default());
                    path.as_os_str().is_empty() || path == Path::new(".") || cited.starts_with(path)
                }
            }
        };

        let mut candidates: Vec<(u8, &str, &str, Vec<&Source>, usize)> = Vec::new();
        for (index, (nature, id, _, _, srcs, _)) in items.iter().enumerate() {
            let hits: Vec<&Source> = srcs.iter().filter(|s| matches(s)).collect();
            if let Some(best) = hits.iter().map(|s| priority(s, lines)).min() {
                candidates.push((best, nature, id, hits, index));
            }
        }
        candidates.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));

        let mut results = Vec::new();
        let mut checked = 0;
        for (_, nature, id, hits, index) in candidates {
            if checked >= MAX_SOURCES {
                break;
            }
            let (_, _, title, status, _, extra) = &items[index];
            let mut shown = Vec::new();
            let mut current_lines = Vec::new();
            let mut confirm = false;
            for source in hits {
                if checked >= MAX_SOURCES {
                    break;
                }
                let state = sources::verify(&root, source);
                let mut entry = json!(source);
                entry["state"] = json!(state_name(&state));
                if let SourceState::Moved(lines) = state {
                    entry["currentLines"] = json!(lines);
                    current_lines.push(json!(lines));
                }
                confirm |= matches!(state, SourceState::Changed | SourceState::Removed);
                shown.push(entry);
                checked += 1;
            }
            let mut result = json!({"id": id, "nature": nature, "title": title, "status": status, "sources": shown});
            if let Some(object) = extra.as_object() {
                for (k, v) in object {
                    result[k] = v.clone();
                }
            }
            if !current_lines.is_empty() {
                result["currentLines"] = Value::Array(current_lines);
            }
            if confirm {
                result["confirm"] = json!(true);
            }
            results.push(result);
        }
        Ok(json!({
            "path": path,
            "lines": lines,
            "results": results,
            "noKnowledge": results.is_empty(),
        }))
    }
}
