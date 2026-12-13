//! Safe previews of sources already recorded on graph items and canvases.

use std::path::{Component, Path, PathBuf};

use kg_core::{Edge, KgError, Source, canvas_markdown, sources, sources::SourceState};
use serde_json::{Value, json};

use crate::{Kg, Result};

const CONTEXT: u32 = 5;
const MAX_LINES: usize = 200;
const MAX_BYTES: usize = 64 * 1024;
const MASK: &str = "••••";

impl Kg {
    /// Preview one recorded source. The caller supplies only an item id and its source index, never a path.
    pub async fn source_preview(&self, project: &str, item: &str, index: usize) -> Result<Value> {
        if item.is_empty() {
            return Err(KgError::invalid("informe 'item' e o índice da fonte").at("item"));
        }
        let root = self.root(project).await?;
        let id_map = self.id_map(project).await?;
        let current = id_map.get(item).map(String::as_str).unwrap_or(item);
        let node = self.store().get_node(project, current).await.map_err(crate::store_error)?;
        let edge = if node.is_none() {
            let direct = self.store().get_edge(project, item).await.map_err(crate::store_error)?;
            if direct.is_some() {
                direct
            } else {
                let parts: Vec<_> = item.split('|').collect();
                if parts.len() == 3 {
                    let from = id_map.get(parts[0]).map(String::as_str).unwrap_or(parts[0]);
                    let to = id_map.get(parts[2]).map(String::as_str).unwrap_or(parts[2]);
                    let edges = self.store().edges_between(project, from, to).await.map_err(crate::store_error)?;
                    find_edge(&edges, item, &id_map).cloned()
                } else {
                    None
                }
            }
        } else {
            None
        };
        let canvas = if node.is_none() && edge.is_none() {
            let doc = if !item.contains('/') && !item.starts_with('.') {
                self.store().get_document(project, crate::extra::CANVAS_KIND, &crate::extra::canvas_path(item))
                    .await.map_err(crate::store_error)?
            } else {
                None
            };
            let direct = doc.and_then(|doc| serde_json::from_str::<Value>(&doc.body).ok())
                .filter(|doc| doc.get("id").and_then(Value::as_str).unwrap_or(item) == item);
            match direct {
                Some(doc) => Some(doc),
                None => self.canvases(project).await?.into_iter()
                    .find(|(canvas, _)| canvas.id == item).map(|(_, doc)| doc),
            }
        } else {
            None
        };
        let (nature, source) = if let Some(node) = node {
            ("node", source_at(&node.sources, item, index)?)
        } else if let Some(edge) = edge {
            ("edge", source_at(&edge.sources, item, index)?)
        } else if let Some(doc) = canvas {
            let raw = doc["fontes"]
                .as_array()
                .ok_or_else(|| KgError::not_found(format!("item not found: {item}")))?;
            let value = raw.get(index).ok_or_else(|| {
                KgError::invalid(format!("item {item:?} has {} sources; no source at index {index}", raw.len()))
                    .at("index")
            })?;
            let source = if value.get("kind").is_some() {
                serde_json::from_value::<Source>(value.clone())
                    .map_err(|e| KgError::invalid(format!("invalid canvas source: {e}")))?
            } else {
                sources::from_legacy(value)?
            };
            ("canvas", source)
        } else {
            return Err(KgError::not_found(format!("item not found: {item}")).at("item"));
        };

        let mut safe_path = None;
        let state = if source.is_local() {
            if source
                .path
                .as_deref()
                .into_iter()
                .chain(source.repo.as_deref())
                .any(|path| {
                    Path::new(path)
                        .components()
                        .any(|part| part == Component::ParentDir)
                })
            {
                return Err(
                    KgError::new("SOURCE_FORBIDDEN", "source path contains '..'").at("source")
                );
            }
            let path = sources::resolve(&root, &source);
            let canonical_root = root.canonicalize().map_err(|_| {
                KgError::new("SOURCE_FORBIDDEN", "source root is unavailable").at("source")
            })?;
            let target = canonicalize_or_missing(&path).map_err(|_| {
                KgError::new("SOURCE_FORBIDDEN", "source path cannot be safely resolved").at("source")
            })?;
            let in_workspace = target.starts_with(&canonical_root);
            let in_tool_root = sources::tool_root()
                .and_then(|path| path.canonicalize().ok())
                .is_some_and(|tool_root| target.starts_with(tool_root));
            if !in_workspace && !in_tool_root {
                return Err(KgError::new("SOURCE_FORBIDDEN", "source path leaves the project root")
                    .at("source"));
            }
            safe_path = Some(target);
            sources::verify(&canonical_root, &source)
        } else {
            SourceState::NotLocal
        };

        let serialized_source = serde_json::to_value(&source)
            .map_err(|e| KgError::invalid(format!("invalid source: {e}")))?;
        let mut result = json!({
            "item": item,
            "nature": nature,
            "index": index,
            "source": redact_value(serialized_source),
            "state": state_name(&state)
        });
        if source.is_local()
            && let Some(url) = remote_url(&sources::repo_dir(&root, &source), &source)
        {
            result["remote"] = json!(url);
        }
        match state {
            SourceState::Moved(lines) => {
                result["currentLines"] = json!(lines);
                add_excerpt(&mut result, safe_path.as_deref(), Some(lines))
            }
            SourceState::NotLocal | SourceState::Removed | SourceState::Unavailable => Ok(result),
            _ => add_excerpt(&mut result, safe_path.as_deref(), source.lines),
        }
    }
}

