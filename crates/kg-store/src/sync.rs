//! Scope the optimistic guard and receipt to a single viewer operation, including
//! engine retries. An intervening write forces the caller to reconcile again.
use crate::sql::{Stmt, stmt};

#[derive(Clone)]
pub struct SyncWrite {
    pub id: String,
    pub digest: String,
    pub version: (i64, i64),
}

tokio::task_local! {
    pub static SYNC_WRITE: SyncWrite;
}

impl SyncWrite {
    pub(crate) fn guard(&self, project: &str, expected: i64, statements: &mut Vec<Stmt>) -> Stmt {
        statements.push(stmt(
            "INSERT INTO sync_operations(project,id,digest,revision,created) VALUES(?,?,?,?,?)",
            vec![
                project.into(),
                self.id.clone().into(),
                self.digest.clone().into(),
                (expected + 1).into(),
                kg_core::time::now().timestamp().into(),
            ],
        ));
        stmt(
            "UPDATE projects SET revision=revision+1 WHERE name=? AND revision=? AND revision=?
              AND COALESCE((SELECT generation FROM read_versions WHERE project=?),0)=?
              AND NOT EXISTS (SELECT 1 FROM sync_operations WHERE project=? AND id=?)",
            vec![
                project.into(),
                expected.into(),
                self.version.0.into(),
                project.into(),
                self.version.1.into(),
                project.into(),
                self.id.clone().into(),
            ],
        )
    }
}
