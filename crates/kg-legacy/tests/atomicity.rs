//! Interrupted imports, repairs, and databases imported by versions before the import metadata.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use common::*;
use kg_core::{ChangeSet, Graph, JournalEntry, Project, Schema, SessionRecord};
use kg_legacy::{ImportError, ImportState, import, import_state, translate_dir};
use kg_store::{Document, DocumentMeta, SourceRef, Store, StoreError};

/// Delegates to a real store and fails chosen calls once armed.
struct Faulty {
    inner: Arc<dyn Store>,
    fail_commit: AtomicBool,
    fail_session: AtomicBool,
}

impl Faulty {
    fn new(inner: Arc<dyn Store>) -> Self {
        Self {
            inner,
            fail_commit: AtomicBool::new(false),
            fail_session: AtomicBool::new(false),
        }
    }
}

fn boom() -> StoreError {
    StoreError::Backend("injected failure".into())
}

#[async_trait]
impl Store for Faulty {
    fn backend(&self) -> &'static str {
        self.inner.backend()
    }
    async fn migrate(&self) -> kg_store::Result<()> {
        self.inner.migrate().await
    }
    async fn list_projects(&self) -> kg_store::Result<Vec<Project>> {
        self.inner.list_projects().await
    }
    async fn get_project(&self, name: &str) -> kg_store::Result<Option<Project>> {
        self.inner.get_project(name).await
    }
    async fn create_project(
        &self,
        name: &str,
        root: Option<&str>,
        schema: &Schema,
    ) -> kg_store::Result<Project> {
        self.inner.create_project(name, root, schema).await
    }
    async fn set_root(&self, name: &str, root: Option<&str>) -> kg_store::Result<()> {
        self.inner.set_root(name, root).await
    }
    async fn get_schema(&self, project: &str) -> kg_store::Result<Schema> {
        self.inner.get_schema(project).await
    }
    async fn put_schema(&self, project: &str, schema: &Schema) -> kg_store::Result<()> {
        self.inner.put_schema(project, schema).await
    }
    async fn load_graph(&self, project: &str) -> kg_store::Result<(Graph, i64)> {
        self.inner.load_graph(project).await
    }
    async fn commit(
        &self,
        project: &str,
        expected_revision: i64,
        changes: &ChangeSet,
        journal: &[JournalEntry],
    ) -> kg_store::Result<i64> {
        if self.fail_commit.swap(false, Ordering::SeqCst) {
            return Err(boom());
        }
        self.inner
            .commit(project, expected_revision, changes, journal)
            .await
    }
    async fn journal(&self, project: &str, limit: u32) -> kg_store::Result<Vec<JournalEntry>> {
        self.inner.journal(project, limit).await
    }
    async fn journal_range(
        &self,
        project: &str,
        since: Option<kg_core::time::Timestamp>,
        until: Option<kg_core::time::Timestamp>,
    ) -> kg_store::Result<Vec<JournalEntry>> {
        self.inner.journal_range(project, since, until).await
    }
    async fn append_session(&self, project: &str, record: &SessionRecord) -> kg_store::Result<()> {
        if self.fail_session.swap(false, Ordering::SeqCst) {
            return Err(boom());
        }
        self.inner.append_session(project, record).await
    }
    async fn sessions(&self, project: &str, limit: u32) -> kg_store::Result<Vec<SessionRecord>> {
        self.inner.sessions(project, limit).await
    }
    async fn usage_add(
        &self,
        project: &str,
        day: &str,
        entries: &[kg_store::UsageEntry],
        keep_from_day: &str,
    ) -> kg_store::Result<()> {
        self.inner.usage_add(project, day, entries, keep_from_day).await
    }
    async fn usage_totals(&self, project: &str, from_day: &str) -> kg_store::Result<Vec<kg_store::UsageTotal>> {
        self.inner.usage_totals(project, from_day).await
    }
    async fn usage_reads_add(
        &self,
        project: &str,
        session: &str,
        day: &str,
        ids: &[String],
        keep_from_day: &str,
    ) -> kg_store::Result<()> {
        self.inner.usage_reads_add(project, session, day, ids, keep_from_day).await
    }
    async fn usage_reads(&self, project: &str, session: &str) -> kg_store::Result<Vec<String>> {
        self.inner.usage_reads(project, session).await
    }
    async fn usage_rating_add(
        &self,
        project: &str,
        at: kg_core::time::Timestamp,
        item_id: &str,
        body: &serde_json::Value,
    ) -> kg_store::Result<()> {
        self.inner.usage_rating_add(project, at, item_id, body).await
    }
    async fn usage_ratings(
        &self,
        project: &str,
        item_id: Option<&str>,
        limit: u32,
    ) -> kg_store::Result<Vec<serde_json::Value>> {
        self.inner.usage_ratings(project, item_id, limit).await
    }
    async fn items_citing(
        &self,
        project: &str,
        repo: Option<&str>,
        path: &str,
    ) -> kg_store::Result<Vec<SourceRef>> {
        self.inner.items_citing(project, repo, path).await
    }
    async fn put_document(
        &self,
        project: &str,
        kind: &str,
        id: &str,
        content_type: &str,
        body: &str,
    ) -> kg_store::Result<()> {
        self.inner
            .put_document(project, kind, id, content_type, body)
            .await
    }
    async fn get_document(
        &self,
        project: &str,
        kind: &str,
        id: &str,
    ) -> kg_store::Result<Option<Document>> {
        self.inner.get_document(project, kind, id).await
    }
    async fn list_documents(
        &self,
        project: &str,
        kind: Option<&str>,
    ) -> kg_store::Result<Vec<DocumentMeta>> {
        self.inner.list_documents(project, kind).await
    }
    async fn delete_document(&self, project: &str, kind: &str, id: &str) -> kg_store::Result<bool> {
        self.inner.delete_document(project, kind, id).await
    }
}

