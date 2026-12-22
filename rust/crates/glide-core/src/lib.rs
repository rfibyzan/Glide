//! Glide's search engine: reads the index files the service writes and ranks
//! paths against a query. A port of the C# engine that must rank identically;
//! `tests/Glide.Parity` holds it to that.

pub mod text;
mod text_tables;