fn source_at(sources: &[Source], item: &str, index: usize) -> Result<Source> {
    sources.get(index).cloned().ok_or_else(|| {
        KgError::invalid(format!(
            "item {item:?} has {} sources; no source at index {index}",
            sources.len()
        ))
        .at("index")
    })
}

fn find_edge<'a>(
    edges: &'a [Edge],
    item: &str,
    ids: &std::collections::HashMap<String, String>,
) -> Option<&'a Edge> {
    if let Some(edge) = edges.iter().find(|edge| edge.id == item) {
        return Some(edge);
    }
    let mut parts = item.split('|');
    let (Some(from), Some(kind), Some(to)) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if parts.next().is_some() {
        return None;
    }
    let from = ids.get(from).map(String::as_str).unwrap_or(from);
    let to = ids.get(to).map(String::as_str).unwrap_or(to);
    edges.iter().find(|edge| {
        edge.from == from
            && edge.to == to
            && (edge.kind == kind || canvas_markdown::legacy_relation_name(&edge.kind) == kind)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WriteMeta;
    use kg_core::ops::{NewEdge, NewNode};

    #[tokio::test]
    async fn preview_resolves_nodes_legacy_edges_and_canvas_ids() {
        let store = kg_store::open("sqlite::memory:", Default::default()).await.unwrap();
        let kg = Kg::new(store.clone());
        kg.create_project("p", None, None).await.unwrap();
        let meta = WriteMeta { by: Some("test".into()), ..Default::default() };
        let source: Source = serde_json::from_value(json!({"kind":"conversation", "reference":"evidence"})).unwrap();
        let mut nodes = Vec::new();
        for title in ["Alpha", "Beta"] {
            nodes.push(kg.add_node("p", NewNode {
                kind: "concept".into(), title: title.into(), summary: format!("{title} summary"),
                sources: vec![source.clone()], ..Default::default()
            }, &meta).await.unwrap());
        }
        let edge = kg.link("p", NewEdge {
            from: nodes[0].id.clone(), to: nodes[1].id.clone(), kind: "depends-on".into(),
            description: "Alpha depends on beta".into(), sources: vec![source], ..Default::default()
        }, &meta).await.unwrap().edge;
        store.put_document("p", "legacy", "id-map", "application/json",
            &json!({"conceito:antigo": nodes[0].id}).to_string()).await.unwrap();
        let node = kg.source_preview("p", "conceito:antigo", 0).await.unwrap();
        assert_eq!(node["nature"], "node");
        assert_eq!(node["state"], "not-local");
        let legacy_edge = format!("conceito:antigo|depende-de|{}", nodes[1].id);
        assert_eq!(kg.source_preview("p", &edge.id, 0).await.unwrap()["nature"], "edge");
        assert_eq!(kg.source_preview("p", &legacy_edge, 0).await.unwrap()["nature"], "edge");
        assert!(kg.source_preview("p", &nodes[0].id, 2).await.is_err());
        store.put_document("p", "legacy/canvas", "canvas/file.json", "application/json",
            &json!({"id":"different", "fontes":[{"tipo":"conversa","referencia":"evidence"}]}).to_string()).await.unwrap();
        assert_eq!(kg.source_preview("p", "different", 0).await.unwrap()["nature"], "canvas");
        assert!(kg.source_preview("p", "file", 0).await.is_err());
        store.put_document("p", "legacy/canvas", "canvas/.revisoes/old/1.json", "application/json",
            &json!({"fontes":[{"tipo":"conversa","referencia":"private history"}]}).to_string()).await.unwrap();
        assert!(kg.source_preview("p", ".revisoes/old/1", 0).await.is_err());
    }
}

fn canonicalize_or_missing(path: &Path) -> std::io::Result<PathBuf> {
    if let Ok(path) = path.canonicalize() {
        return Ok(path);
    }
    let mut parent = path.to_path_buf();
    let mut tail = Vec::new();
    while !parent.exists() {
        let Some(name) = parent.file_name() else {
            return Err(std::io::ErrorKind::NotFound.into());
        };
        tail.push(name.to_os_string());
        if !parent.pop() {
            return Err(std::io::ErrorKind::NotFound.into());
        }
    }
    let mut resolved = parent.canonicalize()?;
    for part in tail.iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

fn state_name(state: &SourceState) -> &'static str {
    match state {
        SourceState::Ok => "matches",
        SourceState::Moved(_) => "moved",
        SourceState::Changed => "changed",
        SourceState::Removed => "removed",
        SourceState::Unavailable => "unavailable",
        SourceState::NotLocal => "not-local",
    }
}

fn add_excerpt(
    result: &mut Value,
    safe_path: Option<&Path>,
    current_lines: Option<[u32; 2]>,
) -> Result<Value> {
    let resolved = safe_path.ok_or_else(|| {
        KgError::new("SOURCE_FORBIDDEN", "source path is outside the project root").at("source")
    })?;
    let bytes = std::fs::read(resolved)
        .map_err(|e| KgError::invalid(format!("source cannot be read: {e}")).at("source"))?;
    let contents = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = contents.lines().collect();
    let start = current_lines
        .map(|lines| lines[0].saturating_sub(CONTEXT).max(1))
        .unwrap_or(1);
    let mut end = current_lines
        .map(|lines| lines[1].saturating_add(CONTEXT))
        .unwrap_or(all.len() as u32)
        .min(all.len() as u32);
    if end.saturating_sub(start).saturating_add(1) as usize > MAX_LINES {
        end = start + MAX_LINES as u32 - 1;
    }
    let selected = if start <= end {
        &all[(start - 1) as usize..end as usize]
    } else {
        &[]
    };
    let env_block = kg_core::secrets::detect(&selected.join("\n"))
        == Some("conteúdo semelhante a arquivo .env");
    let mut excerpt = Vec::new();
    let mut total = 0;
    for (offset, line) in selected.iter().enumerate() {
        let redacted = if kg_core::secrets::detect(line).is_some() {
            MASK.to_string()
        } else if env_block {
            redact_env_line(line)
        } else {
            (*line).to_string()
        };
        let remaining = MAX_BYTES.saturating_sub(total);
        let text = truncate_bytes(&redacted, remaining);
        total += text.len();
        excerpt.push(json!({"line": start as usize + offset, "text": text}));
        if total >= MAX_BYTES || text.len() < redacted.len() {
            break;
        }
    }
    result["excerpt"] = json!(excerpt);
    let editor = std::env::var("KG_EDITOR").unwrap_or_else(|_| "vscode".into()).to_ascii_lowercase();
    if !["vscode", "cursor", "idea", "nenhum"].contains(&editor.as_str()) {
        return Err(KgError::invalid(format!(
            "unknown KG_EDITOR: {editor:?} (use vscode | cursor | idea | nenhum)"
        ))
        .at("editor"));
    }
    if editor != "nenhum" {
        let line = current_lines.map(|lines| lines[0]).unwrap_or(1);
        let absolute = encode_path(&resolved.display().to_string());
        result["editor"] = json!(match editor.as_str() {
            "idea" => format!("idea://open?file={absolute}&line={line}"),
            _ => format!("{editor}://file/{absolute}:{line}"),
        });
    }
    Ok(result.clone())
}

fn redact_value(value: Value) -> Value {
    match value {
        Value::String(text) if kg_core::secrets::detect(&text).is_some() => {
            Value::String(MASK.to_string())
        }
        Value::Array(values) => Value::Array(values.into_iter().map(redact_value).collect()),
        Value::Object(values) => Value::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, redact_value(value)))
                .collect(),
        ),
        other => other,
    }
}