fn fixture_dir_copy(work: &std::path::Path) -> std::path::PathBuf {
    let copy = work.join("in/fx");
    copy_tree(&fixture_dir(), &copy);
    copy
}

#[tokio::test]
async fn a_failed_commit_leaves_no_graph_journal_or_document_and_is_repaired_by_replace() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_dir_copy(work.path());
    let faulty = Faulty::new(open_store(work.path()).await);
    faulty.fail_commit.store(true, Ordering::SeqCst);

    let error = import(&faulty, "fx", translate_dir(&copy).unwrap(), false)
        .await
        .unwrap_err();
    assert!(matches!(error, ImportError::Store(_)), "{error}");
    // nothing of the commit is there; the project is flagged, not silently half imported
    assert_eq!(
        import_state(&faulty, "fx").await.unwrap(),
        ImportState::Importing
    );
    let (graph, revision) = faulty.load_graph("fx").await.unwrap();
    assert!(graph.nodes.is_empty() && graph.edges.is_empty() && graph.tasks.is_empty());
    assert_eq!(revision, 0);
    assert!(
        faulty
            .journal_range("fx", None, None)
            .await
            .unwrap()
            .is_empty()
    );
    let documents = faulty.list_documents("fx", None).await.unwrap();
    assert_eq!(documents.len(), 1, "only the marker: {documents:?}");
    // sessions are written before the commit (the store has no wider transaction)
    assert_eq!(faulty.sessions("fx", 100).await.unwrap().len(), 2);

    // consumers are told, not handed a half project
    let out = work.path().join("out");
    assert!(matches!(
        kg_legacy::export(&faulty, "fx", &out).await,
        Err(ImportError::IncompleteImport(_))
    ));
    assert!(!out.exists());
    let again = import(&faulty, "fx", translate_dir(&copy).unwrap(), false).await;
    assert!(matches!(again, Err(ImportError::Exists(_))));

    // the repair finishes the job without duplicating the sessions that were already written
    let report = import(&faulty, "fx", translate_dir(&copy).unwrap(), true)
        .await
        .unwrap();
    assert_eq!(report.sessions_added, 0);
    assert_eq!(faulty.sessions("fx", 100).await.unwrap().len(), 2);
    assert_eq!(
        import_state(&faulty, "fx").await.unwrap(),
        ImportState::Complete {
            version: kg_legacy::IMPORT_VERSION
        }
    );
    let out = work.path().join("out/fx");
    kg_legacy::export(&faulty, "fx", &out).await.unwrap();
    let diffs = compare_dirs(&copy, &out);
    assert!(diffs.is_empty(), "{}", summarize(&diffs).join("\n"));
}

#[tokio::test]
async fn a_failure_while_writing_sessions_is_detected_and_repaired() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_dir_copy(work.path());
    let faulty = Faulty::new(open_store(work.path()).await);
    faulty.fail_session.store(true, Ordering::SeqCst);
    assert!(
        import(&faulty, "fx", translate_dir(&copy).unwrap(), false)
            .await
            .is_err()
    );
    assert_eq!(
        import_state(&faulty, "fx").await.unwrap(),
        ImportState::Importing
    );
    import(&faulty, "fx", translate_dir(&copy).unwrap(), true)
        .await
        .unwrap();
    assert_eq!(faulty.sessions("fx", 100).await.unwrap().len(), 2);
    assert_eq!(
        faulty.journal_range("fx", None, None).await.unwrap().len(),
        30 + 2
    );
}

