//! Round trip over the versioned fixture `tests/fixtures/full`: a small project that exercises
//! every field and enum value the importer translates, plus hidden, binary, CRLF, empty,
//! non-UTF-8 and NUL-carrying files.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use kg_legacy::{ExportOptions, ImportState, import, import_state, translate_dir};
use serde_json::{Value, json};

fn fixture_copy(work: &Path) -> std::path::PathBuf {
    let copy = work.join("in/fx");
    copy_tree(&fixture_dir(), &copy);
    // transient files are created by the tools at run time, never versioned: add some here
    fs::write(copy.join("canvas/.canvas.lock"), "").unwrap();
    fs::write(copy.join(".graph-abc123.tmp"), "half written").unwrap();
    fs::create_dir_all(copy.join("diario")).unwrap();
    fs::write(copy.join("diario/.diario.lock"), "").unwrap();
    fs::create_dir_all(copy.join(".transacao")).unwrap();
    fs::write(copy.join(".transacao/commit.tmp"), "{}").unwrap();
    fs::write(copy.join(".normativo.lock"), "").unwrap();
    copy
}

async fn round_trip(options: &ExportOptions) -> Vec<String> {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    let store = open_store(work.path()).await;
    import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), false)
        .await
        .unwrap();
    let out = work.path().join("out/fx");
    let report = kg_legacy::export_with(store.as_ref(), "fx", &out, options)
        .await
        .unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    compare_dirs(&copy, &out)
}

#[tokio::test]
async fn fixture_round_trips_exactly() {
    let diffs = round_trip(&ExportOptions::default()).await;
    assert!(diffs.is_empty(), "{}", summarize(&diffs).join("\n"));
}

/// Everything rendered from the model (what an edited item goes through). The only differences
/// allowed are the two items the fixture deliberately leaves without provenance, which come back
/// with Python's own `{"criadoPor": "desconhecido"}` block.
#[tokio::test]
async fn fixture_rendered_from_the_model_matches() {
    let diffs = round_trip(&ExportOptions { verbatim: false }).await;
    let is_completed_provenance = |d: &String| {
        d.ends_with(": extra in export")
            && ((d.starts_with("graph.json.nos[") && d.contains("].origem:"))
                || (d.starts_with("graph.json.arestas[") && d.contains("].procedencia:")))
    };
    let (completed, unexpected): (Vec<_>, Vec<_>) =
        diffs.into_iter().partition(is_completed_provenance);
    assert_eq!(completed.len(), 2, "{completed:?}");
    assert!(
        unexpected.is_empty(),
        "{}",
        summarize(&unexpected).join("\n")
    );
}

/// A journal file whose lines are not in chronological order (hand edited, merged) keeps its
/// order and its odd lines when nothing was changed.
#[tokio::test]
async fn journal_files_keep_line_order_and_unknown_fields() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    fs::write(
        copy.join("diario/2026-12.jsonl"),
        concat!(
            "{\"em\":\"2026-12-05T00:00:00Z\",\"operacao\":\"criar\",\"id\":\"modulo:m\",\"natureza\":\"no\",\"extraDesconhecido\":{\"type\":\"x\"}}\n",
            "{\"em\":\"2026-12-01T00:00:00Z\",\"operacao\":\"atualizar\",\"id\":\"modulo:m\",\"natureza\":\"no\"}\n",
            "{\"em\":\"2026-12-05T00:00:00Z\",\"operacao\":\"criar\",\"id\":\"modulo:m\",\"natureza\":\"no\",\"extraDesconhecido\":{\"type\":\"x\"}}\n",
        ),
    )
    .unwrap();
    let store = open_store(work.path()).await;
    import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), false)
        .await
        .unwrap();
    let out = work.path().join("out/fx");
    kg_legacy::export(store.as_ref(), "fx", &out).await.unwrap();
    let diffs = compare_dirs(&copy, &out);
    assert!(diffs.is_empty(), "{}", summarize(&diffs).join("\n"));
}

