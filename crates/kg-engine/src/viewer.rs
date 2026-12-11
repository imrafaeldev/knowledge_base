//! The kg app (HTTP API plus PWA) as a viewer for an agent: makes sure one is serving and builds
//! the address of a canvas in it.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use kg_core::KgError;
use serde_json::{Value, json};

use crate::{Kg, Result};

/// Default address of the local app (`kg serve`).
pub const DEFAULT_BASE: &str = "http://127.0.0.1:7420";

/// What [`Kg::ensure_viewer`] found or started.
#[derive(Debug, Clone)]
pub struct Viewer {
    /// Address of the app, without a trailing slash.
    pub base: String,
    /// True when this call started it.
    pub started: bool,
    pub pid: Option<u32>,
}

/// Where a canvas opens: optionally on a section, and optionally in focus (one section at a time).
pub fn canvas_url(
    base: &str,
    project: &str,
    canvas: &str,
    section: Option<&str>,
    focus: bool,
) -> String {
    let enc = |s: &str| {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    let mut query = Vec::new();
    if let Some(s) = section {
        query.push(format!("section={}", enc(s)));
    }
    if focus {
        query.push("focus=1".to_string());
    }
    let query = if query.is_empty() { String::new() } else { format!("?{}", query.join("&")) };
    format!("{}/#/p/{}/canvas/{}{query}", base.trim_end_matches('/'), enc(project), enc(canvas))
}

/// Host and port of an `http://host:port` address, when it is a loopback one.
fn loopback(base: &str) -> Option<String> {
    let rest = base.strip_prefix("http://")?.trim_end_matches('/');
    let (host, _) = rest.split_once(':').unwrap_or((rest, ""));
    matches!(host, "127.0.0.1" | "localhost" | "[::1]").then(|| rest.to_string())
}

enum Probe {
    /// A kg app that knows the project.
    Kg,
    /// Something answers, but it is not a kg app of this project.
    Other,
    /// Nothing listens.
    Nothing,
}

async fn probe(client: &reqwest::Client, base: &str, project: &str) -> Probe {
    let url = format!("{}/api/projects/{project}", base.trim_end_matches('/'));
    match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => match r.json::<Value>().await {
            Ok(v) if v.get("project").is_some() || v.get("nodes").is_some() => Probe::Kg,
            _ => Probe::Other,
        },
        Ok(_) => Probe::Other,
        Err(e) if e.is_connect() => Probe::Nothing,
        Err(_) => Probe::Other,
    }
}

/// Where a Change opens in the app (its list when `change` is `None`).
pub fn change_url(base: &str, project: &str, change: Option<&str>) -> String {
    let base = base.trim_end_matches('/');
    match change {
        Some(id) => format!("{base}/#/p/{}/change/{}", urlenc(project), urlenc(id)),
        None => format!("{base}/#/p/{}/changes", urlenc(project)),
    }
}

fn urlenc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl Kg {
    /// Makes sure a kg app that knows `project` is serving at `base`. Without one on a loopback
    /// address, starts `kg serve` there (detached, same environment) and waits up to 5 s for it.
    /// Another program on the port, or an app that does not know the project, is an error.
    pub async fn ensure_viewer(&self, base: &str, project: &str) -> Result<Viewer> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(1500))
            .no_proxy()
            .build()
            .map_err(|e| KgError::new("VIEWER_UNAVAILABLE", e.to_string()))?;
        let base = base.trim_end_matches('/').to_string();
        let wrong_port = |base: &str| {
            KgError::new(
                "VIEWER_UNAVAILABLE",
                format!("{base} has no kg app answering for the project {project:?}"),
            )
            .at("port")
            .hint("choose another port with 'port', or start `kg serve` there")
        };
        match probe(&client, &base, project).await {
            Probe::Kg => return Ok(Viewer { base, started: false, pid: None }),
            Probe::Other => return Err(wrong_port(&base)),
            Probe::Nothing => {}
        }
        let Some(addr) = loopback(&base) else {
            return Err(KgError::new("VIEWER_UNAVAILABLE", format!("nothing answers at {base}"))
                .at("port")
                .hint("start the kg app there, or use a local port"));
        };
        let exe = std::env::current_exe()
            .ok()
            .filter(|p| p.file_stem().is_some_and(|n| n == "kg"))
            .ok_or_else(|| {
                KgError::new("VIEWER_UNAVAILABLE", "this process is not the kg binary, so it cannot start the app")
                    .hint("run `kg serve` and call again")
            })?;
        let child = Command::new(exe)
            .args(["serve", "--addr", &addr])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| KgError::new("VIEWER_UNAVAILABLE", format!("could not start `kg serve`: {e}")))?;
        let pid = child.id();
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            match probe(&client, &base, project).await {
                Probe::Kg => return Ok(Viewer { base, started: true, pid: Some(pid) }),
                Probe::Other => return Err(wrong_port(&base)),
                Probe::Nothing => {}
            }
        }
        Err(KgError::new("VIEWER_UNAVAILABLE", format!("`kg serve` did not answer at {base} within 5 s"))
            .hint("look at the output of `kg serve` and call again"))
    }

    /// The address of a canvas in the app, as JSON `{url, started, pid, port}`; the app is made to
    /// serve first ([`Kg::ensure_viewer`]).
    pub async fn open_canvas(
        &self,
        project: &str,
        canvas: &str,
        base: &str,
        section: Option<&str>,
        focus: bool,
    ) -> Result<Value> {
        self.canvas(project, canvas).await?;
        if let Some(s) = section {
            // a missing section lists the ones the canvas has
            crate::response::select_sections(&self.canvas(project, canvas).await?, &[s.to_string()])?;
        }
        let viewer = self.ensure_viewer(base, project).await?;
        let port = viewer.base.rsplit(':').next().and_then(|p| p.parse::<u16>().ok());
        Ok(json!({
            "url": canvas_url(&viewer.base, project, canvas, section, focus),
            "started": viewer.started,
            "pid": viewer.pid,
            "port": port,
        }))
    }

    /// The address of a Change (or of the list) in the app, as `{url, started, pid, port}`; the app
    /// is made to serve first ([`Kg::ensure_viewer`]). The Change must exist.
    pub async fn open_change(&self, project: &str, change: Option<&str>, base: &str) -> Result<Value> {
        if let Some(id) = change {
            crate::changes::check_id(id)?;
            self.change_read(
                project,
                &crate::changes::ReadOptions { id: id.to_string(), sections: vec!["objetivo".into()], ..Default::default() },
            )
            .await?;
        }
        let viewer = self.ensure_viewer(base, project).await?;
        let port = viewer.base.rsplit(':').next().and_then(|p| p.parse::<u16>().ok());
        Ok(json!({
            "url": change_url(&viewer.base, project, change),
            "started": viewer.started,
            "pid": viewer.pid,
            "port": port,
        }))
    }
}
