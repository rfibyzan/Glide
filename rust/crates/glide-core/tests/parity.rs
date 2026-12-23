//! Replays the cases `tests/Glide.Parity` recorded from the C# engine.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;

use glide_core::index::search;
use glide_core::intent::{self, Intent, Kind};
use glide_core::priority::Priorities;
use glide_core::scorer::SearchResult;
use glide_core::settings::{FileSearch, Settings};
use glide_core::{matcher, query, recent, text};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    priorities: PriorityCase,
    folders: Vec<String>,
    terms: Vec<TermCase>,
    matcher: Vec<MatcherCase>,
    intents: Vec<IntentCase>,
    searches: Vec<SearchCase>,
    recent: Vec<String>,
    boosted: Vec<BoostedCase>,
}

#[derive(Deserialize)]
struct PriorityCase {
    high: Vec<String>,
    normal: Vec<String>,
    rarely: Vec<String>,
    excluded: Vec<String>,
}

#[derive(Deserialize)]
struct SearchCase {
    volumes: Vec<String>,
    query: String,
    limit: usize,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct BoostedCase {
    query: String,
    scan: usize,
    limit: usize,
    rows: Vec<Row>,
}

/// Path, score, whether it is a folder, highlighted positions.
type Row = (String, i32, bool, Vec<u32>);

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

fn priorities() -> Priorities {
    Priorities::new(&FileSearch {
        high_priority_paths: CASES.priorities.high.clone(),
        normal_priority_paths: CASES.priorities.normal.clone(),
        rarely_used_paths: CASES.priorities.rarely.clone(),
        do_not_index_paths: CASES.priorities.excluded.clone(),
        ..FileSearch::default()
    })
}

fn search(volumes: &[&str], query: &str, limit: usize) -> Vec<SearchResult> {
    let intent = parse(query);
    let indexes: Vec<_> = volumes.iter().map(|volume| shared(&format!("index-{volume}.gidx"))).collect();

    search::search(
        &indexes,
        &intent.text,
        limit,
        intent.constraints.as_ref(),
        &priorities(),
        &AtomicBool::new(false),
    )
    .expect("the shared index")
}

fn rows(results: Vec<SearchResult>) -> Vec<Row> {
    results.into_iter().map(|row| (row.path, row.score, row.is_directory, row.positions)).collect()
}

#[test]
fn search_cases() {
    assert!(CASES.searches.len() > 80);

    for case in &CASES.searches {
        let volumes: Vec<_> = case.volumes.iter().map(String::as_str).collect();
        assert_eq!(
            rows(search(&volumes, &case.query, case.limit)),
            case.rows,
            "{:?} in {volumes:?}",
            case.query
        );
    }
}

#[test]
fn recent_cases() {
    for case in &CASES.boosted {
        let intent = parse(&case.query);
        let boosted = recent::apply(
            search(&["c", "d"], &case.query, case.scan),
            &CASES.recent,
            &intent.text,
            case.limit,
            intent.constraints.as_ref(),
            &priorities(),
        );

        assert_eq!(rows(boosted), case.rows, "{:?}", case.query);
    }
}
