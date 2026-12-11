//! Economical reads: pure post-processing of what a read returned (sections of a canvas, field
//! projection, compact form, truncation, etag and page cursors). Nothing here touches the store.

use kg_core::KgError;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{Kg, Result};

/// Keys a section read keeps from the canvas besides the requested sections.
const SECTION_KEEP: [&str; 6] = ["id", "titulo", "revisao", "estado", "fontes", "nos"];

/// Only the sections asked for, in the order of the document (a canvas read by section).
///
/// A missing section is an error that lists the canvas sections. `apoioSuspeito`, when present
/// and non-empty, is kept (it is computed on read and says which cited nodes are under suspicion).
pub fn select_sections(canvas: &Value, wanted: &[String]) -> Result<Value, KgError> {
    let sections: Vec<&Value> = canvas
        .get("secoes")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter(|s| s.is_object()).collect())
        .unwrap_or_default();
    let existing: Vec<&str> = sections
        .iter()
        .filter_map(|s| s.get("id").and_then(Value::as_str))
        .collect();
    let missing: Vec<&str> = wanted
        .iter()
        .map(String::as_str)
        .filter(|id| !existing.contains(id))
        .collect();
    if !missing.is_empty() {
        return Err(KgError::not_found(format!(
            "section not found: {} (canvas sections: {})",
            missing.join(", "),
            if existing.is_empty() {
                "none".to_string()
            } else {
                existing.join(", ")
            }
        ))
        .at("section"));
    }
    let mut out = Map::new();
    for key in SECTION_KEEP {
        if let Some(v) = canvas.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    if let Some(v) = canvas.get("apoioSuspeito")
        && v.as_array().is_some_and(|a| !a.is_empty())
    {
        out.insert("apoioSuspeito".into(), v.clone());
    }
    let picked: Vec<Value> = sections
        .into_iter()
        .filter(|s| {
            s.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| wanted.iter().any(|w| w == id))
        })
        .cloned()
        .collect();
    out.insert("secoes".into(), Value::Array(picked));
    Ok(Value::Object(out))
}


/// Fields a read adds on top of what is stored: they never enter the etag.
const DERIVED: [&str; 14] = [
    "etag",
    "relations",
    "aliasesSuggested",
    "domainSuggested",
    "possibleDuplicates",
    "canvases",
    "natureza",
    "statusEfetivo",
    "vencido",
    "dominioSugerido",
    "possiveisDuplicatas",
    "relacoes",
    "redirecionaPara",
    "apoioSuspeito",
];

/// How much of an item a read returns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Full,
    /// No history or impressions; the cycle shrinks to status, level and last validation.
    Compact,
}

/// The options every economical read shares (`fields`, `format`, `maxChars`, `ifNoneMatch`,
/// `limit`, `cursor`). Absent options leave the answer exactly as it was.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    pub fields: Vec<String>,
    pub format: Format,
    pub max_chars: Option<usize>,
    pub if_none_match: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

impl ReadOptions {
    /// Reads the options out of tool arguments; a wrong type is an error naming the argument.
    pub fn from_args(args: &Value) -> Result<Self> {
        let text = |key: &str| -> Result<Option<String>> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.clone())),
                Some(_) => Err(KgError::invalid(format!("'{key}' must be text")).at(key)),
            }
        };
        let count = |key: &str| -> Result<Option<usize>> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => v
                    .as_u64()
                    .map(|n| Some(n as usize))
                    .ok_or_else(|| KgError::invalid(format!("'{key}' must be a positive integer")).at(key)),
            }
        };
        let fields = match args.get("fields") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| KgError::invalid("'fields' must be a list of names").at("fields"))
                })
                .collect::<Result<_>>()?,
            Some(_) => return Err(KgError::invalid("'fields' must be a list of names").at("fields")),
        };
        let format = match text("format")?.as_deref() {
            None | Some("full") => Format::Full,
            Some("compact") => Format::Compact,
            Some(other) => {
                return Err(KgError::invalid(format!("unknown format: {other:?} (full, compact)")).at("format"));
            }
        };
        Ok(Self {
            fields,
            format,
            max_chars: count("maxChars")?.filter(|n| *n > 0),
            if_none_match: text("ifNoneMatch")?,
            limit: count("limit")?.filter(|n| *n > 0),
            cursor: text("cursor")?,
        })
    }

    /// True when the read must come back untouched (no shaping option at all).
    pub fn is_plain(&self) -> bool {
        self.fields.is_empty() && self.format == Format::Full && self.max_chars.is_none()
    }

    /// True when the answer is paged.
    pub fn is_paged(&self) -> bool {
        self.limit.is_some() || self.cursor.is_some()
    }
}

