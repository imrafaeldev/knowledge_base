//! Session hooks for the agent hosts (port of the legacy `hooks/`): briefing at the start, the edit
//! mark and the stop check ("record what you learned or declare nothing to record"), plus the
//! about-file context injected when the agent reads or edits a file.
//!
//! One core decides; the host adapters (claude, codex, opencode) only normalize the input and format
//! the output. Failures are silent (a hook never breaks the session; `KG_DEBUG=1` echoes on stderr)
//! and `KG_HOOKS=0` turns everything off. Per-session state lives outside the repository, in the
//! system's runtime/temp directory, with the same file names as the legacy hooks.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kg_core::lifecycle::effective_status;
use kg_core::sources::{self, SourceState};
use kg_core::time::{self, Timestamp};
use kg_core::{Source, Status};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{Kg, Result};

pub const ATTENTION_LIMIT: usize = 5;
pub const REMINDER: &str = "kg flow: query before exploring (kg_context), confirm at the source whatever is expired or suspect, and record at the end (kg_record); nothing of value? declare kg_nothing_to_record.";
const ABOUT_MAX_SOURCES: usize = 20;
const ABOUT_SEEN_MAX: usize = 500;

pub fn stop_reason(host: &str, session: &str) -> String {
    format!(
        "This session changed files and has not written anything to the kg yet. Record the non-trivial knowledge (with sources and linked to existing nodes, kg_record) or declare the end with kg_nothing_to_record (reason required, host={host}, session={session}) and stop."
    )
}

pub const COMPACT: &str = "When summarizing, keep the kg ids cited (nodes, edges, canvases) and what is still to be recorded at the end of the task (kg_record, or kg_nothing_to_record if nothing of value).";

pub fn hooks_enabled() -> bool {
    std::env::var("KG_HOOKS").map(|v| v != "0").unwrap_or(true)
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// Stable, safe file name for a host session id.
fn state_key(session: &str) -> String {
    let clean: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .take(60)
        .collect();
    let digest = format!("{:x}", Sha256::digest(session.as_bytes()));
    format!("{clean}-{}", &digest[..8])
}

pub fn state_path(host: &str, session: &str) -> PathBuf {
    runtime_dir().join(format!("kg-hook-{host}-{}.json", state_key(session)))
}

fn read_state(host: &str, session: &str) -> Value {
    std::fs::read_to_string(state_path(host, session))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}))
}

fn write_state(host: &str, session: &str, state: &Value) {
    let path = state_path(host, session);
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, state.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// The event every adapter turns its payload into.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: String,
    pub session: String,
    pub cwd: Option<String>,
    pub continued: bool,
}

/// Canonical event name (legacy Portuguese names accepted).
pub fn event_name(e: &str) -> &str {
    match e {
        "inicio" | "start" => "start",
        "editou" | "edit" => "edit",
        "parada" | "stop" => "stop",
        "compactar" | "compact" => "compact",
        other => other,
    }
}

