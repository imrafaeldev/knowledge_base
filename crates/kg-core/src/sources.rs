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
            if start == 0 || start > end {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid source range"));
            }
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
    if start == 0 || start > end {
        return SourceState::Unavailable;
    }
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
