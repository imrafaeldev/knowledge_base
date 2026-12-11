//! Domain core of the knowledge graph.
//!
//! Everything here is pure and storage-agnostic: the engine loads a project [`Graph`] from a
//! store, applies operations from [`ops`], and commits the resulting [`ChangeSet`].

pub mod aliases;
pub mod canvas_diff;
pub mod canvas_dsl;
pub mod canvas_markdown;
pub mod domains;
pub mod error;
pub mod lifecycle;
pub mod measurements;
pub mod merge;
pub mod model;
pub mod norms;
pub mod ops;
pub mod relations;
pub mod schema;
pub mod secrets;
pub mod similarity;
pub mod sources;
pub mod tasks;
pub mod text;
pub mod time;
pub mod toon;

pub use error::{KgError, Result};
pub use model::*;
pub use schema::Schema;
