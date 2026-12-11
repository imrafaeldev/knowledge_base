//! Traceable sources: path resolution, file/block hashing, git state and verification.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::model::{Source, SourceKind};
use crate::time::Timestamp;
use crate::{KgError, Result};

/// Parses `N` or `N-M` into an inclusive 1-based range.
pub fn parse_lines(text: &str) -> Result<[u32; 2]> {
    let bad = || KgError::invalid(format!("invalid lines: {text:?} (use N or N-M)"));
    static DECIMAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{Nd}$").unwrap());
    let number = |s: &str| {
        if s.is_empty() {
            return None;
        }
        s.chars().try_fold(0u32, |value, c| {
            let digit = if c.is_ascii_digit() {
                c as u32 - '0' as u32
            } else if DECIMAL.is_match(c.encode_utf8(&mut [0; 4])) {
                // Unicode decimal digits occur in runs of ten ordered from zero.
                let mut first = c as u32;
                while let Some(previous) = first.checked_sub(1).and_then(char::from_u32) {
                    if !DECIMAL.is_match(previous.encode_utf8(&mut [0; 4])) {
                        break;
                    }
                    first -= 1;
                }
                (c as u32 - first) % 10
            } else {
                return None;
            };
            value.checked_mul(10)?.checked_add(digit)
        })
    };
    let (a, b) = match text.trim().split_once('-') {
        Some((a, b)) => (a, b),
        None => (text.trim(), text.trim()),
    };
    let start = number(a).ok_or_else(bad)?;
    let end = number(b).ok_or_else(bad)?;
    if start < 1 || end < start {
        return Err(bad());
    }
    Ok([start, end])
}

/// Parses an optional range; a missing or empty value means no range.
pub fn parse_optional_lines(text: Option<&str>) -> Result<Option<[u32; 2]>> {
    match text {
        None | Some("") => Ok(None),
        Some(text) => parse_lines(text).map(Some),
    }
}

/// Short CLI notation: `code:<repo>:<path>[:N-M]`, `doc:<path-or-url>[:N-M]`,
/// `research:<url-or-ref>`, `conversation:<ref>` (the legacy `codigo`, `pesquisa` and `conversa` are accepted).
pub fn parse_short(text: &str) -> Result<Source> {
    let (kind, rest) = text.split_once(':').unwrap_or((text, ""));
    let kind = match kind {
        "codigo" => "code",
        "pesquisa" => "research",
        "conversa" => "conversation",
        k => k,
    };
    let mut s = Source {
        kind: SourceKind::Code,
        repo: None,
        path: None,
        lines: None,
        url: None,
        reference: None,
        hash: None,
        commit: None,
        uncommitted: false,
        at: None,
    };
    let is_url = rest.starts_with("http://") || rest.starts_with("https://");
    static LINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(?:-\d+)?$").unwrap());
    let is_lines = |p: &str| LINES.is_match(p);
    match kind {
        _ if rest.is_empty() => {}
        "code" => {
            let mut parts: Vec<&str> = rest.split(':').collect();
            if parts.len() < 2 {
                return Err(KgError::invalid(
                    "code source needs code:<repo>:<path>[:lines]",
                ));
            }
            if parts.len() >= 3 && is_lines(parts[parts.len() - 1]) {
                s.lines = Some(parse_lines(parts.pop().unwrap())?);
            }
            s.repo = Some(parts[0].to_string());
            s.path = Some(parts[1..].join(":"));
            return Ok(s);
        }
        "doc" => {
            s.kind = SourceKind::Doc;
            if is_url {
                s.url = Some(rest.into());
            } else if let Some((p, l)) = rest
                .rsplit_once(':')
                .filter(|(p, l)| !p.is_empty() && is_lines(l))
            {
                s.path = Some(p.into());
                s.lines = Some(parse_lines(l)?);
            } else {
                s.path = Some(rest.into());
            }
            return Ok(s);
        }
        "research" => {
            s.kind = SourceKind::Research;
            if is_url {
                s.url = Some(rest.into())
            } else {
                s.reference = Some(rest.into())
            }
            return Ok(s);
        }
        "conversation" => {
            s.kind = SourceKind::Conversation;
            s.reference = Some(rest.into());
            return Ok(s);
        }
        _ => {}
    }
    Err(KgError::invalid(format!(
        "invalid source: {text:?} (kinds: code, doc, research, conversation)"
    )))
}

/// Directory of the repository a source lives in.
pub fn repo_dir(root: &Path, s: &Source) -> PathBuf {
    match s.repo.as_deref() {
        _ if s.kind == SourceKind::Doc => root.to_path_buf(),
        None | Some("workspace") => root.to_path_buf(),
        Some(repo) => {
            let legacy = root.join("enginex-projects").join(repo);
            if legacy.is_dir() {
                legacy
            } else {
                root.join(repo)
            }
        }
    }
}

pub fn resolve(root: &Path, s: &Source) -> PathBuf {
    resolve_with_tool_root(root, s, tool_root().as_deref())
}

/// Repository containing the bundled kg sources, when it can be discovered.
pub fn tool_root() -> Option<PathBuf> {
    std::env::var_os("KG_TOOL_REPO")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()?
                .ancestors()
                .find(|dir| {
                    dir.join("scripts/kglib/fontes.py").is_file()
                        && dir.join("scripts/kg.py").is_file()
                })
                .map(Path::to_path_buf)
        })
}

fn resolve_with_tool_root(root: &Path, s: &Source, tool_root: Option<&Path>) -> PathBuf {
    let path = repo_dir(root, s).join(s.path.as_deref().unwrap_or(""));
    // Historical sources may have moved with the tool rather than the project.
    if !path.exists() && (s.kind == SourceKind::Doc || s.repo.as_deref() == Some("workspace")) {
        let rel = s.path.as_deref().unwrap_or("");
        let tool = rel.starts_with("scripts/kglib/")
            || rel.starts_with("knowledge/viewer/")
            || rel == "scripts/kg.py"
            || rel == "knowledge/schema.json";
        if let (true, Some(repo)) = (tool, tool_root) {
            return repo.join(rel);
        }
    }
    path
}