/// Host payload → common event; `None` when the event says nothing to the kg.
pub fn normalize(host: &str, event: &str, input: &Value) -> Option<Event> {
    let event = event_name(event);
    let s = |k: &str| input.get(k).and_then(Value::as_str).map(str::to_string);
    let (session, cwd, tool) = match host {
        "opencode" => {
            if input
                .get("parent")
                .is_some_and(|p| !p.is_null() && p != &json!(false) && p != &json!(""))
            {
                return None; // child sessions are not checked
            }
            (
                s("sessao").or_else(|| s("session")),
                s("cwd"),
                s("ferramenta").or_else(|| s("tool")),
            )
        }
        _ => (s("session_id"), s("cwd"), s("tool_name")),
    };
    let edits: &[&str] = match host {
        "claude" => &["Edit", "Write", "MultiEdit", "NotebookEdit"],
        "codex" => &["apply_patch"],
        "opencode" => &["edit", "write", "patch", "multiedit"],
        _ => return None,
    };
    let continued = match host {
        "opencode" => input
            .get("continuado")
            .or_else(|| input.get("continued"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        _ => input
            .get("stop_hook_active")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    match event {
        "start" | "stop" => {}
        "edit" if tool.as_deref().is_some_and(|t| edits.contains(&t)) => {}
        "compact" if host == "opencode" => {}
        _ => return None,
    }
    Some(Event {
        kind: event.to_string(),
        session: session.unwrap_or_default(),
        cwd,
        continued,
    })
}

/// Output when there is nothing to say.
pub fn neutral(host: &str) -> String {
    if host == "opencode" {
        String::new()
    } else {
        "{}".into()
    }
}

/// Briefing (start), stop reason (stop) or compaction instruction, formatted for the host.
pub fn format(host: &str, event: &str, decision: Option<&str>) -> String {
    match (host, event, decision) {
        ("claude", "start", Some(d)) => {
            json!({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": d}})
                .to_string()
        }
        ("codex", "start", d) => d.unwrap_or_default().to_string(), // plain text is developer context on SessionStart
        ("opencode", _, d) => d.unwrap_or_default().to_string(),
        (_, "stop", Some(d)) => json!({"decision": "block", "reason": d}).to_string(),
        _ => neutral(host),
    }
}

/// Repository cited by sources from the session directory (`enginex-projects/<repo>` or `<repo>/...`).
fn repo_of_cwd(root: &Path, cwd: &Path) -> Option<String> {
    let rel = cwd
        .canonicalize()
        .ok()?
        .strip_prefix(root.canonicalize().ok()?)
        .ok()?
        .to_path_buf();
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    match parts.as_slice() {
        [] => None,
        [first, second, ..] if first == "enginex-projects" => Some(second.clone()),
        [first, ..]
            if ["data", "docs", "knowledge", "scripts", "openspec"].contains(&first.as_str()) =>
        {
            None
        }
        [first, ..] => Some(first.clone()),
    }
}

fn cites_repo(sources: &[Source], repo: &str) -> bool {
    sources.iter().any(|s| {
        s.repo.as_deref() == Some(repo)
            || s.path
                .as_deref()
                .is_some_and(|p| p.starts_with(&format!("{repo}/")))
    })
}

impl Kg {
    /// Project for a directory: `KG_PROJECT`, else the project whose root contains it (the most
    /// specific), else the directory's name.
    pub async fn project_for_dir(&self, cwd: &Path) -> Result<String> {
        if let Some(p) = std::env::var("KG_PROJECT").ok().filter(|s| !s.is_empty()) {
            return Ok(p);
        }
        let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
        let mut best: Option<(usize, String)> = None;
        for p in self.projects().await? {
            let Some(root) = p.root.as_deref().map(Path::new) else {
                continue;
            };
            let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
            if cwd.starts_with(&root) {
                let depth = root.components().count();
                if best.as_ref().is_none_or(|(d, _)| depth > *d) {
                    best = Some((depth, p.name));
                }
            }
        }
        Ok(best.map(|(_, n)| n).unwrap_or_else(|| {
            cwd.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        }))
    }

    /// At most 15 lines: project, other projects, recent tasks, attention for the repository and the flow reminder.
    pub async fn briefing(&self, cwd: &Path, now: Timestamp) -> Result<String> {
        let project = self.project_for_dir(cwd).await?;
        let mut lines = vec![format!("kg — project {project}")];
        let others: Vec<String> = self
            .projects()
            .await?
            .into_iter()
            .map(|p| p.name)
            .filter(|n| *n != project)
            .collect();
        if !others.is_empty() {
            lines.push(format!(
                "other projects: {} (pass 'project' to the kg tools)",
                others.join(", ")
            ));
        }
        if self.project(&project).await.is_ok() {
            let entries = self
                .store
                .journal_range(&project, Some(now - chrono::Duration::days(7)), None)
                .await
                .map_err(crate::store_error)?;
            let mut tasks: Vec<String> = Vec::new();
            for e in entries.iter().rev() {
                if let Some(t) = &e.task
                    && !tasks.contains(t)
                {
                    tasks.push(t.clone());
                }
                if tasks.len() == 3 {
                    break;
                }
            }
            if !tasks.is_empty() {
                lines.push(format!("tasks with activity (7 d): {}", tasks.join(", ")));
            }
            if let Ok(root) = self.root(&project).await
                && let Some(repo) = repo_of_cwd(&root, cwd)
            {
                let (g, _) = self.graph(&project).await?;
                let mut ids = Vec::new();
                let flag = |st: Status| matches!(st, Status::Suspect | Status::Expired);
                for n in &g.nodes {
                    let st = effective_status(&n.cycle, now);
                    if flag(st) && cites_repo(&n.sources, &repo) {
                        ids.push(format!("{} ({})", n.id, st.as_str()));
                    }
                }
                for e in &g.edges {
                    let st = effective_status(&e.cycle, now);
                    if flag(st) && cites_repo(&e.sources, &repo) {
                        ids.push(format!("{} ({})", e.id, st.as_str()));
                    }
                }
                if !ids.is_empty() {
                    lines.push(format!("attention — {} expired/suspect items with sources in {repo}; confirm at the source:", ids.len()));
                    lines.extend(ids.iter().take(ATTENTION_LIMIT).map(|i| format!("  - {i}")));
                }
            }
        }
        lines.push(REMINDER.to_string());
        Ok(lines.join("\n"))
    }

    /// Start (or compaction, which keeps the session state): records the start and returns the briefing.
    pub async fn hook_start(&self, host: &str, session: &str, cwd: &Path) -> Result<String> {
        let now = time::now();
        let mut st = read_state(host, session);
        let o = st.as_object_mut().expect("object");
        o.entry("inicio").or_insert(json!(time::format(now)));
        o.entry("editou").or_insert(json!(false));
        o.entry("cobrado").or_insert(json!(false));
        write_state(host, session, &st);
        self.briefing(cwd, now).await
    }

    /// Marks the edit; returns fast (the agent's tool result cannot wait).
    pub fn hook_edit(host: &str, session: &str) {
        let mut st = read_state(host, session);
        if st.as_object().is_none_or(|o| o.is_empty()) {
            st = json!({"inicio": time::format(time::now())}); // hook installed mid-session: the first event counts
        }
        st["editou"] = json!(true);
        write_state(host, session, &st);
    }

    /// The stop reason, or `None` to let the session stop. Once per session; checks every project
    /// (the agent may have written to another one through the MCP).
    pub async fn hook_stop(
        &self,
        host: &str,
        session: &str,
        continued: bool,
    ) -> Result<Option<String>> {
        let mut st = read_state(host, session);
        if st.get("editou") != Some(&json!(true))
            || st.get("cobrado") == Some(&json!(true))
            || continued
        {
            return Ok(None);
        }
        let since = st
            .get("inicio")
            .and_then(Value::as_str)
            .and_then(|s| time::parse(s).ok())
            .unwrap_or_else(time::now);
        for p in self.projects().await? {
            let wrote = match self.store.journal_range(&p.name, Some(since), None).await {
                Ok(entries) => entries.iter().any(|e| e.by.as_deref() == Some(host)),
                Err(_) => true, // the check failed: do not block
            };
            if wrote {
                return Ok(None);
            }
            let declared = self
                .store
                .sessions(&p.name, 10_000)
                .await
                .map(|list| {
                    list.iter().any(|r| {
                        r.host.as_deref() == Some(host)
                            && r.session.as_deref() == Some(session)
                            && r.at >= since
                    })
                })
                .unwrap_or(true);
            if declared {
                return Ok(None);
            }
        }
        st["cobrado"] = json!(true);
        write_state(host, session, &st);
        Ok(Some(stop_reason(host, session)))
    }

    /// Runs one host hook. Never fails: any problem yields the neutral output.
    pub async fn hook(&self, host: &str, event: &str, input: &Value, default_cwd: &Path) -> String {
        if !["claude", "codex", "opencode"].contains(&host) {
            return String::new();
        }
        let Some(ev) = normalize(host, event, input).filter(|_| hooks_enabled()) else {
            return neutral(host);
        };
        let cwd = ev
            .cwd
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| default_cwd.to_path_buf());
        let out: Result<String> = async {
            Ok(match ev.kind.as_str() {
                "start" => format(
                    host,
                    "start",
                    Some(&self.hook_start(host, &ev.session, &cwd).await?),
                ),
                "edit" => {
                    Self::hook_edit(host, &ev.session);
                    neutral(host)
                }
                "stop" => format(
                    host,
                    "stop",
                    self.hook_stop(host, &ev.session, ev.continued)
                        .await?
                        .as_deref(),
                ),
                "compact" => format(host, "compact", Some(COMPACT)),
                _ => neutral(host),
            })
        }
        .await;
        out.unwrap_or_else(|e| {
            if std::env::var("KG_DEBUG").is_ok() {
                eprintln!("kg hook: {e:?}");
            }
            neutral(host)
        })
    }

    /// Knowledge citing a file: `[{id, nature, title, status, summary?, confirm}]`, line-range matches first.
    pub async fn about_path(
        &self,
        project: &str,
        file: &Path,
        lines: Option<[u32; 2]>,
    ) -> Result<Vec<Value>> {
        let root = self.root(project).await?;
        let abs = if file.is_absolute() {
            file.to_path_buf()
        } else {
            root.join(file)
        };
        let abs = abs.canonicalize().unwrap_or(abs);
        let (g, _) = self.graph(project).await?;
        let now = time::now();
        let matches = |s: &Source| -> bool {
            s.is_local()
                && s.path.is_some()
                && sources::resolve(&root, s)
                    .canonicalize()
                    .map(|p| p == abs)
                    .unwrap_or(false)
        };
        let priority = |s: &Source| -> u8 {
            match (lines, s.lines) {
                (None, _) => 0,
                (Some(_), None) => 1,
                (Some(r), Some(c)) if c[0] <= r[1] && r[0] <= c[1] => 0,
                _ => 2,
            }
        };
        let mut found: Vec<(u8, &str, String, Value)> = Vec::new();
        let mut consider = |nature: &'static str,
                            id: &str,
                            title: &str,
                            status: String,
                            summary: Option<&str>,
                            srcs: &[Source]| {
            let hits: Vec<&Source> = srcs.iter().filter(|s| matches(s)).collect();
            if hits.is_empty() {
                return;
            }
            let p = hits.iter().map(|s| priority(s)).min().unwrap_or(0);
            let confirm = hits.iter().take(ABOUT_MAX_SOURCES).any(|s| {
                matches!(
                    sources::verify(&root, s),
                    SourceState::Changed | SourceState::Removed
                )
            });
            let mut v = json!({"id": id, "nature": nature, "title": title, "status": status, "confirm": confirm});
            if let Some(sm) = summary {
                v["summary"] = json!(sm);
            }
            found.push((p, nature, id.to_string(), v));
        };
        for n in &g.nodes {
            let st = effective_status(&n.cycle, now);
            if st != Status::Obsolete {
                consider(
                    "node",
                    &n.id,
                    &n.title,
                    st.as_str().to_string(),
                    Some(&n.summary),
                    &n.sources,
                );
            }
        }
        for e in &g.edges {
            let st = effective_status(&e.cycle, now);
            if st != Status::Obsolete {
                consider(
                    "edge",
                    &e.id,
                    &e.description,
                    st.as_str().to_string(),
                    None,
                    &e.sources,
                );
            }
        }
        drop(consider);
        found.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
        Ok(found.into_iter().map(|(_, _, _, v)| v).collect())
    }

    /// PreToolUse/PostToolUse context for Claude Code (Read, Edit, Write): who in the kg cites the file,
    /// once per file per session. Never fails.
    pub async fn about_hook(&self, input: &str, default_cwd: &Path) -> String {
        let r: Result<Option<String>> = async {
            let Ok(v) = serde_json::from_str::<Value>(input) else { return Ok(None) };
            let tool = v.get("tool_name").and_then(Value::as_str).unwrap_or_default();
            if !["Read", "Edit", "Write"].contains(&tool) {
                return Ok(None);
            }
            let ti = v.get("tool_input").cloned().unwrap_or(json!({}));
            let Some(path) = ti.get("file_path").or_else(|| ti.get("path")).and_then(Value::as_str).filter(|p| !p.is_empty()) else { return Ok(None) };
            let Some(session) = v.get("session_id").and_then(Value::as_str).filter(|s| !s.is_empty()) else { return Ok(None) };
            let range = match (ti.get("offset").and_then(Value::as_u64), ti.get("limit").and_then(Value::as_u64)) {
                (Some(o), Some(l)) if l > 0 => Some([o as u32, (o + l - 1) as u32]),
                _ => None,
            };
            let cwd = v.get("cwd").and_then(Value::as_str).map(PathBuf::from).unwrap_or_else(|| default_cwd.to_path_buf());
            let project = self.project_for_dir(&cwd).await?;
            if self.project(&project).await.is_err() {
                return Ok(None);
            }
            let file = if Path::new(path).is_absolute() { PathBuf::from(path) } else { cwd.join(path) };
            let items = self.about_path(&project, &file, range).await?;
            if items.is_empty() {
                return Ok(None);
            }
            let key = file.canonicalize().unwrap_or(file.clone()).display().to_string();
            let seen_path = runtime_dir().join(format!("kg-sobre-arquivo-{}.json", &format!("{:x}", Sha256::digest(session.as_bytes()))[..24]));
            let mut seen: Vec<String> = std::fs::read_to_string(&seen_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
            if seen.contains(&key) {
                return Ok(None);
            }
            seen.push(key);
            let skip = seen.len().saturating_sub(ABOUT_SEEN_MAX);
            let seen: Vec<String> = seen.into_iter().skip(skip).collect();
            let tmp = seen_path.with_extension("tmp");
            if std::fs::write(&tmp, serde_json::to_string(&seen).unwrap_or_default()).is_ok() {
                let _ = std::fs::rename(&tmp, &seen_path);
            }
            let mut lines = vec![format!("kg about {path}:")];
            for it in items.iter().take(10) {
                let confirm = if it["confirm"] == json!(true) { " — confirm at the source" } else { "" };
                let text = it.get("summary").and_then(Value::as_str).filter(|s| !s.is_empty()).or_else(|| it["title"].as_str()).unwrap_or_default();
                lines.push(format!("- {} [{}]{confirm}: {text}", it["id"].as_str().unwrap_or_default(), it["status"].as_str().unwrap_or_default()));
            }
            lines.push("See kg_about_file for sources and lines.".into());
            let event = v.get("hook_event_name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| if tool == "Read" { "PostToolUse".into() } else { "PreToolUse".into() });
            Ok(Some(json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": lines.join("\n")}}).to_string()))
        }
        .await;
        match r {
            Ok(Some(s)) => s,
            Ok(None) => String::new(),
            Err(e) => {
                if std::env::var("KG_DEBUG").is_ok() {
                    eprintln!("kg about --hook: {e:?}");
                }
                String::new()
            }
        }
    }
}

/// Repositories cited by a set of sources (for diagnostics).
pub fn repos(sources: &[Source]) -> BTreeSet<String> {
    kg_core::sources::repos(sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters() {
        let ev = normalize(
            "claude",
            "parada",
            &json!({"session_id": "s1", "cwd": "/x", "stop_hook_active": true}),
        )
        .unwrap();
        assert_eq!(
            (ev.kind.as_str(), ev.session.as_str(), ev.continued),
            ("stop", "s1", true)
        );
        assert!(
            normalize(
                "claude",
                "edit",
                &json!({"session_id": "s1", "tool_name": "Read"})
            )
            .is_none()
        );
        assert!(
            normalize(
                "codex",
                "edit",
                &json!({"session_id": "s1", "tool_name": "apply_patch"})
            )
            .is_some()
        );
        assert!(normalize("opencode", "start", &json!({"sessao": "s1", "parent": "p"})).is_none());
        assert_eq!(
            format("claude", "stop", Some("why")),
            r#"{"decision":"block","reason":"why"}"#
        );
        assert_eq!(format("claude", "stop", None), "{}");
        assert_eq!(format("codex", "start", Some("hi")), "hi");
        assert!(format("claude", "start", Some("hi")).contains("additionalContext"));
        assert_eq!(
            state_key("a/b c"),
            format!("a-b-c-{}", &format!("{:x}", Sha256::digest(b"a/b c"))[..8])
        );
    }
}
