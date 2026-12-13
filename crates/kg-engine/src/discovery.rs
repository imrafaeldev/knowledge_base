//! Shared CLI, hook and MCP project resolution. Only local Git checkouts below an explicit
//! allowlist can create a project. Remote URLs are neither contacted nor stored.
use crate::{Kg, Result};
use kg_core::{KgError, text};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

fn allowed(path: &Path) -> bool {
    std::env::var_os("KG_AUTO_ROOTS").is_some_and(|roots| {
        std::env::split_paths(&roots)
            .filter(|r| r.is_absolute())
            .filter_map(|r| r.canonicalize().ok())
            .any(|r| r.parent().is_some() && path.starts_with(r))
    })
}

// A linked worktree shares the main repository's .git. Require both paths inside
// the allowlist, including the gitdir (submodules have their own checkout identity).
fn checkout(cwd: &Path) -> Option<(PathBuf, PathBuf)> {
    if !allowed(cwd) {
        return None;
    }
    let root = cwd.ancestors().find(|p| p.join(".git").exists())?;
    if !allowed(root) {
        return None;
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-common-dir",
            "--git-dir",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = std::str::from_utf8(&output.stdout).ok()?;
    let mut lines = stdout.lines();
    let top = Path::new(lines.next()?).canonicalize().ok()?;
    let common = Path::new(lines.next()?).canonicalize().ok()?;
    let git = Path::new(lines.next()?).canonicalize().ok()?;
    if lines.next().is_some() || top != root || !allowed(&common) || !allowed(&git) {
        return None;
    }
    let main = if common == git {
        top.clone()
    } else {
        let main = common.parent()?;
        if common.file_name()? != ".git"
            || !allowed(main)
            || !git.starts_with(common.join("worktrees"))
        {
            return None;
        }
        // A gitfile alone cannot claim another repository.
        let backlink = std::fs::read_to_string(git.join("gitdir")).ok()?;
        if Path::new(backlink.trim_end()).canonicalize().ok()? != top.join(".git") {
            return None;
        }
        main.to_owned()
    };
    Some((top, main))
}

pub(crate) fn local_root(root: PathBuf) -> PathBuf {
    if std::env::var_os("KG_AUTO_ROOTS").is_some()
        && let Ok(cwd) = std::env::current_dir()
        && !cwd.starts_with(&root)
        && let Some((top, main)) = checkout(&cwd)
        && root.canonicalize().is_ok_and(|r| r == main)
    {
        return top;
    }
    root
}

impl Kg {
    pub async fn project_for_dir(&self, cwd: &Path) -> Result<String> {
        if let Some(p) = std::env::var("KG_PROJECT").ok().filter(|s| !s.is_empty()) {
            return Ok(p);
        }
        self.discover_project(cwd).await
    }

    /// Caller has resolved any explicit project override. The nearest registered root wins.
    pub async fn discover_project(&self, cwd: &Path) -> Result<String> {
        let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_owned());
        let projects = self.projects().await?;
        let roots: Vec<_> = projects
            .iter()
            .filter_map(|p| {
                let root = Path::new(p.root.as_deref()?);
                if root.as_os_str().is_empty() {
                    return None;
                }
                Some((
                    root.canonicalize().unwrap_or_else(|_| root.to_owned()),
                    &p.name,
                ))
            })
            .collect();
        if let Some((_, name)) = roots
            .iter()
            .filter(|(r, _)| cwd.starts_with(r))
            .max_by_key(|(r, _)| r.components().count())
        {
            return Ok((*name).clone());
        }
        let Some((_, main)) = checkout(&cwd) else {
            let name = cwd
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if roots.iter().any(|(_, n)| **n == name) {
                return Err(KgError::conflict(
                    "directory name belongs to a different root; specify project",
                )
                .at("project"));
            }
            return Ok(name);
        };
        if let Some((_, name)) = roots.iter().find(|(r, _)| *r == main) {
            return Ok((*name).clone());
        }
        let path = main
            .to_str()
            .ok_or_else(|| KgError::invalid("non-UTF8 Git root"))?;
        let slug = text::slugify(&main.file_name().unwrap_or_default().to_string_lossy());
        let digest = format!("{:x}", Sha256::digest(path.as_bytes()));
        let name = format!(
            "{}-{}",
            if slug.is_empty() { "repo" } else { &slug },
            &digest[..12]
        );
        if let Err(error) = self.create_project(&name, Some(path), None).await {
            // A concurrent registrar may have won the unique key. Verify its binding.
            if !self
                .project(&name)
                .await
                .is_ok_and(|p| p.root.as_deref() == Some(path))
            {
                return Err(error);
            }
        }
        Ok(name)
    }
}