fn squash_line(l: &str) -> String {
    l.split(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn sha(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut out = String::with_capacity(7 + 64);
    out.push_str("sha256:");
    for b in d {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Hash of a block of lines with whitespace normalized (stable under re-indentation).
pub fn block_hash<S: AsRef<str>>(lines: &[S]) -> String {
    let joined = lines
        .iter()
        .map(|l| squash_line(l.as_ref()))
        .collect::<Vec<_>>()
        .join("\n");
    sha(joined.as_bytes())
}

fn read_lines(path: &Path) -> std::io::Result<Vec<String>> {
    static LINE_BREAK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\r\n|[\n\r\x0b\x0c\x1c-\x1e\x{85}\x{2028}\x{2029}]").unwrap()
    });
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = LINE_BREAK.split(&text).map(str::to_string).collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Ok(lines)
}

/// Whole-file hash, or block hash of an inclusive line range (`None` if past the end).
pub fn file_hash(path: &Path, lines: Option<[u32; 2]>) -> std::io::Result<Option<String>> {
    match lines {
        None => Ok(Some(sha(&std::fs::read(path)?))),
        Some([start, end]) => {
            let all = read_lines(path)?;
            if end as usize > all.len() {
                return Ok(None);
            }
            Ok(Some(block_hash(&all[start as usize - 1..end as usize])))
        }
    }
}

pub fn git_head(dir: &Path) -> Option<String> {
    if !dir.join(".git").exists() {
        return None;
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitState {
    Committed,
    Uncommitted,
    Ignored,
}

pub fn git_state(dir: &Path, file: &Path) -> GitState {
    if !dir.join(".git").exists() {
        return GitState::Committed;
    }
    let (Ok(d), Ok(f)) = (dir.canonicalize(), file.canonicalize()) else {
        return GitState::Committed;
    };
    let Ok(rel) = f.strip_prefix(&d) else {
        return GitState::Committed;
    };
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "status",
            "--porcelain",
            "--ignored",
            "--untracked-files=all",
            "--",
        ])
        .arg(rel)
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let s = String::from_utf8_lossy(&o.stdout);
            let s = s.trim();
            if s.is_empty() {
                GitState::Committed
            } else if s.starts_with("!!") {
                GitState::Ignored
            } else {
                GitState::Uncommitted
            }
        }
        _ => GitState::Committed,
    }
}

pub fn is_uncommitted(dir: &Path, file: &Path) -> bool {
    git_state(dir, file) == GitState::Uncommitted
}

pub fn repos(sources: &[Source]) -> BTreeSet<String> {
    sources
        .iter()
        .filter_map(|source| source.repo.as_deref())
        .filter(|repo| !repo.is_empty())
        .map(str::to_string)
        .collect()
}

/// Clears an uncommitted marker only when the source hash still matches.
pub fn confirm_commit(root: &Path, source: &mut Source) -> bool {
    if !source.uncommitted || verify(root, source) != SourceState::Ok {
        return false;
    }
    let dir = repo_dir(root, source);
    let path = resolve(root, source);
    match git_state(&dir, &path) {
        GitState::Uncommitted => false,
        GitState::Ignored => {
            source.uncommitted = false;
            false
        }
        GitState::Committed => {
            source.uncommitted = false;
            if let Some(commit) = git_head(&dir) {
                source.commit = Some(commit);
            }
            true
        }
    }
}

/// Non-persistent warnings for code sources that may not reach the repository.
pub fn source_warnings(sources: &[Source], root: Option<&Path>) -> Vec<String> {
    sources
        .iter()
        .filter_map(|source| {
            if source.uncommitted {
                Some(format!(
                    "source in uncommitted code: {} — the fact may rely on code that will not reach the repository; commit it and verify sources",
                    source.label()
                ))
            } else if let Some(root) = root
                && source.kind == SourceKind::Code
                && source.path.is_some()
                && git_state(&repo_dir(root, source), &resolve(root, source)) == GitState::Ignored
            {
                Some(format!(
                    "source ignored by git: {} — the file will not reach the repository; prefer citing versioned code",
                    source.label()
                ))
            } else {
                None
            }
        })
        .collect()
}

fn is_env_file(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    name == ".env"
        || (name.starts_with(".env.")
            && !matches!(name, ".env.example" | ".env.sample" | ".env.template"))
}

/// Validates a source and fills hash/commit/date: the canonical stored form.
pub fn normalize(root: &Path, src: &Source, now: Timestamp) -> Result<Source> {
    let mut s = src.clone();
    s.uncommitted = false;
    let empty = |o: &Option<String>| o.as_deref().is_none_or(str::is_empty);
    match s.kind {
        SourceKind::Code if empty(&s.repo) || empty(&s.path) => {
            return Err(KgError::invalid("code source needs 'repo' and 'path'"));
        }
        SourceKind::Doc if empty(&s.path) && empty(&s.url) => {
            return Err(KgError::invalid("doc source needs 'path' or 'url'"));
        }
        SourceKind::Research if empty(&s.url) && empty(&s.reference) => {
            return Err(KgError::invalid(
                "research source needs 'url' or 'reference'",
            ));
        }
        SourceKind::Conversation if empty(&s.reference) => {
            return Err(KgError::invalid("conversation source needs 'reference'"));
        }
        SourceKind::Research | SourceKind::Conversation => {
            s.at.get_or_insert(now);
            return Ok(s);
        }
        _ => {}
    }
    if !s.is_local() {
        return Ok(s);
    }
    let rel = s.path.clone().unwrap_or_default();
    if is_env_file(&rel) {
        return Err(KgError::invalid(format!(
            ".env files cannot be sources: {rel}"
        )));
    }
    let path = resolve(root, &s);
    let canon_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    match path.canonicalize() {
        Ok(p) if !p.starts_with(&canon_root) => {
            return Err(KgError::invalid(format!(
                "source outside the workspace: {}",
                path.display()
            )));
        }
        Ok(p) if p.is_file() => {}
        _ => {
            return Err(KgError::not_found(format!(
                "source not found: {}",
                path.display()
            )));
        }
    }
    let hash = file_hash(&path, s.lines)
        .map_err(|e| KgError::invalid(format!("cannot read {}: {e}", path.display())))?
        .ok_or_else(|| {
            KgError::invalid(format!(
                "lines {:?} past the end of {}",
                s.lines.unwrap(),
                path.display()
            ))
        })?;
    s.hash = Some(hash);
    let dir = repo_dir(root, &s);
    s.commit = git_head(&dir);
    if s.kind == SourceKind::Code && is_uncommitted(&dir, &path) {
        s.uncommitted = true;
    }
    Ok(s)
}

