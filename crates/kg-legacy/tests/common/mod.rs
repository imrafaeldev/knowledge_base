//! Shared helpers for the round-trip tests: copying data directories, comparing an exported
//! project with its original, and opening throw-away stores.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kg_store::Store;
use serde_json::Value;

/// Files that Python (or this crate) creates only transiently and that the importer leaves out on
/// purpose. Everything else, hidden or binary, must come back byte for byte.
pub fn is_excluded(relative: &str) -> bool {
    kg_legacy::is_transient(Path::new(relative))
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .to_path_buf()
}

pub fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/full")
}

/// Recursive copy that keeps hidden files and (relative) symlinks as they are.
pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(fs::read_link(entry.path()).unwrap(), &target).unwrap();
        } else if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Every regular file under `dir`, as `/`-separated relative paths (symlinks are not followed).
pub fn list_files(dir: &Path) -> BTreeMap<String, PathBuf> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            let path = entry.path();
            if kind.is_dir() {
                walk(base, &path, out);
            } else if kind.is_file() {
                let relative = path
                    .strip_prefix(base)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(relative, path);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

pub async fn open_store(dir: &Path) -> Arc<dyn Store> {
    kg_store::open(
        &format!("sqlite:{}", dir.join("kg.db").display()),
        Default::default(),
    )
    .await
    .unwrap()
}

fn json_lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn describe(value: &Value) -> String {
    let text = value.to_string();
    if text.len() > 160 {
        let mut end = 160;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &text[..end])
    } else {
        text
    }
}

/// Structural differences between two JSON values; object key order does not matter.
pub fn json_diff(path: &str, left: &Value, right: &Value, out: &mut Vec<String>) {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                match b.get(key) {
                    Some(other) => json_diff(&format!("{path}.{key}"), value, other, out),
                    None => out.push(format!("{path}.{key}: missing in export")),
                }
            }
            for key in b.keys().filter(|key| !a.contains_key(*key)) {
                out.push(format!("{path}.{key}: extra in export"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: length {} != {}", a.len(), b.len()));
            }
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                json_diff(&format!("{path}[{index}]"), x, y, out);
            }
        }
        _ if left == right => {}
        _ => out.push(format!("{path}: {} != {}", describe(left), describe(right))),
    }
}

/// Compares an original legacy directory with its export. Returns one line per difference.
///
/// - `graph.json`, `schema.json`: equal as JSON (key order ignored, nothing else).
/// - `sessoes.jsonl` and `diario/*.jsonl`: same file set, same lines in the same order, each
///   line equal as JSON.
/// - every other file: identical bytes.
pub fn compare_dirs(original: &Path, exported: &Path) -> Vec<String> {
    let mut diffs = Vec::new();
    let before = list_files(original);
    let after = list_files(exported);
    for (relative, path) in &before {
        if is_excluded(relative) {
            if after.contains_key(relative) {
                diffs.push(format!("{relative}: transient file exported"));
            }
            continue;
        }
        let Some(other) = after.get(relative) else {
            diffs.push(format!("{relative}: not exported"));
            continue;
        };
        let semantic_json = matches!(relative.as_str(), "graph.json" | "schema.json");
        let semantic_lines = relative == "sessoes.jsonl"
            || (relative.starts_with("diario/") && relative.ends_with(".jsonl"));
        if semantic_json {
            let a: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            let b: Value = serde_json::from_slice(&fs::read(other).unwrap()).unwrap();
            json_diff(relative, &a, &b, &mut diffs);
        } else if semantic_lines {
            let (a, b) = (json_lines(path), json_lines(other));
            if a.len() != b.len() {
                diffs.push(format!("{relative}: {} lines != {}", a.len(), b.len()));
            }
            for (index, (x, y)) in a.iter().zip(&b).enumerate() {
                json_diff(&format!("{relative}:{}", index + 1), x, y, &mut diffs);
            }
        } else if fs::read(path).unwrap() != fs::read(other).unwrap() {
            diffs.push(format!("{relative}: bytes differ"));
        }
    }
    for relative in after.keys().filter(|r| !before.contains_key(*r)) {
        diffs.push(format!("{relative}: extra file in export"));
    }
    diffs
}

/// Groups differences by shape (indices, ids and values stripped) so a systematic defect shows up
/// as one line with a count instead of thousands.
pub fn summarize(diffs: &[String]) -> Vec<String> {
    let mut groups: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for diff in diffs {
        let (location, rest) = diff.split_once(": ").unwrap_or((diff, ""));
        let mut shape = String::new();
        let mut in_index = false;
        for c in location.chars() {
            match c {
                '[' => {
                    in_index = true;
                    shape.push_str("[*]");
                }
                ']' => in_index = false,
                _ if in_index => {}
                _ => shape.push(c),
            }
        }
        // `file:12.field` -> `file:N.field`, and per-item file names collapse to their kind
        let shape = shape
            .split('/')
            .map(|part| {
                if part.chars().filter(char::is_ascii_digit).count() > 0 && part.contains(':') {
                    let (file, tail) = part.split_once(':').unwrap();
                    let tail = tail.trim_start_matches(|c: char| c.is_ascii_digit());
                    format!("{file}:N{tail}")
                } else {
                    part.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        // task ids are free text: `graph.json.tarefas.<id>.field` -> `graph.json.tarefas.*.field`
        let shape = match shape.split_once(".tarefas.") {
            Some((head, tail)) => format!(
                "{head}.tarefas.*.{}",
                tail.rsplit_once('.')
                    .map(|(_, field)| field)
                    .unwrap_or(tail)
            ),
            None => shape,
        };
        let entry = groups
            .entry(format!(
                "{shape} :: {}",
                rest.split(':').next().unwrap_or("")
            ))
            .or_insert((0, diff.clone()));
        entry.0 += 1;
    }
    groups
        .into_iter()
        .map(|(shape, (count, example))| format!("{count:6} x {shape}\n         e.g. {example}"))
        .collect()
}
