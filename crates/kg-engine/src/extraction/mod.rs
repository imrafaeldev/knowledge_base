//! Code extractors: they read a repository and report the entities and links it implies
//! (HTTP routes, Kafka topics, SQL migrations). Pure readers: persisting is up to the caller.

pub mod contract;
pub mod go_routes;
pub mod kafka_topics;
pub mod lexicon;
pub mod sql_migrations;