#[test]
fn fixture_covers_every_translated_value() {
    let graph: Value =
        serde_json::from_str(&fs::read_to_string(fixture_dir().join("graph.json")).unwrap())
            .unwrap();
    let nodes = graph["nos"].as_array().unwrap();
    let edges = graph["arestas"].as_array().unwrap();
    let distinct = |items: &[Value], key: &str| {
        let mut seen: Vec<String> = items
            .iter()
            .filter_map(|n| n[key].as_str().map(str::to_string))
            .collect();
        seen.sort();
        seen.dedup();
        seen
    };
    assert_eq!(distinct(nodes, "tipo").len(), 13);
    assert_eq!(distinct(edges, "tipo").len(), 14);
    let statuses: Vec<String> = nodes
        .iter()
        .filter_map(|n| n["ciclo"]["status"].as_str().map(str::to_string))
        .collect();
    for status in ["ativo", "vencido", "suspeito", "obsoleto"] {
        assert!(statuses.iter().any(|s| s == status), "{status}");
    }
    let text = graph.to_string();
    for needle in [
        "inalterado",
        "alterado",
        "invalido",
        "criado",
        "distinto",
        "fonte alterada",
        "revalidado alterado",
        "revalidado invalido",
        "conteúdo atualizado",
        "dependencia: ",
        "titulo-anterior",
        "expansao-de-sigla",
        "sigla",
        "declarado",
        "inferido",
        "nenhum",
        "naoCommitado",
        "linhas",
        "fundidoEm",
        "consolidadoEm",
        "distintoDe",
        "medicoes",
        "apelidosRejeitados",
        "sessaoAtualizacao",
        "encerradaEm",
        "sessaoEncerramento",
        "task-t-1",
        "tarefa-t-fechada",
        "\"extraido\"",
        "\"url\"",
        "conversa",
        "pesquisa",
    ] {
        assert!(text.contains(needle), "fixture lacks {needle}");
    }
    let journal = fs::read_to_string(fixture_dir().join("diario/2026-11.jsonl")).unwrap();
    for needle in [
        "criar",
        "ligar",
        "atualizar",
        "registrar",
        "revalidar",
        "manutencao",
        "obsoletar",
        "remover",
        "fundir",
        "retipar",
        "\"aresta\"",
        "\"canvas\"",
        "campos",
        "tarefa",
        "resultado",
    ] {
        assert!(journal.contains(needle), "journal lacks {needle}");
    }
}

