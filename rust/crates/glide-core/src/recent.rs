//! Lifting what the user opened before above what they never did.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::constraints::Constraints;
use crate::priority::Priorities;
use crate::scorer::{SearchResult, Terms};
use crate::text;

/// Added for the last thing opened, less for each older one.
const MAX_BOOST: i32 = 300;
const MIN_BOOST: i32 = 100;
const STEP: i32 = 5;

/// Lifts the results found in `recent` (most recent first), adds the matching
/// ones the index did not return, and keeps the best `limit`. Equal scores stay
/// in the order the index gave them.
pub fn apply(
    results: Vec<SearchResult>,
    recent: &[String],
    query: &str,
    limit: usize,
    constraints: Option<&Constraints>,
    priorities: &Priorities,
) -> Vec<SearchResult> {
    if recent.is_empty() {
        return results;
    }

    let mut slots = HashMap::new();
    let mut opened = Vec::new();

    for (slot, path) in recent.iter().enumerate() {
        slots.entry(text::fold(path)).or_insert_with(|| {
            opened.push((slot, path));
            slot
        });
    }

    let mut seen = HashSet::new();
    let mut rows = results;

    for row in &mut rows {
        let path = text::fold(&row.path);

        if let Some(&slot) = slots.get(&path) {
            row.score += boost(slot);
        }

        seen.insert(path);
    }

    let terms = Terms::new(query);

    if !terms.is_empty() {
        for (slot, path) in opened {
            if seen.contains(&text::fold(path)) {
                continue;
            }

            let Some(score) = terms.score(path, priorities, i32::MIN) else {
                continue;
            };

            // A share is not looked up: a disconnected one would hold the
            // search until its timeout.
            let is_directory = path.ends_with('\\') || (!path.starts_with(r"\\") && Path::new(path).is_dir());

            if constraints.is_none_or(|rules| rules.accepts(path, is_directory)) {
                rows.push(SearchResult {
                    path: path.clone(),
                    is_directory,
                    score: score + boost(slot),
                    positions: terms.highlight(path),
                });
            }
        }
    }

    rows.sort_by_key(|row| Reverse(row.score));
    rows.truncate(limit);
    rows
}

fn boost(slot: usize) -> i32 {
    MIN_BOOST.max(MAX_BOOST - slot as i32 * STEP)
}
