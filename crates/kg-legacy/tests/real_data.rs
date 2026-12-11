//! Round trip over copies of the real `data/<project>` directories of this repository
//! (kg, adgenda-ai, crm, enginex, ...). Tolerates a checkout without `data/`.

mod common;

use std::path::PathBuf;

use common::*;
use kg_legacy::ExportOptions;

fn real_projects() -> Vec<PathBuf> {
    let Ok(listing) = std::fs::read_dir(repo_root().join("data")) else {
        eprintln!("no data/ directory: skipping the real-data round trip");
        return Vec::new();
    };
    let mut projects: Vec<_> = listing
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && (path.join("graph.json").is_file() || path.join("schema.json").is_file())
        })
        .collect();
    projects.sort();
    projects
}

/// Imports a copy of every real project into a fresh SQLite file, exports it and returns the
/// differences against the copy.
async fn round_trip(options: &ExportOptions) -> Vec<String> {
    let work = tempfile::tempdir().unwrap();
    let store = open_store(work.path()).await;
    let mut failures = Vec::new();
    for source in real_projects() {
        let name = source.file_name().unwrap().to_string_lossy().to_string();
        let copy = work.path().join("in").join(&name);
        copy_tree(&source, &copy);
        let translated = kg_legacy::translate_dir(&copy).unwrap_or_else(|e| panic!("{name}: {e}"));
        kg_legacy::import(store.as_ref(), &name, translated, false)
            .await
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let out = work.path().join("out").join(&name);
        let report = kg_legacy::export_with(store.as_ref(), &name, &out, options)
            .await
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(report.warnings.is_empty(), "{name}: {:?}", report.warnings);
        failures.extend(
            compare_dirs(&copy, &out)
                .into_iter()
                .map(|d| format!("{name}/{d}")),
        );
    }
    failures
}

/// Default export: every file byte for byte (binaries and hidden files included), and
/// graph, schema, journal and sessions equal as JSON, with no exceptions at all.
#[tokio::test]
async fn real_projects_round_trip_without_loss() {
    let failures = round_trip(&ExportOptions::default()).await;
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        summarize(&failures).join("\n")
    );
}

/// Rendering everything from the model (what an edited item goes through) must reproduce the
/// legacy data too. The only differences allowed are listed here, each with its reason.
#[tokio::test]
async fn real_projects_rendered_from_the_model_match_except_listed_defaults() {
    let failures = round_trip(&ExportOptions { verbatim: false }).await;
    let unexpected: Vec<String> = failures
        .into_iter()
        .filter(|d| !is_known_default(d))
        .collect();
    assert!(
        unexpected.is_empty(),
        "{} unexpected differences:\n{}",
        unexpected.len(),
        summarize(&unexpected).join("\n")
    );
}

/// Differences that exist only because the model fills in defaults the legacy file left out.
/// None of them changes what Python reads.
fn is_known_default(diff: &str) -> bool {
    let (location, message) = diff.split_once(": ").unwrap_or((diff, ""));
    // items the legacy file left without provenance get `{"criadoPor": "desconhecido"}`, the
    // block Python's own `completar_origem` writes; Python accepts it (absent only warns)
    if message == "extra in export"
        && (location.contains(".nos[") || location.contains(".arestas["))
    {
        return location.ends_with(".origem") || location.ends_with(".procedencia");
    }
    // schema.json: the model always has the lifecycle propagation settings and the synonym list
    (location.ends_with("schema.json.ciclo.propagacao")
        || location.ends_with("schema.json.ciclo.profundidadePropagacao")
        || location.ends_with("schema.json.sinonimos"))
        && message == "extra in export"
}

/// The Python validator says the same about the export of every real project as about the
/// original (whatever it said: the data may carry its own warnings).
#[tokio::test]
async fn python_validator_gives_the_same_verdict_on_the_export() {
    let work = tempfile::tempdir().unwrap();
    let store = open_store(work.path()).await;
    let validate = |root: &std::path::Path, name: &str| {
        let output = std::process::Command::new("python3")
            .arg(repo_root().join("scripts/kg.py"))
            .arg("validar")
            .env("KG_REPO", root)
            .env("KG_RAIZ", root)
            .env("KG_PROJETO", name)
            .env("HOME", root)
            .output()
            .expect("python3 is required");
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).to_string(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        )
    };
    for source in real_projects() {
        let name = source.file_name().unwrap().to_string_lossy().to_string();
        let original = work.path().join("original");
        copy_tree(&source, &original.join("data").join(&name));
        let translated = kg_legacy::translate_dir(&original.join("data").join(&name)).unwrap();
        kg_legacy::import(store.as_ref(), &name, translated, false)
            .await
            .unwrap();
        let exported = work.path().join("exported");
        kg_legacy::export(store.as_ref(), &name, &exported.join("data").join(&name))
            .await
            .unwrap();
        assert_eq!(
            validate(&exported, &name),
            validate(&original, &name),
            "{name}"
        );
    }
}