#[tokio::test]
async fn every_file_is_a_document_except_the_transient_ones() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    let t = translate_dir(&copy).unwrap();
    assert!(
        t.warnings.iter().all(|w| !w.starts_with("skipped ")),
        "{:?}",
        t.warnings
    );
    let ids: Vec<&str> = t.documents.iter().map(|d| d.1.as_str()).collect();
    for expected in [
        ".raiz",
        "canvas/.revisoes/exemplo/1.json",
        "changes/c-1/.openspec.yaml",
        "changes/archive/.gitkeep",
        "specs/.historico/modelo/1.toon",
        ".semantica/padrao.jsonl",
        ".uso/uso.jsonl",
        "changes/c-1/evidencias/captura.png",
        "notas/com-nul.dat",
        "notas/latin1.txt",
        "notas/vazio.txt",
        "diario/2026-11.jsonl",
        "sessoes.jsonl",
        "notas/espacos e acentuação.md",
    ] {
        assert!(ids.contains(&expected), "{expected} not imported: {ids:?}");
    }
    for transient in [
        "canvas/.canvas.lock",
        ".graph-abc123.tmp",
        "diario/.diario.lock",
        ".transacao/commit.tmp",
        ".normativo.lock",
    ] {
        assert!(!ids.contains(&transient), "{transient} imported");
    }
    let binary: Vec<&str> = t
        .documents
        .iter()
        .filter(|d| d.2 == kg_legacy::BINARY_CONTENT_TYPE)
        .map(|d| d.1.as_str())
        .collect();
    assert_eq!(
        binary,
        [
            "changes/c-1/evidencias/captura.png",
            "changes/c-1/evidencias/saida.json.gz",
            "notas/com-nul.dat",
            "notas/latin1.txt"
        ]
    );
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_are_reported_and_never_followed() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    let secret = work.path().join("secret.txt");
    fs::write(&secret, "outside the project").unwrap();
    std::os::unix::fs::symlink(&secret, copy.join("notas/link-file.txt")).unwrap();
    std::os::unix::fs::symlink(work.path(), copy.join("notas/link-dir")).unwrap();
    std::os::unix::fs::symlink("nowhere", copy.join("notas/dangling")).unwrap();
    let t = translate_dir(&copy).unwrap();
    assert!(
        t.documents
            .iter()
            .all(|d| !d.1.contains("link-") && !d.1.contains("dangling"))
    );
    assert!(
        t.documents
            .iter()
            .all(|d| !d.3.contains("outside the project"))
    );
    let skipped: Vec<_> = t
        .warnings
        .iter()
        .filter(|w| w.contains("symlink"))
        .collect();
    assert_eq!(skipped.len(), 3, "{skipped:?}");
}

#[tokio::test]
async fn names_that_cannot_be_written_back_are_skipped_loudly() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    fs::write(copy.join("notas/a:b.txt"), "colon").unwrap();
    fs::write(copy.join("notas/a\\b.txt"), "backslash").unwrap();
    fs::write(copy.join("id-map"), "reserved").unwrap();
    let t = translate_dir(&copy).unwrap();
    assert_eq!(
        t.warnings
            .iter()
            .filter(|w| w.starts_with("skipped "))
            .count(),
        3,
        "{:?}",
        t.warnings
    );
    // and the export of what was imported still works
    let store = open_store(work.path()).await;
    import(store.as_ref(), "fx", t, false).await.unwrap();
    kg_legacy::export(store.as_ref(), "fx", &work.path().join("out"))
        .await
        .unwrap();
}

