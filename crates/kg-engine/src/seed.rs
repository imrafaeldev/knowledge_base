//! Idempotent seeding of the anchor nodes: the services (one per repository under
//! `enginex-projects/`) and the sections of the platform's technical documentation.
//! Port of the legacy `semear.py`.

use std::path::Path;

use kg_core::ops::{self, Ctx, NewEdge, NewNode};
use kg_core::{Graph, KgError, edge_id, text};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Kg, Result, WriteMeta};

pub const DOCS: &str = "docs/documentacao-tecnica-da-plataforma-enginex";
pub const PLATFORM_ROOT: &str = "concept:plataforma-enginex";

/// What a seeding did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedReport {
    pub created: Vec<String>,
    pub existing: Vec<String>,
    pub ignored: Vec<String>,
    pub edges: usize,
}

fn clean(text: &str) -> String {
    let mut out = String::new();
    // [label](target) becomes label
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find("](")
            && !after[..close].contains(']')
            && let Some(end) = after[close + 2..].find(')')
        {
            out.push_str(&rest[..open]);
            out.push_str(&after[..close]);
            rest = &after[close + 2 + end + 1..];
            continue;
        }
        out.push_str(&rest[..=open]);
        rest = after;
    }
    out.push_str(rest);
    let stripped: String = out.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    let cut: String = chars[..max - 1].iter().collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches([',', ';', ':']))
}

fn numbered_item(s: &str) -> bool {
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && s[digits..].starts_with(". ")
}

/// `(title, first paragraph)` of a Markdown file.
pub fn extract_markdown(path: &Path) -> (Option<String>, String) {
    let content = std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let (mut title, mut paragraph, mut in_code) = (None, Vec::new(), false);
    for line in content.lines() {
        let s = line.trim();
        if s.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(t) = s.strip_prefix("# ")
            && title.is_none()
        {
            title = Some(clean(t));
            continue;
        }
        if s.is_empty() {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        let structural = ["#", "!", "<", "[!", "|", "- ", "* ", ">"].iter().any(|p| s.starts_with(p)) || numbered_item(s);
        if structural {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        paragraph.push(s);
    }
    (title, clean(&paragraph.join(" ")))
}

fn node(id: &str, kind: &str, title: &str, summary: String, tag: &str, source: Value) -> NewNode {
    serde_json::from_value(json!({
        "id": id, "type": kind, "title": title, "summary": summary,
        "tags": ["ancora", tag], "sources": [source],
    }))
    .expect("a seed node is well formed")
}

fn add(g: &mut Graph, ctx: &Ctx, input: NewNode, report: &mut SeedReport) {
    let id = input.id.clone().unwrap_or_default();
    if g.node(&id).is_some() {
        report.existing.push(id);
        return;
    }
    // The id is the identity of an anchor: no near-duplicate detection.
    match ops::add_node(g, input, ctx) {
        Ok(_) => report.created.push(id),
        Err(e) => report.ignored.push(format!("{id}: {}", e.message)),
    }
}

fn part_of(g: &mut Graph, ctx: &Ctx, from: &str, description: String, report: &mut SeedReport) -> Result<()> {
    if g.node(from).is_none() || g.node(PLATFORM_ROOT).is_none() {
        return Ok(());
    }
    if g.edge(&edge_id(from, "part-of", PLATFORM_ROOT)).is_some() {
        return Ok(());
    }
    ops::link(
        g,
        NewEdge {
            from: from.into(),
            kind: "part-of".into(),
            to: PLATFORM_ROOT.into(),
            description,
            proximity: Some(0.3),
            sources: Vec::new(),
            note: None,
        },
        ctx,
    )?;
    report.edges += 1;
    Ok(())
}

fn subdirs(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn seed_graph(g: &mut Graph, ctx: &Ctx) -> Result<SeedReport> {
    let mut report = SeedReport::default();
    let max = ctx.schema.max_summary;
    let root = ctx.root;

    let docs_index = root.join(DOCS).join("index.md");
    if docs_index.is_file() {
        let (title, par) = extract_markdown(&docs_index);
        let summary = truncate(if !par.is_empty() { &par } else { title.as_deref().unwrap_or("Plataforma EngineX.") }, max);
        let input = node(
            PLATFORM_ROOT,
            "concept",
            "Plataforma EngineX",
            summary,
            "plataforma",
            json!({"kind": "doc", "path": format!("{DOCS}/index.md")}),
        );
        add(g, ctx, input, &mut report);
    }

    for repo in subdirs(&root.join("enginex-projects")) {
        let repo_name = name(&repo);
        let Some(file) = ["CLAUDE.md", "README.md"].into_iter().find(|n| repo.join(n).is_file()) else {
            report.ignored.push(format!("service:{repo_name}: sem CLAUDE.md nem README.md"));
            continue;
        };
        let (_, par) = extract_markdown(&repo.join(file));
        let id = format!("service:{}", text::slugify(&repo_name));
        let summary = truncate(
            &if par.is_empty() { format!("Repositório {repo_name} da plataforma EngineX.") } else { par },
            max,
        );
        let input = node(&id, "service", &repo_name, summary, "servico", json!({"kind": "code", "repo": repo_name, "path": file}));
        add(g, ctx, input, &mut report);
        part_of(g, ctx, &id, format!("{repo_name} é um dos repositórios que compõem a plataforma EngineX."), &mut report)?;
    }

    for section in subdirs(&root.join(DOCS)) {
        let index = section.join("index.md");
        if !index.is_file() {
            continue;
        }
        let section_name = name(&section);
        let (title, par) = extract_markdown(&index);
        let shown = title.clone().unwrap_or_else(|| section_name.clone());
        let id = format!("concept:{}", text::slugify(&section_name));
        let summary = truncate(
            &if par.is_empty() { format!("Seção '{shown}' da documentação técnica.") } else { par },
            max,
        );
        let input = node(
            &id,
            "concept",
            &shown,
            summary,
            "documentacao",
            json!({"kind": "doc", "path": format!("{DOCS}/{section_name}/index.md")}),
        );
        add(g, ctx, input, &mut report);
        part_of(g, ctx, &id, format!("'{shown}' é uma seção da documentação técnica da plataforma."), &mut report)?;
    }
    Ok(report)
}

impl Kg {
    /// Creates the anchor nodes of the services and of the documentation sections that do not exist
    /// yet and links them to the platform root (`part-of`). Running it again changes nothing.
    /// With `dry_run`, reports without writing.
    pub async fn seed(&self, project: &str, meta: &WriteMeta, dry_run: bool) -> std::result::Result<SeedReport, KgError> {
        self.write(project, meta, dry_run, |g, ctx| seed_graph(g, ctx)).await
    }
}