#[tokio::test]
async fn a_failed_replace_commit_keeps_the_previous_graph_and_marks_the_project() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_dir_copy(work.path());
    let faulty = Faulty::new(open_store(work.path()).await);
    import(&faulty, "fx", translate_dir(&copy).unwrap(), false)
        .await
        .unwrap();
    let (before, revision) = faulty.load_graph("fx").await.unwrap();

    std::fs::write(copy.join("notas/crlf.txt"), "changed\n").unwrap();
    faulty.fail_commit.store(true, Ordering::SeqCst);
    assert!(
        import(&faulty, "fx", translate_dir(&copy).unwrap(), true)
            .await
            .is_err()
    );
    let (after, revision_after) = faulty.load_graph("fx").await.unwrap();
    assert_eq!((after, revision_after), (before, revision));
    assert_eq!(
        faulty
            .get_document("fx", "legacy/notas", "notas/crlf.txt")
            .await
            .unwrap()
            .map(|d| d.body),
        Some("linha 1\r\nlinha 2\r\n".to_string())
    );
    assert_eq!(
        import_state(&faulty, "fx").await.unwrap(),
        ImportState::Importing
    );
    import(&faulty, "fx", translate_dir(&copy).unwrap(), true)
        .await
        .unwrap();
    assert_eq!(
        import_state(&faulty, "fx").await.unwrap(),
        ImportState::Complete {
            version: kg_legacy::IMPORT_VERSION
        }
    );
}

/// A database imported before the metadata existed: no `legacy/import-meta`, no raw journal and
/// session snapshots, an id map with only the ids that changed, and binary, hidden and symlinked
/// files never stored.
async fn old_import(work: &std::path::Path, copy: &std::path::Path) -> Arc<dyn Store> {
    let store = open_store(work).await;
    import(store.as_ref(), "fx", translate_dir(copy).unwrap(), false)
        .await
        .unwrap();
    let mut cs = ChangeSet::default();
    for meta in store.list_documents("fx", None).await.unwrap() {
        let hidden = meta.id.split('/').any(|part| part.starts_with('.')) && meta.id != ".raiz";
        let old = (meta.kind == "legacy"
            && matches!(meta.id.as_str(), "import-meta" | "sessoes.jsonl"))
            || meta.kind == "legacy/diario"
            || meta.content_type == kg_legacy::BINARY_CONTENT_TYPE
            || hidden;
        if old {
            cs.delete_documents.push((meta.kind, meta.id));
        }
    }
    let (_, revision) = store.load_graph("fx").await.unwrap();
    let ids = kg_legacy::IdMap::load(store.as_ref(), "fx").await.unwrap();
    let changed: std::collections::BTreeMap<String, String> = ids
        .entries()
        .filter(|(legacy, current)| legacy != current)
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    cs.put_documents.push(kg_core::DocumentWrite {
        kind: "legacy".into(),
        id: "id-map".into(),
        content_type: "application/json".into(),
        body: serde_json::to_string_pretty(&changed).unwrap(),
    });
    store.commit("fx", revision, &cs, &[]).await.unwrap();
    store
}

#[tokio::test]
async fn databases_imported_before_the_metadata_still_export_with_a_warning() {
    let work = tempfile::tempdir().unwrap();
    let copy = fixture_dir_copy(work.path());
    let store = old_import(work.path(), &copy).await;
    assert_eq!(
        import_state(store.as_ref(), "fx").await.unwrap(),
        ImportState::Unknown
    );

    let out = work.path().join("out/fx");
    let report = kg_legacy::export(store.as_ref(), "fx", &out).await.unwrap();
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(report.warnings[0].contains("no import metadata"));
    // what the old import kept is intact; graph, schema, journal and sessions are rebuilt from
    // the model, so only the documented defaults and the files it never stored differ
    let diffs = compare_dirs(&copy, &out);
    let missing: Vec<&String> = diffs
        .iter()
        .filter(|d| d.ends_with(": not exported"))
        .collect();
    assert!(
        !missing.is_empty(),
        "the old import did not keep binaries or hidden files"
    );
    let others: Vec<&String> = diffs
        .iter()
        .filter(|d| !d.ends_with(": not exported"))
        .collect();
    assert!(
        others.iter().all(|d| {
            d.contains(".origem")
                || d.contains(".procedencia")
                || d.contains("diario/2026-12.jsonl") // CRLF/blank lines carry no data
        }),
        "{}",
        summarize(&diffs).join("\n")
    );
    // ids still resolve through the rules for everything the old map lacks
    let ids = kg_legacy::IdMap::load(store.as_ref(), "fx").await.unwrap();
    assert_eq!(ids.legacy("module:modulo-exemplo"), "modulo:modulo-exemplo");

    // importing again with --replace upgrades it in place: metadata and every file come back
    let upgraded = import(store.as_ref(), "fx", translate_dir(&copy).unwrap(), true)
        .await
        .unwrap();
    assert_eq!(upgraded.sessions_added, 0, "sessions are not duplicated");
    assert_eq!(
        upgraded.journal_added, 0,
        "journal entries are not duplicated"
    );
    assert_eq!(
        import_state(store.as_ref(), "fx").await.unwrap(),
        ImportState::Complete {
            version: kg_legacy::IMPORT_VERSION
        }
    );
    let out = work.path().join("out2/fx");
    let report = kg_legacy::export(store.as_ref(), "fx", &out).await.unwrap();
    assert!(report.warnings.is_empty());
    let diffs = compare_dirs(&copy, &out);
    assert!(diffs.is_empty(), "{}", summarize(&diffs).join("\n"));
}
