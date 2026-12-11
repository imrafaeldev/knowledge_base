//! Contract tests run against every configured backend: in-memory SQLite always, a temp SQLite
//! file always, Postgres when `KG_TEST_POSTGRES_URL` is set and Turso when `KG_TEST_TURSO_URL` is.

use kg_core::ops::{self, Ctx, NewEdge, NewNode};
use kg_core::sources::parse_short;
use kg_core::{Actor, ChangeSet, Graph, JournalEntry, Schema, SessionRecord, time};
use kg_store::{OpenOptions, Store, StoreError, open};
use tokio::sync::OnceCell;

async fn contract(store: std::sync::Arc<dyn Store>, project: &str) {
    let schema = Schema::default();
    let p = store
        .create_project(project, Some("/tmp"), &schema)
        .await
        .unwrap();
    assert_eq!(p.revision, 0);
    assert!(matches!(
        store.create_project(project, None, &schema).await,
        Err(StoreError::ProjectExists(_))
    ));
    assert_eq!(store.get_schema(project).await.unwrap(), schema);

    let (before, rev) = store.load_graph(project).await.unwrap();
    assert_eq!((before.nodes.len(), rev), (0, 0));
    let mut g: Graph = before.clone();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("lib.rs"), "fn main() {}\n").unwrap();
    let ctx = Ctx {
        schema: &schema,
        root: dir.path(),
        now: time::now(),
        actor: Actor::new("test", Some("s-1".into())),
        secret_confirmed: false,
    };
    let mk = |title: &str| NewNode {
        kind: "module".into(),
        title: title.into(),
        summary: "summary".into(),
        sources: vec![parse_short("code:workspace:lib.rs:1").unwrap()],
        ..Default::default()
    };
    let a = ops::add_node(&mut g, mk("Ação A"), &ctx).unwrap();
    let b = ops::add_node(&mut g, mk("B"), &ctx).unwrap();
    ops::link(
        &mut g,
        NewEdge {
            from: a.id.clone(),
            kind: "calls".into(),
            to: b.id.clone(),
            description: "a calls b".into(),
            ..Default::default()
        },
        &ctx,
    )
    .unwrap();
    ops::open_task(&mut g, "Task One", &ctx).unwrap();
    let cs = ChangeSet::between(&before, &g);
    assert_eq!(
        (
            cs.upsert_nodes.len(),
            cs.upsert_edges.len(),
            cs.upsert_tasks.len()
        ),
        (2, 1, 1)
    );
    let journal = vec![JournalEntry {
        at: ctx.now,
        operation: "create".into(),
        id: a.id.clone(),
        nature: "node".into(),
        by: Some("test".into()),
        session: None,
        task: Some("task-one".into()),
        extra: Default::default(),
    }];
    assert_eq!(store.commit(project, 0, &cs, &journal).await.unwrap(), 1);
    // stale revision is rejected and nothing is written
    assert!(matches!(
        store.commit(project, 0, &cs, &[]).await,
        Err(StoreError::Conflict { .. })
    ));

    let (loaded, rev) = store.load_graph(project).await.unwrap();
    assert_eq!(rev, 1);
    assert_eq!(loaded.nodes.len(), 2);
    assert_eq!(loaded.node(&a.id).unwrap(), g.node(&a.id).unwrap());
    assert_eq!(loaded.edges, g.edges);
    assert_eq!(loaded.tasks, g.tasks);
    assert_eq!(store.journal(project, 10).await.unwrap(), journal);
    let citing = store
        .items_citing(project, Some("workspace"), "lib.rs")
        .await
        .unwrap();
    assert_eq!(citing.len(), 2);

    // delete
    let mut g2 = loaded.clone();
    g2.edges.clear();
    let cs = ChangeSet::between(&loaded, &g2);
    assert_eq!(cs.delete_edges.len(), 1);
    store.commit(project, 1, &cs, &[]).await.unwrap();
    assert!(store.load_graph(project).await.unwrap().0.edges.is_empty());

    store
        .append_session(
            project,
            &SessionRecord {
                at: ctx.now,
                author: Some("x".into()),
                host: None,
                session: None,
                reason: Some("nothing".into()),
                extra: Default::default(),
            },
        )
        .await
        .unwrap();
    assert_eq!(store.sessions(project, 5).await.unwrap().len(), 1);

    store
        .put_document(project, "canvas", "c1", "application/json", "{\"a\":1}")
        .await
        .unwrap();
    store
        .put_document(project, "canvas", "c1", "application/json", "{\"a\":2}")
        .await
        .unwrap();
    assert_eq!(
        store
            .get_document(project, "canvas", "c1")
            .await
            .unwrap()
            .unwrap()
            .body,
        "{\"a\":2}"
    );
    assert_eq!(
        store
            .list_documents(project, Some("canvas"))
            .await
            .unwrap()
            .len(),
        1
    );
    store.set_root(project, None).await.unwrap();
    assert_eq!(
        store.get_project(project).await.unwrap().unwrap().root,
        None
    );
    assert!(
        store
            .list_projects()
            .await
            .unwrap()
            .iter()
            .any(|p| p.name == project)
    );
}