/// Adds sources without duplicates; a repeated source replaces the previous one (new hash).
pub fn merge(existing: &[Source], new: &[Source]) -> Vec<Source> {
    let mut out = existing.to_vec();
    for n in new {
        match out.iter().position(|o| o.key() == n.key()) {
            Some(i) => out[i] = n.clone(),
            None => out.push(n.clone()),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceState {
    Ok,
    /// The hashed block is still there, at other lines.
    Moved([u32; 2]),
    Changed,
    Removed,
    Unavailable,
    NotLocal,
}

/// Compares a stored source with the disk.
pub fn verify(root: &Path, s: &Source) -> SourceState {
    if !s.is_local() {
        return SourceState::NotLocal;
    }
    if s.kind == SourceKind::Code
        && s.repo.as_deref() != Some("workspace")
        && !repo_dir(root, s).is_dir()
    {
        return SourceState::Unavailable;
    }
    let path = resolve(root, s);
    if !path.is_file() {
        return SourceState::Removed;
    }
    let current = file_hash(&path, s.lines).ok().flatten();
    if current.is_some() && current == s.hash {
        return SourceState::Ok;
    }
    let Some([start, end]) = s.lines else {
        return SourceState::Changed;
    };
    let Ok(all) = read_lines(&path) else {
        return SourceState::Changed;
    };
    let size = (end - start + 1) as usize;
    if all.len() >= size {
        for i in 0..=all.len() - size {
            if Some(block_hash(&all[i..i + size])) == s.hash {
                return SourceState::Moved([i as u32 + 1, (i + size) as u32]);
            }
        }
    }
    SourceState::Changed
}

// ------------------------------------------------------------------ legacy shape ({tipo, repo, caminho, linhas, ...})

/// A source in the legacy stored shape (or short notation), keeping hash and commit.
pub fn from_legacy(v: &serde_json::Value) -> Result<Source> {
    use serde_json::Value;
    if let Some(s) = v.as_str() {
        return parse_short(s);
    }
    let o = v
        .as_object()
        .ok_or_else(|| KgError::invalid("invalid source"))?;
    let kind = match o.get("tipo").and_then(Value::as_str).unwrap_or_default() {
        "codigo" | "code" => SourceKind::Code,
        "doc" => SourceKind::Doc,
        "pesquisa" | "research" => SourceKind::Research,
        "conversa" | "conversation" => SourceKind::Conversation,
        other => return Err(KgError::invalid(format!("invalid source kind: {other:?}"))),
    };
    let lines = match o.get("linhas") {
        Some(Value::Array(a)) if !a.is_empty() => {
            let n = |x: &Value| x.as_u64().unwrap_or(0) as u32;
            Some([n(&a[0]), n(&a[a.len() - 1])])
        }
        Some(Value::String(s)) => parse_optional_lines(Some(s))?,
        _ => None,
    };
    let s = |k: &str| {
        o.get(k)
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
    };
    Ok(Source {
        kind,
        repo: s("repo"),
        path: o.get("caminho").and_then(Value::as_str).map(str::to_string),
        lines,
        url: s("url"),
        reference: s("referencia"),
        hash: s("hash"),
        commit: s("commit"),
        uncommitted: o
            .get("naoCommitado")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        at: s("em").and_then(|t| crate::time::parse(&t).ok()),
    })
}

/// The legacy stored shape of a source.
pub fn to_legacy(s: &Source) -> serde_json::Value {
    use serde_json::{Map, Value, json};
    let kind = match s.kind {
        SourceKind::Code => "codigo",
        SourceKind::Doc => "doc",
        SourceKind::Research => "pesquisa",
        SourceKind::Conversation => "conversa",
    };
    let mut o = Map::new();
    o.insert("tipo".into(), json!(kind));
    let mut put = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            o.insert(k.into(), v);
        }
    };
    put("repo", s.repo.clone().map(Value::from));
    put("caminho", s.path.clone().map(Value::from));
    put("linhas", s.lines.map(|l| json!(l)));
    put("url", s.url.clone().map(Value::from));
    put("referencia", s.reference.clone().map(Value::from));
    put("hash", s.hash.clone().map(Value::from));
    put("commit", s.commit.clone().map(Value::from));
    put("naoCommitado", s.uncommitted.then_some(json!(true)));
    put("em", s.at.map(|t| json!(crate::time::format(t))));
    Value::Object(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=KG tests",
                "-c",
                "user.email=kg-tests@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn short_notation() {
        let s = parse_short("code:workspace:src/a.rs:3-5").unwrap();
        assert_eq!(
            (s.repo.as_deref(), s.path.as_deref(), s.lines),
            (Some("workspace"), Some("src/a.rs"), Some([3, 5]))
        );
        let d = parse_short("doc:README.md:7").unwrap();
        assert_eq!(
            (d.path.as_deref(), d.lines),
            (Some("README.md"), Some([7, 7]))
        );
        assert_eq!(
            parse_short("doc:https://x.y/z").unwrap().url.as_deref(),
            Some("https://x.y/z")
        );
        assert_eq!(
            parse_short("conversation:abc").unwrap().kind,
            SourceKind::Conversation
        );
        assert!(parse_short("bogus:1").is_err());
        assert!(parse_lines("5-3").is_err());
    }

    #[test]
    fn source_keys_and_merge_match_python_on_the_same_fixture() {
        use serde_json::{Value, json};

        let fixture = json!({
            "existing": [
                {"tipo":"codigo", "repo":"workspace", "caminho":"a.rs", "linhas":[1,3], "hash":"old"},
                {"tipo":"codigo", "repo":"workspace", "caminho":"a.rs", "linhas":[1,3], "hash":"duplicate"},
                {"tipo":"doc", "url":"https://example.test/doc", "hash":"doc-old"},
                {"tipo":"conversa", "referencia":"session-1"}
            ],
            "new": [
                {"tipo":"codigo", "repo":"workspace", "caminho":"a.rs", "linhas":[1,3], "hash":"new", "commit":"abc"},
                {"tipo":"codigo", "repo":"workspace", "caminho":"a.rs", "linhas":[4,6], "hash":"other-range"},
                {"tipo":"codigo", "repo":"other", "caminho":"a.rs", "linhas":[1,3], "hash":"other-repo"},
                {"tipo":"doc", "url":"https://example.test/doc", "hash":"doc-new"},
                {"tipo":"pesquisa", "referencia":"session-1"},
                {"tipo":"codigo", "repo":"workspace", "caminho":"a.rs", "linhas":[1,3], "hash":"latest"}
            ]
        });
        let script = r#"
import json, sys
from kglib import fontes
f = json.loads(sys.argv[1])
print(json.dumps({"keys": [fontes.chave(s) for s in f["existing"] + f["new"]],
                  "merged": fontes.mesclar(f["existing"], f["new"])}))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: Value = serde_json::from_slice(&output.stdout).unwrap();
        let parse = |name: &str| -> Vec<Source> {
            fixture[name]
                .as_array()
                .unwrap()
                .iter()
                .map(|source| from_legacy(source).unwrap())
                .collect()
        };
        let existing = parse("existing");
        let new = parse("new");
        let keys: Vec<_> = existing
            .iter()
            .chain(&new)
            .map(|source| {
                let (kind, repo, path, lines, url, reference) = source.key();
                let kind = match kind {
                    SourceKind::Code => "codigo",
                    SourceKind::Doc => "doc",
                    SourceKind::Research => "pesquisa",
                    SourceKind::Conversation => "conversa",
                };
                json!([kind, repo, path, lines, url, reference])
            })
            .collect();
        let merged: Vec<_> = merge(&existing, &new).iter().map(to_legacy).collect();
        assert_eq!(json!({"keys":keys,"merged":merged}), python);
        assert_eq!(merged[0]["hash"], "latest");
        assert_eq!(merged[1]["hash"], "duplicate");
    }

    #[test]
    fn local_source_classification_matches_python_for_string_paths() {
        use serde_json::{Value, json};
        let cases = json!([
            {"id":"code-path","source":{"tipo":"codigo","repo":"workspace","caminho":"src/a.rs"}},
            {"id":"code-missing","source":{"tipo":"codigo"}},
            {"id":"doc-path","source":{"tipo":"doc","caminho":"README.md"}},
            {"id":"doc-empty","source":{"tipo":"doc","caminho":""}},
            {"id":"doc-null","source":{"tipo":"doc","caminho":null}},
            {"id":"doc-url","source":{"tipo":"doc","url":"https://example.test"}},
            {"id":"doc-both","source":{"tipo":"doc","caminho":"README.md","url":"https://example.test"}},
            {"id":"doc-missing","source":{"tipo":"doc"}},
            {"id":"research","source":{"tipo":"pesquisa","referencia":"study"}},
            {"id":"conversation","source":{"tipo":"conversa","referencia":"session"}}
        ]);
        let script = r#"
import json, sys
from kglib import fontes
print(json.dumps([fontes.eh_local(c["source"]) for c in json.loads(sys.argv[1])]))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(cases.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, python) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
        {
            let source = from_legacy(&case["source"]).unwrap();
            if case["id"] == "doc-null" {
                assert_eq!(*python, json!(true));
                assert!(!source.is_local());
            } else {
                assert_eq!(json!(source.is_local()), *python, "case: {}", case["id"]);
            }
        }
        let invalid = from_legacy(&json!({"tipo":"doc","caminho":""})).unwrap();
        assert!(
            normalize(Path::new("."), &invalid, crate::time::now()).is_err(),
            "preserving the field must not allow an empty document path"
        );
    }

    #[test]
    fn source_labels_match_python_and_expose_empty_legacy_repo() {
        use serde_json::{Value, json};
        let cases = json!([
            {"id":"code","source":{"tipo":"codigo","repo":"app","caminho":"src/a.rs"}},
            {"id":"workspace","source":{"tipo":"codigo","repo":"workspace","caminho":"a.rs"}},
            {"id":"missing-repo","source":{"tipo":"doc","caminho":"README.md"}},
            {"id":"missing-path","source":{"tipo":"pesquisa","referencia":"paper"}},
            {"id":"empty-path","source":{"tipo":"doc","caminho":""}},
            {"id":"empty-repo","source":{"tipo":"codigo","repo":"","caminho":"a.rs"}}
        ]);
        let script = r#"
import json, sys
from kglib import fontes
print(json.dumps([fontes.rotulo(c["source"]) for c in json.loads(sys.argv[1])]))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(cases.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, expected) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(python.as_array().unwrap())
        {
            let source = from_legacy(&case["source"]).unwrap();
            if case["id"] == "empty-repo" {
                assert_eq!(*expected, json!(":a.rs"));
                assert_eq!(source.label(), "workspace:a.rs");
                assert!(normalize(Path::new("."), &source, crate::time::now()).is_err());
            } else {
                assert_eq!(json!(source.label()), *expected, "case: {}", case["id"]);
            }
        }
    }

    #[test]
    fn repository_directory_matches_python_on_shared_layout() {
        use serde_json::{Value, json};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("enginex-projects/legacy")).unwrap();
        std::fs::create_dir_all(dir.path().join("legacy")).unwrap();
        std::fs::create_dir_all(dir.path().join("standalone")).unwrap();
        let cases = json!([
            {"id":"workspace", "source":{"tipo":"codigo","repo":"workspace","caminho":"x"}},
            {"id":"no-repo", "source":{"tipo":"codigo","caminho":"x"}},
            {"id":"legacy-first", "source":{"tipo":"codigo","repo":"legacy","caminho":"x"}},
            {"id":"root-layout", "source":{"tipo":"codigo","repo":"standalone","caminho":"x"}},
            {"id":"missing", "source":{"tipo":"codigo","repo":"missing","caminho":"x"}},
            {"id":"document-ignores-repo", "source":{"tipo":"doc","repo":"legacy","caminho":"x"}}
        ]);
        let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
f = json.loads(sys.argv[1])
root = Path(f["root"])
print(json.dumps([{"dir": str(fontes.dir_repo(root, c["source"])),
                   "path": str(fontes.resolver(root, c["source"]))} for c in f["cases"]]))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(json!({"root":dir.path(),"cases":cases}).to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, expected) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(python.as_array().unwrap())
        {
            let source = from_legacy(&case["source"]).unwrap();
            assert_eq!(
                repo_dir(dir.path(), &source).to_str().unwrap(),
                expected["dir"].as_str().unwrap(),
                "case: {}",
                case["id"]
            );
            assert_eq!(
                resolve(dir.path(), &source).to_str().unwrap(),
                expected["path"].as_str().unwrap(),
                "case: {}",
                case["id"]
            );
        }
    }

    #[test]
    fn historical_source_resolution_matches_python_with_configured_tool_root() {
        use serde_json::{Value, json};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("scripts/kglib")).unwrap();
        std::fs::write(dir.path().join("scripts/kglib/existing.py"), "fixture").unwrap();
        let cases = json!([
            {"id":"workspace-module","source":{"tipo":"codigo","repo":"workspace","caminho":"scripts/kglib/modelo.py"}},
            {"id":"doc-viewer","source":{"tipo":"doc","caminho":"knowledge/viewer/index.html"}},
            {"id":"doc-script","source":{"tipo":"doc","caminho":"scripts/kg.py"}},
            {"id":"doc-schema","source":{"tipo":"doc","caminho":"knowledge/schema.json"}},
            {"id":"existing-local","source":{"tipo":"codigo","repo":"workspace","caminho":"scripts/kglib/existing.py"}},
            {"id":"no-repo","source":{"tipo":"codigo","caminho":"scripts/kglib/modelo.py"}},
            {"id":"other-repo","source":{"tipo":"codigo","repo":"other","caminho":"scripts/kglib/modelo.py"}},
            {"id":"ordinary","source":{"tipo":"doc","caminho":"unrelated/file.py"}}
        ]);
        let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
f = json.loads(sys.argv[1])
print(json.dumps([str(fontes.resolver(Path(f["root"]), c["source"])) for c in f["cases"]]))
"#;
        let tool_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(json!({"root":dir.path(),"cases":cases}).to_string())
            .env("PYTHONPATH", tool_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, expected) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(python.as_array().unwrap())
        {
            let source = from_legacy(&case["source"]).unwrap();
            assert_eq!(
                resolve_with_tool_root(dir.path(), &source, Some(tool_root))
                    .to_str()
                    .unwrap(),
                expected.as_str().unwrap(),
                "case: {}",
                case["id"]
            );
        }
        let source = from_legacy(&cases[0]["source"]).unwrap();
        assert_eq!(
            resolve_with_tool_root(dir.path(), &source, None),
            dir.path().join("scripts/kglib/modelo.py")
        );
    }

    #[test]
    fn historical_fallback_auto_discovers_tool_root() {
        use serde_json::{Value, json};

        // `cp` in a child process: were the copy written here, a test forking meanwhile would
        // inherit the write descriptor and running the copy would fail with ETXTBSY
        fn copy_executable(from: &Path, to: &Path) {
            let status = Command::new("cp").arg(from).arg(to).status().unwrap();
            assert!(status.success());
        }

        if let Some(root) = std::env::var_os("KG_TEST_FALLBACK_ROOT") {
            let source = parse_short("codigo:workspace:scripts/kglib/modelo.py").unwrap();
            println!(
                "FALLBACK_RESULT={}",
                resolve(Path::new(&root), &source).display()
            );
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("tool");
        let project = dir.path().join("project");
        std::fs::create_dir_all(tool.join("scripts/kglib")).unwrap();
        std::fs::create_dir_all(tool.join("target/debug")).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(tool.join("scripts/kglib/fontes.py"), "").unwrap();
        std::fs::write(tool.join("scripts/kg.py"), "").unwrap();
        let binary = tool.join("target/debug/kg-test");
        copy_executable(std::env::current_exe().unwrap().as_ref(), binary.as_ref());
        let rust = Command::new(&binary)
            .args([
                "--exact",
                "sources::tests::historical_fallback_auto_discovers_tool_root",
                "--nocapture",
            ])
            .env("KG_TEST_FALLBACK_ROOT", &project)
            .env_remove("KG_TOOL_REPO")
            .output()
            .unwrap();
        assert!(
            rust.status.success(),
            "{}",
            String::from_utf8_lossy(&rust.stderr)
        );
        let rust_stdout = String::from_utf8(rust.stdout).unwrap();
        let actual = rust_stdout
            .lines()
            .find_map(|line| line.strip_prefix("FALLBACK_RESULT="))
            .unwrap();

        let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
f = json.loads(sys.argv[1])
fontes.__file__ = str(Path(f["tool"]) / "scripts/kglib/fontes.py")
source = {"tipo":"codigo","repo":"workspace","caminho":"scripts/kglib/modelo.py"}
print(json.dumps(str(fontes.resolver(Path(f["project"]), source))))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let python = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(json!({"tool":tool,"project":project}).to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            python.status.success(),
            "{}",
            String::from_utf8_lossy(&python.stderr)
        );
        let expected: Value = serde_json::from_slice(&python.stdout).unwrap();
        assert_eq!(actual, expected.as_str().unwrap());

        let override_root = dir.path().join("override");
        let run_child = |binary: &Path, explicit: Option<&Path>| {
            let mut cmd = Command::new(binary);
            cmd.args([
                "--exact",
                "sources::tests::historical_fallback_auto_discovers_tool_root",
                "--nocapture",
            ])
            .env("KG_TEST_FALLBACK_ROOT", &project)
            .env_remove("KG_TOOL_REPO");
            if let Some(path) = explicit {
                cmd.env("KG_TOOL_REPO", path);
            }
            let output = cmd.output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .find_map(|line| line.strip_prefix("FALLBACK_RESULT=").map(str::to_owned))
                .unwrap()
        };
        assert_eq!(
            run_child(&binary, Some(&override_root)),
            override_root
                .join("scripts/kglib/modelo.py")
                .to_str()
                .unwrap()
        );
        let standalone = dir.path().join("standalone");
        std::fs::create_dir_all(&standalone).unwrap();
        let standalone_binary = standalone.join("kg-test");
        copy_executable(binary.as_ref(), standalone_binary.as_ref());
        assert_eq!(
            run_child(&standalone_binary, None),
            project.join("scripts/kglib/modelo.py").to_str().unwrap()
        );
        std::fs::create_dir_all(project.join("scripts/kglib")).unwrap();
        std::fs::write(project.join("scripts/kglib/modelo.py"), "local").unwrap();
        assert_eq!(
            run_child(&binary, None),
            project.join("scripts/kglib/modelo.py").to_str().unwrap()
        );
    }

    #[test]
    fn short_notation_matches_python_after_line_normalization() {
        use serde_json::{Value, json};
        let cases = json!([
            "codigo:workspace:src/main.rs:1-4",
            "codigo:workspace:src/main.rs:١٢-١٥",
            "codigo:workspace:a:b:2",
            "codigo:workspace:file:1--2",
            "doc:README.md:１２-１５",
            "doc:README.md:1--2",
            "doc:https://example.com/a:12",
            "pesquisa:https://example.com/a",
            "pesquisa:paper:123",
            "conversa:session:1",
            "codigo:workspace",
            "doc:",
            "outro:a"
        ]);
        let script = r#"
import json, sys
from kglib import fontes
out = []
for text in json.loads(sys.argv[1]):
    try:
        source = fontes.parse_fonte_texto(text)
        if "linhas" in source:
            source["linhas"] = fontes.parse_linhas(source["linhas"])
        out.append({"value": source})
    except Exception:
        out.append({"error": True})
print(json.dumps(out))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(cases.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, python) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
        {
            let input = case.as_str().unwrap();
            let actual = match parse_short(input) {
                Ok(source) => json!({"value": to_legacy(&source)}),
                Err(_) => json!({"error": true}),
            };
            assert_eq!(actual, *python, "source: {input:?}");
        }
    }

    #[test]
    fn line_ranges_match_python_for_nonempty_ascii_strings() {
        use serde_json::{Value, json};

        let cases = json!([
            "1",
            "4-9",
            " 007-009 ",
            "1-1",
            "0",
            "5-3",
            "-1",
            "+1",
            "1-+2",
            "1-",
            "1--2",
            "1-2-3",
            "1 -2",
            "1.0",
            "abc",
            " "
        ]);
        let script = r#"
import json, sys
from kglib import fontes
out = []
for value in json.loads(sys.argv[1]):
    try:
        out.append({"value": fontes.parse_linhas(value)})
    except Exception:
        out.append({"error": True})
print(json.dumps(out))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(cases.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, python) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
        {
            let input = case.as_str().unwrap();
            let actual = match parse_lines(input) {
                Ok(lines) => json!({"value": lines}),
                Err(_) => json!({"error": true}),
            };
            assert_eq!(actual, *python, "range: {input:?}");
        }
    }

    #[test]
    fn optional_and_unicode_line_ranges_match_python_with_u32_limit() {
        use serde_json::{Value, json};
        let cases = json!([
            null,
            "",
            " ",
            "١٢-١٥",
            "１２-１５",
            "𝟙𝟚-𝟙𝟝",
            "१२-١٥",
            "٠",
            "1-٢",
            "²",
            "4294967295",
            "4294967296",
            "١-٤٢٩٤٩٦٧٢٩٦"
        ]);
        let script = r#"
import json, sys
from kglib import fontes
out = []
for value in json.loads(sys.argv[1]):
    try:
        out.append({"value": fontes.parse_linhas(value)})
    except Exception:
        out.append({"error": True})
print(json.dumps(out))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(cases.to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, python) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
        {
            let actual = match parse_optional_lines(case.as_str()) {
                Ok(lines) => json!({"value": lines}),
                Err(_) => json!({"error": true}),
            };
            if python["value"].as_array().is_some_and(|range| {
                range
                    .iter()
                    .any(|n| n.as_u64().is_some_and(|n| n > u32::MAX.into()))
            }) {
                assert_eq!(actual, json!({"error": true}), "range: {case}");
            } else {
                assert_eq!(actual, *python, "range: {case}");
            }
        }
        assert_eq!(
            from_legacy(&json!({"tipo":"doc", "caminho":"a", "linhas":""}))
                .unwrap()
                .lines,
            None
        );
    }

    #[test]
    fn hashing_and_moves() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.txt");
        std::fs::write(&f, "one\n  two  three\nfour\n").unwrap();
        let src = parse_short("doc:a.txt:2-3").unwrap();
        let now = crate::time::now();
        let n = normalize(dir.path(), &src, now).unwrap();
        assert!(n.hash.as_deref().unwrap().starts_with("sha256:"));
        assert_eq!(verify(dir.path(), &n), SourceState::Ok);
        std::fs::write(&f, "zero\none\ntwo three\nfour\n").unwrap();
        assert_eq!(verify(dir.path(), &n), SourceState::Moved([3, 4]));
        std::fs::write(&f, "different\n").unwrap();
        assert_eq!(verify(dir.path(), &n), SourceState::Changed);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(verify(dir.path(), &n), SourceState::Removed);
        assert!(normalize(dir.path(), &parse_short("doc:.env").unwrap(), now).is_err());
    }

    #[test]
    fn verification_matches_python_and_exposes_missing_hash_difference() {
        use serde_json::{Value, json};
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("source.txt"), "intro\none\ntwo\nend\n").unwrap();
        let block = block_hash(&["one", "two"]);
        let whole = file_hash(&dir.path().join("source.txt"), None)
            .unwrap()
            .unwrap();
        let cases = json!([
            {"id":"nonlocal","source":{"tipo":"pesquisa","referencia":"x"}},
            {"id":"unavailable","source":{"tipo":"codigo","repo":"missing-repo","caminho":"x"}},
            {"id":"removed","source":{"tipo":"doc","caminho":"missing.txt"}},
            {"id":"whole-ok","source":{"tipo":"doc","caminho":"source.txt","hash":whole}},
            {"id":"whole-changed","source":{"tipo":"doc","caminho":"source.txt","hash":"different"}},
            {"id":"block-ok","source":{"tipo":"doc","caminho":"source.txt","linhas":[2,3],"hash":block}},
            {"id":"block-moved","source":{"tipo":"doc","caminho":"source.txt","linhas":[1,2],"hash":block}},
            {"id":"block-changed","source":{"tipo":"doc","caminho":"source.txt","linhas":[2,3],"hash":"different"}},
            {"id":"block-out-of-range","source":{"tipo":"doc","caminho":"source.txt","linhas":[8,9],"hash":block}},
            {"id":"missing-hash-out-of-range","source":{"tipo":"doc","caminho":"source.txt","linhas":[8,9]}}
        ]);
        let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