fn canonical(value: &Value) -> String {
    // `Value` keeps its keys sorted (no `preserve_order`), so the dump is stable
    serde_json::to_string(value).unwrap_or_default()
}

/// SHA-256 (12 hex) of the stored content of an item, without what a read computes; a canvas
/// carries its revision in the content.
pub fn etag(item: &Value) -> String {
    let mut base = item.clone();
    if let Some(object) = base.as_object_mut() {
        for key in DERIVED {
            object.remove(key);
        }
    }
    let digest = Sha256::digest(canonical(&base).as_bytes());
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// The compact form: no `history`, `impressions` (and the canvas `historico`, `impressoes`); the
/// cycle becomes `{status, level, validatedAt}`.
pub fn compact(item: &Value) -> Value {
    let mut out = item.clone();
    let Some(object) = out.as_object_mut() else {
        return out;
    };
    if let Some(cycle) = item.get("cycle").filter(|c| c.is_object()) {
        let status = serde_json::from_value::<kg_core::Cycle>(cycle.clone())
            .map(|c| kg_core::lifecycle::effective_status(&c, kg_core::time::now()).as_str().to_string())
            .unwrap_or_else(|_| cycle["status"].as_str().unwrap_or_default().to_string());
        object.insert(
            "cycle".into(),
            json!({"status": status, "level": cycle["level"], "validatedAt": cycle["validatedAt"]}),
        );
    }
    for key in ["history", "impressions", "historico", "impressoes"] {
        object.remove(key);
    }
    out
}

/// Only the top-level `fields` asked for, plus `id` and `etag`; the ones the item lacks come back
/// in the second value.
pub fn project(item: &Value, fields: &[String]) -> (Value, Vec<String>) {
    if fields.is_empty() {
        return (item.clone(), Vec::new());
    }
    let Some(object) = item.as_object() else {
        return (item.clone(), Vec::new());
    };
    let ignored: Vec<String> = fields.iter().filter(|f| !object.contains_key(*f)).cloned().collect();
    let mut out = Map::new();
    for key in ["id", "etag"] {
        if let Some(v) = object.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    for field in fields {
        if let Some(v) = object.get(field) {
            out.insert(field.clone(), v.clone());
        }
    }
    (Value::Object(out), ignored)
}

fn cut(text: &str, max: usize) -> Option<(String, usize)> {
    let size = text.chars().count();
    (size > max).then(|| (text.chars().take(max).collect(), size))
}

fn cut_blocks(blocks: &mut Value, max: usize) {
    for block in blocks.as_array_mut().into_iter().flatten() {
        let Some(object) = block.as_object_mut() else {
            continue;
        };
        if let Some((short, size)) = object.get("texto").and_then(Value::as_str).and_then(|t| cut(t, max)) {
            object.insert("texto".into(), Value::String(short));
            object.insert(
                "truncated".into(),
                json!({"texto": {"truncated": true, "originalSize": size}}),
            );
        }
    }
}

/// Cuts `details` (or `detalhes`) and the block texts of a canvas (top level and sections) above
/// `max` characters, marking each cut with `truncated` and `originalSize`.
pub fn truncate(item: &Value, max: Option<usize>) -> Value {
    let mut out = item.clone();
    let (Some(max), Some(object)) = (max, out.as_object_mut()) else {
        return out;
    };
    let mut cuts = Map::new();
    for key in ["details", "detalhes"] {
        if let Some((short, size)) = object.get(key).and_then(Value::as_str).and_then(|t| cut(t, max)) {
            object.insert(key.into(), Value::String(short));
            cuts.insert(key.into(), json!({"truncated": true, "originalSize": size}));
        }
    }
    if let Some(blocks) = object.get_mut("blocos") {
        cut_blocks(blocks, max);
    }
    for section in object.get_mut("secoes").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(blocks) = section.get_mut("blocos") {
            cut_blocks(blocks, max);
        }
    }
    if !cuts.is_empty() {
        object.insert("truncated".into(), Value::Object(cuts));
    }
    out
}

fn shape(item: &Value, options: &ReadOptions) -> Value {
    let mut out = if options.format == Format::Compact { compact(item) } else { item.clone() };
    if !options.fields.is_empty() {
        let (projected, ignored) = project(&out, &options.fields);
        out = projected;
        if !ignored.is_empty() {
            out["ignoredFields"] = json!(ignored);
        }
    }
    truncate(&out, options.max_chars)
}

/// The read of one item (node, edge, canvas): always with its `etag`; with `ifNoneMatch` equal to
/// it, only `{unchanged: true, etag[, revision]}`; then `format`, `fields` and `maxChars`.
pub fn apply_item(item: &Value, options: &ReadOptions) -> Value {
    let tag = etag(item);
    if options.if_none_match.as_deref() == Some(tag.as_str()) {
        let mut out = json!({"unchanged": true, "etag": tag});
        if let Some(revision) = item.get("revisao").or_else(|| item.get("revision")) {
            out["revision"] = revision.clone();
        }
        return out;
    }
    let mut stored = item.clone();
    if let Some(object) = stored.as_object_mut() {
        object.insert("etag".into(), Value::String(tag));
    }
    shape(&stored, options)
}

/// The read of a list: `fields`, `format` and `maxChars` per item.
pub fn apply_items(items: &[Value], options: &ReadOptions) -> Vec<Value> {
    if options.is_plain() {
        return items.to_vec();
    }
    items.iter().map(|item| shape(item, options)).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    (text.len() % 2 == 0).then_some(())?;
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

fn encode_cursor(position: usize, revision: i64) -> String {
    hex(json!({"position": position, "revision": revision}).to_string().as_bytes())
}

/// Where a read paged by `cursor` resumes (0 without one). A cursor issued before a write of the
/// project is refused: the order it counted on may be gone.
pub fn cursor_position(options: &ReadOptions, revision: i64) -> Result<usize> {
    let Some(cursor) = options.cursor.as_deref() else {
        return Ok(0);
    };
    let invalid = || {
        KgError::new("CURSOR_INVALID", "unreadable cursor")
            .at("cursor")
            .hint("repeat the read without 'cursor'")
    };
    let raw = unhex(cursor).ok_or_else(invalid)?;
    let data: Value = serde_json::from_slice(&raw).map_err(|_| invalid())?;
    if data["revision"].as_i64() != Some(revision) {
        return Err(KgError::new("CURSOR_STALE", "the project changed after this cursor was issued")
            .at("cursor")
            .hint("repeat the read without 'cursor' to start over from the current revision"));
    }
    Ok(data["position"].as_u64().unwrap_or(0) as usize)
}

/// A page of a list and what is needed to continue it.
#[derive(Debug, Clone)]
pub struct Page {
    pub items: Vec<Value>,
    pub next_cursor: Option<String>,
    pub total: usize,
}

impl Page {
    /// `{items, total[, nextCursor]}`.
    pub fn into_value(self) -> Value {
        let mut out = json!({"items": self.items, "total": self.total});
        if let Some(cursor) = self.next_cursor {
            out["nextCursor"] = json!(cursor);
        }
        out
    }
}

/// The page of `items` the read asks for, shaped per item. `position` is [`cursor_position`];
/// `windowed` is the total of the whole list when `items` is only its first `position + limit`
/// entries (a search stops at its own limit).
pub fn page(items: Vec<Value>, options: &ReadOptions, revision: i64, position: usize, windowed: Option<usize>) -> Page {
    let total = windowed.unwrap_or(items.len());
    let rest: Vec<Value> = items.into_iter().skip(position).collect();
    let (slice, next) = match options.limit {
        Some(limit) => {
            let next = (position + limit < total).then(|| encode_cursor(position + limit, revision));
            (rest.into_iter().take(limit).collect::<Vec<_>>(), next)
        }
        None => (rest, None),
    };
    Page { items: apply_items(&slice, options), next_cursor: next, total }
}

/// A whole list read: untouched when no option asks otherwise, a page envelope when it is paged.
pub fn read_list(items: Vec<Value>, options: &ReadOptions, revision: i64) -> Result<Value> {
    if !options.is_paged() {
        return Ok(Value::Array(apply_items(&items, options)));
    }
    let position = cursor_position(options, revision)?;
    Ok(page(items, options, revision, position, None).into_value())
}

/// A neighborhood read (`{center, nodes, edges}`): `fields`, `format` and `maxChars` per node; paged
/// by nodes, keeping only the edges between the center and the nodes of the page.
pub fn read_neighborhood(hood: Value, options: &ReadOptions, revision: i64) -> Result<Value> {
    let mut out = hood;
    let nodes: Vec<Value> = out["nodes"].take().as_array().cloned().unwrap_or_default();
    let (nodes, extra) = if options.is_paged() {
        let position = cursor_position(options, revision)?;
        let page = page(nodes, options, revision, position, None);
        let kept: Vec<String> = page
            .items
            .iter()
            .filter_map(|n| n["id"].as_str().map(str::to_string))
            .collect();
        let center = out["center"]["id"].as_str().unwrap_or_default().to_string();
        let edges: Vec<Value> = out["edges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| {
                [&e["from"], &e["to"]]
                    .iter()
                    .all(|end| end.as_str().is_some_and(|id| id == center || kept.iter().any(|k| k == id)))
            })
            .cloned()
            .collect();
        out["edges"] = Value::Array(edges);
        let mut extra = Map::new();
        extra.insert("total".into(), json!(page.total));
        if let Some(cursor) = page.next_cursor {
            extra.insert("nextCursor".into(), json!(cursor));
        }
        (page.items, extra)
    } else {
        (apply_items(&nodes, options), Map::new())
    };
    out["nodes"] = Value::Array(nodes);
    out["center"] = apply_items(&[out["center"].clone()], options).remove(0);
    for (k, v) in extra {
        out[k] = v;
    }
    Ok(out)
}

impl Kg {
    /// The revision of the project: what a page cursor is tied to. Reading never changes it.
    pub async fn revision(&self, project: &str) -> Result<i64> {
        Ok(self.project(project).await?.revision)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn canvas() -> Value {
        json!({"id": "c", "titulo": "T", "revisao": 3, "estado": "atual", "blocos": [{"id": "x"}],
               "secoes": [{"id": "riscos", "blocos": []}, {"id": "fluxo", "blocos": []}]})
    }

    #[test]
    fn sections_come_in_document_order_without_top_level_blocks() {
        let r = select_sections(&canvas(), &["fluxo".into(), "riscos".into()]).unwrap();
        assert_eq!(r["secoes"][0]["id"], "riscos");
        assert_eq!(r["secoes"][1]["id"], "fluxo");
        assert!(r.get("blocos").is_none());
        assert_eq!(r["revisao"], 3);
    }

    #[test]
    fn missing_section_lists_the_existing_ones() {
        let e = select_sections(&canvas(), &["nope".into()]).unwrap_err();
        assert!(e.message.contains("section not found: nope"), "{e:?}");
        assert!(e.message.contains("riscos, fluxo"), "{e:?}");
    }
}