fn redact_env_line(line: &str) -> String {
    let trimmed = line.trim_start();
    let assignment = trimmed.strip_prefix("export ").unwrap_or(trimmed);
    let Some((name, _)) = assignment.split_once('=') else {
        return line.to_string();
    };
    if name.is_empty()
        || !name.as_bytes()[0].is_ascii_uppercase()
        || name.len() < 3
        || !name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return line.to_string();
    }
    let prefix_len = line.len() - assignment.len() + name.len() + 1;
    format!("{}{}", &line[..prefix_len], MASK)
}

fn truncate_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn encode_path(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn remote_url(directory: &Path, source: &Source) -> Option<String> {
    if !directory.join(".git").exists() {
        return None;
    }
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let remote = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let (host, path) = ["github.com", "gitlab.com"]
        .into_iter()
        .find_map(|host| {
            remote
                .strip_prefix(&format!("git@{host}:"))
                .or_else(|| remote.strip_prefix(&format!("https://{host}/")))
                .map(|path| (host, path))
        })?;
    let path = path.strip_suffix(".git").unwrap_or(path);
    if path.split('/').count() != 2
        || path.is_empty()
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
    {
        return None;
    }
    let commit = source.commit.clone().or_else(|| sources::git_head(directory))?;
    let route = if host == "gitlab.com" { "/-/blob/" } else { "/blob/" };
    let anchor = source
        .lines
        .map(|[from, to]| format!("#L{from}-L{to}"))
        .unwrap_or_default();
    let source_path = source.path.as_deref()?;
    if source_path.split('/').any(|part| part == "..") {
        return None;
    }
    Some(format!(
        "https://{host}/{path}{route}{commit}/{}{anchor}",
        encode_path(source_path)
    ))
}
