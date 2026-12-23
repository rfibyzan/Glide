//! Glide's search engine: reads the index files the service writes and ranks
//! paths against a query. A port of the C# engine that must rank identically;
//! `tests/Glide.Parity` holds it to that.

pub mod constraints;
pub mod folders;
pub mod history;
pub mod index;
pub mod intent;
pub mod matcher;
pub mod priority;
pub mod query;
pub mod recent;
pub mod scorer;
pub mod settings;
pub mod text;
mod text_tables;
