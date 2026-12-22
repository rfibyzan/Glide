//! Splitting a query into terms.

use crate::text;

/// Lower-case terms in the order typed. Repeated terms are dropped: scoring one
/// twice would only inflate the score.
pub fn parse(query: &str) -> Vec<String> {
    let mut terms = Vec::new();

    if query.trim().is_empty() {
        return terms;
    }

    for token in query.split([' ', '\t', '\r', '\n']) {
        let term = text::lower(token);

        if !term.is_empty() && !terms.contains(&term) {
            terms.push(term);
        }
    }

    terms
}