async fn concurrent_writers(url: &str, project: &str, options: OpenOptions) {
    let first = open(url, options.clone()).await.unwrap();
    let second = open(url, options).await.unwrap();
    first
        .create_project(project, None, &Schema::default())
        .await
        .unwrap();
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(3));
    let a = {
        let store = first.clone();
        let barrier = barrier.clone();
        let project = project.to_string();
        tokio::spawn(async move {
            barrier.wait().await;
            store.commit(&project, 0, &ChangeSet::default(), &[]).await
        })
    };
    let b = {
        let store = second.clone();
        let barrier = barrier.clone();
        let project = project.to_string();
        tokio::spawn(async move {
            barrier.wait().await;
            store.commit(&project, 0, &ChangeSet::default(), &[]).await
        })
    };
    barrier.wait().await;
    let (a, b) = (a.await.unwrap(), b.await.unwrap());
    let committed = usize::from(matches!(&a, Ok(1))) + usize::from(matches!(&b, Ok(1)));
    assert_eq!(
        committed, 1,
        "exactly one writer should commit: {a:?}, {b:?}"
    );
    for result in [a, b] {
        if !matches!(&result, Ok(1)) {
            assert!(
                matches!(&result, Err(StoreError::Conflict { .. })),
                "{result:?}"
            );
        }
    }
    assert_eq!(
        first.get_project(project).await.unwrap().unwrap().revision,
        1
    );
}

#[tokio::test]
async fn sqlite_memory() {
    let store = open(":memory:", OpenOptions::default()).await.unwrap();
    assert_eq!(store.backend(), "sqlite");
    store.migrate().await.unwrap(); // idempotent
    contract(store, "demo").await;
}

#[tokio::test]
async fn sqlite_file() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite:{}", dir.path().join("nested/kg.db").display());
    contract(open(&url, OpenOptions::default()).await.unwrap(), "demo").await;
    // reopening keeps data and does not re-run migrations
    let again = open(&url, OpenOptions::default()).await.unwrap();
    assert_eq!(again.load_graph("demo").await.unwrap().1, 2);
}

#[tokio::test]
async fn concurrent_sqlite_writers_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite:{}", dir.path().join("concurrent.db").display());
    concurrent_writers(&url, &unique("sqlite-race"), OpenOptions::default()).await;
}

fn unique(prefix: &str) -> String {
    format!(
        "{prefix}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

async fn ensure_migrated(url: &str, options: OpenOptions, ready: &'static OnceCell<()>) {
    ready
        .get_or_init(|| async move {
            let _ = open(url, options).await.expect("test database migrates");
        })
        .await;
}

static POSTGRES_READY: OnceCell<()> = OnceCell::const_new();
static TURSO_READY: OnceCell<()> = OnceCell::const_new();

#[tokio::test]
async fn postgres_when_configured() {
    let Ok(url) = std::env::var("KG_TEST_POSTGRES_URL") else {
        return;
    };
    ensure_migrated(&url, OpenOptions::default(), &POSTGRES_READY).await;
    contract(
        open(&url, OpenOptions::default()).await.unwrap(),
        &unique("pg"),
    )
    .await;
}

#[tokio::test]
async fn concurrent_postgres_writers_when_configured() {
    let Ok(url) = std::env::var("KG_TEST_POSTGRES_URL") else {
        return;
    };
    ensure_migrated(&url, OpenOptions::default(), &POSTGRES_READY).await;
    concurrent_writers(&url, &unique("pg-race"), OpenOptions::default()).await;
}

#[tokio::test]
async fn turso_when_configured() {
    let Ok(url) = std::env::var("KG_TEST_TURSO_URL") else {
        return;
    };
    ensure_migrated(&url, OpenOptions::from_env(), &TURSO_READY).await;
    contract(
        open(&url, OpenOptions::from_env()).await.unwrap(),
        &unique("turso"),
    )
    .await;
}

#[tokio::test]
async fn concurrent_turso_writers_when_configured() {
    let Ok(url) = std::env::var("KG_TEST_TURSO_URL") else {
        return;
    };
    ensure_migrated(&url, OpenOptions::from_env(), &TURSO_READY).await;
    concurrent_writers(&url, &unique("turso-race"), OpenOptions::from_env()).await;
}