#[tokio::test]
async fn replace_is_idempotent_and_only_adds_what_is_new() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    let store = open_store(work.path()).await;
    let first = import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), false)
        .await
        .unwrap();
    assert!(first.journal_added > 0 && first.sessions_added == 2);
    let snapshot = |project: &str| {
        let store = store.clone();
        let project = project.to_string();
        async move {
            let (graph, revision) = store.load_graph(&project).await.unwrap();
            let journal = store.journal_range(&project, None, None).await.unwrap();
            let sessions = store.sessions(&project, u32::MAX).await.unwrap();
            let mut documents = Vec::new();
            for meta in store.list_documents(&project, None).await.unwrap() {
                let body = store
                    .get_document(&project, &meta.kind, &meta.id)
                    .await
                    .unwrap()
                    .unwrap()
                    .body;
                documents.push((meta.kind, meta.id, meta.content_type, body));
            }
            (graph, revision, journal, sessions, documents)
        }
    };
    let before = snapshot("fx").await;
    for _ in 0..2 {
        let again = import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), true)
            .await
            .unwrap();
        assert_eq!(
            (
                again.journal_added,
                again.sessions_added,
                again.documents_removed
            ),
            (0, 0, 0)
        );
        let now = snapshot("fx").await;
        assert_eq!(now.0, before.0, "graph changed");
        assert_eq!(now.1, before.1, "revision changed");
        assert_eq!(now.2, before.2, "journal changed");
        assert_eq!(now.3, before.3, "sessions changed");
        assert_eq!(now.4, before.4, "documents changed");
    }

    // the directory moves on: a changed file, a removed file, one more journal line, one more session
    fs::write(copy.join("notas/crlf.txt"), "novo\n").unwrap();
    fs::remove_file(copy.join("notas/vazio.txt")).unwrap();
    let mut journal = fs::read_to_string(copy.join("diario/2026-12.jsonl")).unwrap();
    journal.push_str("{\"em\":\"2026-12-03T00:00:00Z\",\"operacao\":\"criar\",\"id\":\"conceito:novo\",\"natureza\":\"no\"}\n");
    fs::write(copy.join("diario/2026-12.jsonl"), journal).unwrap();
    let mut sessions = fs::read_to_string(copy.join("sessoes.jsonl")).unwrap();
    sessions.push_str("{\"em\":\"2026-12-04T00:00:00Z\",\"autor\":\"x\",\"host\":null,\"sessao\":null,\"motivo\":\"m\"}\n");
    fs::write(copy.join("sessoes.jsonl"), sessions).unwrap();
    for _ in 0..2 {
        let report = import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), true)
            .await
            .unwrap();
        let (_, _, journal, sessions, documents) = snapshot("fx").await;
        assert_eq!(journal.len(), before.2.len() + 1);
        assert_eq!(sessions.len(), before.3.len() + 1);
        assert!(!documents.iter().any(|d| d.1 == "notas/vazio.txt"));
        assert_eq!(
            documents
                .iter()
                .find(|d| d.1 == "notas/crlf.txt")
                .unwrap()
                .3,
            "novo\n"
        );
        let _ = report;
    }
    // the export reflects the new directory exactly
    let out = work.path().join("out/fx");
    kg_legacy::export(store.as_ref(), "fx", &out).await.unwrap();
    let diffs = compare_dirs(&copy, &out);
    assert!(diffs.is_empty(), "{}", summarize(&diffs).join("\n"));
    assert_eq!(
        import_state(store.as_ref(), "fx").await.unwrap(),
        ImportState::Complete {
            version: kg_legacy::IMPORT_VERSION
        }
    );
    assert!(matches!(
        import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), false).await,
        Err(kg_legacy::ImportError::Exists(_))
    ));
}

#[tokio::test]
async fn id_map_is_complete_and_queryable() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_copy(work.path());
    let store = open_store(work.path()).await;
    import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), false)
        .await
        .unwrap();
    let ids = kg_legacy::IdMap::load(store.as_ref(), "fx").await.unwrap();
    let (graph, _) = store.load_graph("fx").await.unwrap();
    assert_eq!(ids.len(), graph.nodes.len() + graph.edges.len());
    let original: Value =
        serde_json::from_str(&fs::read_to_string(copy.join("graph.json")).unwrap()).unwrap();
    let mut legacy_ids: Vec<&str> = original["nos"]
        .as_array()
        .unwrap()
        .iter()
        .chain(original["arestas"].as_array().unwrap())
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    legacy_ids.sort();
    for legacy in legacy_ids {
        let current = kg_legacy::resolve_legacy_id(store.as_ref(), "fx", legacy)
            .await
            .unwrap();
        assert!(
            graph.nodes.iter().any(|n| n.id == current)
                || graph.edges.iter().any(|e| e.id == current),
            "{legacy} -> {current} is not in the graph"
        );
        assert_eq!(
            kg_legacy::legacy_id(store.as_ref(), "fx", &current)
                .await
                .unwrap(),
            legacy
        );
    }
    assert_eq!(
        ids.current("decisao:decisao-exemplo"),
        "decision:decisao-exemplo"
    );
    assert_eq!(
        ids.legacy("module:modulo-exemplo|part-of|concept:conceito-exemplo"),
        "modulo:modulo-exemplo|parte-de|conceito:conceito-exemplo"
    );
    assert!(matches!(
        kg_legacy::resolve_legacy_id(store.as_ref(), "nope", "x").await,
        Err(kg_legacy::ImportError::Store(_))
    ));
    let _ = json!(null);
}
