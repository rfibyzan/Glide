//! Replays the cases `tests/Glide.Parity` recorded from the C# engine.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use glide_core::intent::{self, Intent, Kind};
use glide_core::settings::Settings;
use glide_core::{matcher, query, text};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    folders: Vec<String>,
    terms: Vec<TermCase>,
    matcher: Vec<MatcherCase>,
    intents: Vec<IntentCase>,
}

#[derive(Deserialize)]
struct TermCase {
    query: String,
    terms: Vec<String>,
}

#[derive(Deserialize)]
struct MatcherCase {
    pattern: String,
    candidate: String,
    score: Option<i32>,
    positions: Vec<u32>,
}

#[derive(Deserialize)]
struct IntentCase {
    query: String,
    kind: String,
    text: String,
    filter: Option<String>,
    url: Option<String>,
    folder: Option<String>,
    constraints: Option<ConstraintCase>,
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct ConstraintCase {
    folders_only: bool,
    files_only: bool,
    extensions: Vec<String>,
    scope: Option<String>,
}

static CASES: LazyLock<Cases> = LazyLock::new(|| {
    let json = std::fs::read(shared("cases.json")).expect("run tests/Glide.Parity first");
    serde_json::from_slice(&json).expect("cases.json")
});

fn shared(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../parity").join(name)
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn parse(query: &str) -> Intent {
    let settings = Settings::default();
    let known = |path: &str| {
        CASES
            .folders
            .iter()
            .any(|folder| text::eq_ignore_case(folder.trim_end_matches('\\'), path.trim_end_matches('\\')))
    };

    intent::parse(query, &settings.search_filters, &settings.web_searches, &known)
}

#[test]
fn term_cases() {
    for case in &CASES.terms {
        assert_eq!(query::parse(&case.query), case.terms, "{:?}", case.query);
    }
}

#[test]
fn matcher_cases() {
    assert!(CASES.matcher.len() > 400);

    for case in &CASES.matcher {
        let (pattern, candidate) = (units(&case.pattern), units(&case.candidate));
        let label = format!("{:?} in {:?}", case.pattern, case.candidate);

        assert_eq!(matcher::score(&pattern, &candidate), case.score, "{label}");
        assert_eq!(matcher::positions(&pattern, &candidate), case.positions, "{label}");

        if case.pattern.is_ascii() && case.candidate.is_ascii() {
            let bytes = matcher::score_bytes(case.pattern.as_bytes(), case.candidate.as_bytes());
            assert_eq!(bytes, case.score, "as bytes: {label}");
        }
    }
}

#[test]
fn intent_cases() {
    for case in &CASES.intents {
        let intent = parse(&case.query);
        let kind = match intent.kind {
            Kind::Search => "Search",
            Kind::Browse => "Browse",
            Kind::Web => "Web",
        };
        let constraints = intent.constraints.as_ref().map(|rules| ConstraintCase {
            folders_only: rules.folders_only(),
            files_only: rules.files_only(),
            extensions: rules.extensions().to_vec(),
            scope: rules.scope().map(str::to_owned),
        });

        assert_eq!(kind, case.kind, "{:?}", case.query);
        assert_eq!(intent.text, case.text, "{:?}", case.query);
        assert_eq!(intent.filter_name, case.filter, "{:?}", case.query);
        assert_eq!(intent.web_url, case.url, "{:?}", case.query);
        assert_eq!(intent.folder, case.folder, "{:?}", case.query);
        assert_eq!(constraints, case.constraints, "{:?}", case.query);
    }
}
