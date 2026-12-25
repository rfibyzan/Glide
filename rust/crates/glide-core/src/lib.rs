//! Everything Glide works out without a window or a service: the index files,
//! the search over them, and the launcher's logic and settings. A port of
//! `Glide.Core` that must give the same answers; `tests/Glide.Parity` holds it
//! to that.

pub mod accent;
pub mod access;
pub mod browse;
pub mod calculator;
pub mod commands;
pub mod constraints;
pub mod drives;
pub mod editor;
pub mod folders;
pub mod index;
pub mod intent;
mod json;
pub mod list;
pub mod matcher;
pub mod motion;
pub mod palette;
pub mod path_list;
pub mod placement;
pub mod priority;
pub mod query;
pub mod reading;
pub mod recent;
mod replace;
pub mod scorer;
pub mod settings;
pub mod shortcut;
pub mod store;
pub mod text;
mod text_tables;