f = json.loads(sys.argv[1])
print(json.dumps([{"id": c["id"], "result": fontes.verificar(Path(f["root"]), c["source"])} for c in f["cases"]]))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(json!({"root":dir.path(),"cases":cases}).to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let python: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, expected) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(python.as_array().unwrap())
        {
            let source = from_legacy(&case["source"]).unwrap();
            let actual = match verify(dir.path(), &source) {
                SourceState::Ok => json!(["ok", null]),
                SourceState::Moved(lines) => json!(["movida", lines]),
                SourceState::Changed => json!(["alterada", null]),
                SourceState::Removed => json!(["removida", null]),
                SourceState::Unavailable => json!(["indisponivel", null]),
                SourceState::NotLocal => json!(["nao-local", null]),
            };
            if case["id"] == "missing-hash-out-of-range" {
                assert_eq!(expected["result"], json!(["ok", null]));
                assert_eq!(actual, json!(["alterada", null]));
            } else {
                assert_eq!(actual, expected["result"], "case: {}", case["id"]);
            }
        }
    }

    #[test]
    fn source_hashes_match_python_on_shared_files() {
        use serde_json::{Value, json};
        let dir = tempfile::tempdir().unwrap();
        let files: &[(&str, &[u8])] = &[
            ("unix", b"  one  \n two\tthree\n"),
            ("windows", b"one\r\ntwo\r\n"),
            ("carriage", b"one\rtwo\rthree"),
            ("unicode", "one\u{2028}two\u{85}three".as_bytes()),
            ("control-space", b"one\x1ftwo\n"),
            ("bad-utf8", b"one\xff\ntwo\n"),
            ("empty", b""),
        ];
        for (name, bytes) in files {
            std::fs::write(dir.path().join(name), bytes).unwrap();
        }
        let cases = json!([
            {"file":"unix","lines":null},
            {"file":"unix","lines":[1,2]},
            {"file":"unix","lines":[2,3]},
            {"file":"windows","lines":[1,2]},
            {"file":"carriage","lines":[2,3]},
            {"file":"unicode","lines":[1,2]},
            {"file":"control-space","lines":[1,1]},
            {"file":"bad-utf8","lines":[1,2]},
            {"file":"empty","lines":null},
            {"file":"empty","lines":[1,1]}
        ]);
        let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
f = json.loads(sys.argv[1])
root = Path(f["root"])
print(json.dumps([fontes.calcular_hash(root / c["file"], c["lines"]) for c in f["cases"]]))
"#;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(json!({"root": dir.path(), "cases": cases}).to_string())
            .env("PYTHONPATH", root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
        for (case, python) in cases
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
        {
            let lines: Option<[u32; 2]> = serde_json::from_value(case["lines"].clone()).unwrap();
            let actual =
                file_hash(&dir.path().join(case["file"].as_str().unwrap()), lines).unwrap();
            assert_eq!(json!(actual), *python, "case: {case}");
        }
    }

    #[test]
    fn confirmation_matches_python_commit_and_ignored_transitions() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        let path = dir.path().join("src.rs");
        std::fs::write(&path, "fn value() {}\n").unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-qm", "initial"]);
        let old_commit = git_head(dir.path()).unwrap();

        std::fs::write(&path, "fn value() { 1 }\n").unwrap();
        let now = crate::time::now();
        let mut source = normalize(
            dir.path(),
            &parse_short("code:workspace:src.rs").unwrap(),
            now,
        )
        .unwrap();
        assert!(source.uncommitted);
        assert_eq!(source.commit.as_deref(), Some(old_commit.as_str()));
        assert!(!confirm_commit(dir.path(), &mut source));
        assert!(source.uncommitted);
        git(dir.path(), &["add", "src.rs"]);
        git(dir.path(), &["commit", "-qm", "commit source"]);
        assert_eq!(verify(dir.path(), &source), SourceState::Ok);
        assert!(confirm_commit(dir.path(), &mut source));
        assert!(!source.uncommitted);
        assert_ne!(source.commit.as_deref(), Some(old_commit.as_str()));
        assert!(!confirm_commit(dir.path(), &mut source));

        std::fs::write(&path, "fn value() { 2 }\n").unwrap();
        let mut changed = normalize(
            dir.path(),
            &parse_short("code:workspace:src.rs").unwrap(),
            now,
        )
        .unwrap();
        std::fs::write(&path, "fn value() { 3 }\n").unwrap();
        git(dir.path(), &["add", "src.rs"]);
        git(dir.path(), &["commit", "-qm", "change source again"]);
        assert_eq!(verify(dir.path(), &changed), SourceState::Changed);
        assert!(!confirm_commit(dir.path(), &mut changed));
        assert!(changed.uncommitted);

        std::fs::write(dir.path().join(".gitignore"), "generated/\n").unwrap();
        git(dir.path(), &["add", ".gitignore"]);
        git(dir.path(), &["commit", "-qm", "ignore generated"]);
        let generated = dir.path().join("generated/mock.rs");
        std::fs::create_dir_all(generated.parent().unwrap()).unwrap();
        std::fs::write(&generated, "fn generated() {}\n").unwrap();
        let mut source = normalize(
            dir.path(),
            &parse_short("code:workspace:generated/mock.rs").unwrap(),
            now,
        )
        .unwrap();
        source.uncommitted = true;
        let ignored_commit = source.commit.clone();
        assert!(!confirm_commit(dir.path(), &mut source));
        assert!(!source.uncommitted);
        assert_eq!(source.commit, ignored_commit);
    }

    #[test]
    fn confirm_commit_matches_python_on_identical_repo_and_source() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        let path = root.join("src.rs");
        std::fs::write(&path, "fn value() {}\n").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "initial"]);
        std::fs::write(&path, "fn value() { 1 }\n").unwrap();
        let now = crate::time::now();
        let source = normalize(root, &parse_short("code:workspace:src.rs").unwrap(), now).unwrap();

        let python_confirm = |source: &Source| {
            let input = serde_json::json!({
                "root": root.to_string_lossy(),
                "source": to_legacy(source)
            });
            let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
fixture = json.loads(sys.argv[1])
root = Path(fixture["root"])
source = fixture["source"]
state, lines = fontes.verificar(root, source)
if state == "movida":
    source["linhas"] = lines
confirmed = state in ("ok", "movida") and fontes.confirmar_commit(root, source)
print(json.dumps({
    "state": state,
    "confirmed": confirmed,
    "uncommitted": source.get("naoCommitado", False),
    "commit": source.get("commit"),
}))
"#;
            let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(Path::parent)
                .unwrap();
            let output = Command::new("python3")
                .arg("-c")
                .arg(script)
                .arg(input.to_string())
                .env("PYTHONPATH", project_root.join("scripts"))
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Python reference failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
        };
        let rust_confirm = |source: &mut Source| {
            assert_eq!(verify(root, source), SourceState::Ok);
            let confirmed = confirm_commit(root, source);
            serde_json::json!({
                "state": "ok",
                "confirmed": confirmed,
                "uncommitted": source.uncommitted,
                "commit": source.commit
            })
        };

        assert_eq!(
            rust_confirm(&mut source.clone()),
            python_confirm(&source),
            "still uncommitted"
        );
        git(root, &["add", "src.rs"]);
        git(root, &["commit", "-qm", "commit unchanged source"]);
        assert_eq!(
            rust_confirm(&mut source.clone()),
            python_confirm(&source),
            "committed without changing the source hash"
        );

        std::fs::write(root.join(".gitignore"), "generated/\n").unwrap();
        git(root, &["add", ".gitignore"]);
        git(root, &["commit", "-qm", "ignore generated"]);
        let generated = root.join("generated/mock.rs");
        std::fs::create_dir_all(generated.parent().unwrap()).unwrap();
        std::fs::write(&generated, "fn mock() {}\n").unwrap();
        let mut ignored = normalize(
            root,
            &parse_short("code:workspace:generated/mock.rs").unwrap(),
            now,
        )
        .unwrap();
        ignored.uncommitted = true;
        assert_eq!(
            rust_confirm(&mut ignored.clone()),
            python_confirm(&ignored),
            "ignored file"
        );
    }

    #[test]
    fn source_warnings_distinguish_uncommitted_ignored_and_committed_files() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        std::fs::write(dir.path().join(".gitignore"), "generated/\n").unwrap();
        std::fs::write(dir.path().join("tracked.rs"), "fn tracked() {}\n").unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-qm", "initial"]);

        let tracked = parse_short("code:workspace:tracked.rs").unwrap();
        assert!(source_warnings(std::slice::from_ref(&tracked), Some(dir.path())).is_empty());

        let generated = dir.path().join("generated/mock.rs");
        std::fs::create_dir_all(generated.parent().unwrap()).unwrap();
        std::fs::write(&generated, "fn mock() {}\n").unwrap();
        let ignored = parse_short("code:workspace:generated/mock.rs").unwrap();
        let warnings = source_warnings(std::slice::from_ref(&ignored), Some(dir.path()));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("source ignored by git: workspace:generated/mock.rs"));
        assert!(source_warnings(std::slice::from_ref(&ignored), None).is_empty());

        let mut uncommitted = tracked;
        uncommitted.uncommitted = true;
        let warnings = source_warnings(std::slice::from_ref(&uncommitted), Some(dir.path()));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].starts_with("source in uncommitted code: workspace:tracked.rs"));
    }

    #[test]
    fn repo_and_git_helpers_match_python_on_the_same_fixture() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        std::fs::write(dir.path().join(".gitignore"), "generated/\n").unwrap();
        std::fs::write(dir.path().join("tracked.rs"), "fn tracked() {}\n").unwrap();
        std::fs::write(dir.path().join("clean.rs"), "fn clean() {}\n").unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-qm", "initial"]);
        std::fs::write(dir.path().join("tracked.rs"), "fn tracked() { 1 }\n").unwrap();
        std::fs::write(dir.path().join("untracked.rs"), "fn untracked() {}\n").unwrap();
        std::fs::create_dir_all(dir.path().join("generated")).unwrap();
        std::fs::write(dir.path().join("generated/mock.rs"), "fn mock() {}\n").unwrap();

        let fixture = serde_json::json!({
            "root": dir.path().to_string_lossy(),
            "paths": ["tracked.rs", "untracked.rs", "generated/mock.rs", "clean.rs"],
            "sources": [
                {"tipo":"codigo", "repo":"repo-a", "caminho":"tracked.rs", "naoCommitado":true},
                {"tipo":"codigo", "repo":"repo-a", "caminho":"generated/mock.rs"},
                {"tipo":"codigo", "repo":"repo-b", "caminho":"clean.rs"},
                {"tipo":"doc", "repo":"repo-c", "caminho":"README.md"},
                {"tipo":"codigo", "repo":"", "caminho":"no-repo.rs"}
            ]
        });
        let root = dir.path();
        let sources: Vec<_> = fixture["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(from_legacy)
            .collect::<Result<_>>()
            .unwrap();
        let script = r#"
import json, sys
from pathlib import Path
from kglib import fontes
fixture = json.loads(sys.argv[1])
root = Path(fixture["root"])
warnings = fontes.avisos_nao_commitado(fixture["sources"], root)
def classify(warning):
    kind = "uncommitted" if "não commitado" in warning else "ignored"
    label = warning.split(": ", 1)[1].split(" —", 1)[0]
    return {"kind": kind, "label": label}
print(json.dumps({
    "repos": sorted(fontes.repos({"fontes": fixture["sources"]})),
    "uncommitted": [fontes.nao_commitado(root, root / path) for path in fixture["paths"]],
    "warnings": [classify(warning) for warning in warnings],
}))
"#;
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .unwrap();
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(fixture.to_string())
            .env("PYTHONPATH", project_root.join("scripts"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Python reference failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

        let warning_info: Vec<_> = source_warnings(&sources, Some(root))
            .iter()
            .map(|warning| {
                let (kind, rest) =
                    if let Some(rest) = warning.strip_prefix("source in uncommitted code: ") {
                        ("uncommitted", rest)
                    } else {
                        (
                            "ignored",
                            warning.strip_prefix("source ignored by git: ").unwrap(),
                        )
                    };
                serde_json::json!({
                    "kind": kind,
                    "label": rest.split(" —").next().unwrap()
                })
            })
            .collect();
        let actual = serde_json::json!({
            "repos": repos(&sources),
            "uncommitted": fixture["paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|path| is_uncommitted(root, &root.join(path.as_str().unwrap())))
                .collect::<Vec<_>>(),
            "warnings": warning_info
        });
        assert_eq!(actual, expected);
    }
}
