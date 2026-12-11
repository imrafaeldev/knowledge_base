//! Normative domain: current specs, Changes, presentation, impact, conformance and classification (pure parts).
//!
//! Observed facts stay in the graph; what the product MUST do lives here, per project, as TOON documents
//! (`specs/<capability>.toon`, `changes/<id>/…`). Storage and transactions are the engine's.

pub mod classification;
pub mod conformance;
pub mod impact;
pub mod model;
pub mod presentation;
