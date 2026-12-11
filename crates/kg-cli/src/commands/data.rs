//! `import` and `export`: legacy JSON data in and out.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Subcommand;

use super::{Ctx, print};

#[derive(Subcommand)]
pub enum Cmd {
    /// Imports legacy JSON data: a project directory (data/<p>, named by --project, default the directory name) or the data/ directory with all of them.
    #[command(alias = "importar")]
    Import {
        dir: PathBuf,
        /// Overwrites projects that already exist.
        #[arg(long, alias = "substituir")]
        replace: bool,
        /// Translates and reports without writing.
        #[arg(long, alias = "simular")]
        dry_run: bool,
    },
    /// Exports the current project as legacy JSON into a new directory (never overwrites).
    #[command(alias = "exportar")]
    Export { dir: PathBuf },
}

fn is_project_dir(d: &Path) -> bool {
    d.join("graph.json").is_file() || d.join("schema.json").is_file()
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Import {
            dir,
            replace,
            dry_run,
        } => {
            // the global --project names the project of a single-project directory
            let project = ctx.project.clone();
            let targets: Vec<(String, PathBuf)> = if is_project_dir(&dir) {
                let name = project.unwrap_or_else(|| {
                    dir.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                });
                vec![(name, dir.clone())]
            } else {
                if project.is_some() {
                    bail!("--project só vale para o diretório de um projeto");
                }
                let mut list: Vec<_> = std::fs::read_dir(&dir)
                    .with_context(|| format!("reading {}", dir.display()))?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir() && is_project_dir(p))
                    .map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), p))
                    .collect();
                list.sort();
                list
            };
            if targets.is_empty() {
                bail!("no legacy project found in {}", dir.display());
            }
            let mut reports = Vec::new();
            for (name, path) in targets {
                let t = kg_legacy::translate_dir(&path)
                    .with_context(|| format!("translating {}", path.display()))?;
                if dry_run {
                    reports.push(serde_json::json!({
                        "project": name, "nodes": t.graph.nodes.len(), "edges": t.graph.edges.len(),
                        "journal": t.journal.len(), "documents": t.documents.len(), "warnings": t.warnings, "dryRun": true
                    }));
                } else {
                    let r = kg_legacy::import(ctx.store.as_ref(), &name, t, replace)
                        .await
                        .with_context(|| format!("importing {name}"))?;
                    reports.push(serde_json::to_value(r)?);
                }
            }
            print(reports)?
        }
        Cmd::Export { dir } => {
            let project = ctx.project().await?;
            print(kg_legacy::export(ctx.store.as_ref(), &project, &dir).await?)?
        }
    }
    Ok(())
}
