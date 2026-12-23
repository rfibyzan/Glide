//! Glide in one executable: the launcher, the index service, and commands for a
//! terminal. The same as `glide.exe`, which is the version in C#.
#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use glide_core::index::{file, search};
use glide_core::path_list::PathList;
use glide_core::priority::Priorities;
use glide_core::settings::{FileSearch, Settings};
use glide_core::{folders, intent, recent};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

const USAGE: &str = "\
glide-rs --search <query>        search the installed indexes as the window does
glide-rs --index-info <index>
glide-rs --index-bench <index file or folder> [--query <text>] [--iterations <n>] [--warmup <n>] [--repeats <n>] [--budget-ms <n>]
glide-rs --explorer-tabs         the folders open in Explorer, as Glide sees them
glide-rs --dialog-probe          the dialogs on screen, and which of them Glide can use";

/// What prints something, besides the commands for the service.
const PRINTING: [&str; 8] =
    ["--search", "--index-info", "--index-bench", "--explorer-tabs", "--dialog-probe", "--help", "-h", "/?"];

const RESULT_LIMIT: usize = 50;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let args = Args(std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect());
    let is_for_service = args.0.first().is_some_and(|arg| arg.starts_with("--service-"));

    if is_for_service || PRINTING.iter().any(|name| args.has(name)) {
        // A program with windows has no terminal of its own.
        // SAFETY: at worst there is none to use.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }

    if let Some(code) = glide_service::run(&args.0) {
        return code;
    }

    let outcome = if let Some(query) = args.value("--search") {
        run_search(query)
    } else if let Some(index) = args.value("--index-info") {
        run_info(Path::new(index))
    } else if let Some(index) = args.value("--index-bench") {
        run_bench(Path::new(index), &args)
    } else if args.has("--explorer-tabs") {
        print!("{}", glide_launcher::explorer_tabs());
        Ok(ExitCode::SUCCESS)
    } else if args.has("--dialog-probe") {
        print!("{}", glide_launcher::dialogs());
        Ok(ExitCode::SUCCESS)
    } else if ["--help", "-h", "/?"].iter().any(|name| args.has(name)) {
        println!("{}\n\n{USAGE}\n\n{}", glide_launcher::USAGE, glide_service::USAGE);
        Ok(ExitCode::SUCCESS)
    } else {
        glide_launcher::run(&args.0).map(|()| ExitCode::SUCCESS)
    };

    outcome.unwrap_or_else(|error| {
        eprintln!("{error}");
        ExitCode::FAILURE
    })
}

struct Args(Vec<String>);

impl Args {
    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|arg| arg == name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        let at = self.0.iter().position(|arg| arg == name)?;
        self.0.get(at + 1).map(String::as_str)
    }

    fn number<T: std::str::FromStr>(&self, name: &str, fallback: T) -> Result<T> {
        match self.value(name) {
            None => Ok(fallback),
            Some(text) => text.parse().map_err(|_| format!("{name} expects a number, not {text}").into()),
        }
    }
}

fn run_search(query: &str) -> Result<ExitCode> {
    let indexes = folders::installed_indexes();
    let names: Vec<_> = indexes.iter().map(|index| index.display().to_string()).collect();
    println!("{} index file(s): {}", indexes.len(), names.join(", "));

    let settings =
        folders::user_file("settings.json").map_or_else(Settings::default, |path| Settings::load(&path));
    let opened = folders::user_file("history.json").map(|path| PathList::load(&path));
    let opened = opened.as_ref().map_or(&[][..], PathList::items);
    let priorities = Priorities::new(&settings.file_search);
    let started = Instant::now();

    let intent = intent::parse(query, &settings.search_filters, &settings.web_searches, &|path| {
        Path::new(path).is_dir()
    });
    let constraints = intent.constraints.as_ref();
    let found =
        search::search(&indexes, &intent.text, 100, constraints, &priorities, &AtomicBool::new(false))?;

    for row in recent::apply(found, opened, &intent.text, 10, constraints, &priorities) {
        println!("  {:>6}  {}", row.score, row.path);
    }

    println!("{} ms", started.elapsed().as_millis());
    Ok(ExitCode::SUCCESS)
}

fn run_info(index: &Path) -> Result<ExitCode> {
    let header = file::read_header(&file::open(index)?)?;

    println!("entries: {}", header.count);
    println!("records offset: {}", header.records_offset);
    println!("records length: {}", header.records_length);
    println!("file bytes: {}", std::fs::metadata(index)?.len());
    Ok(ExitCode::SUCCESS)
}

fn run_bench(path: &Path, args: &Args) -> Result<ExitCode> {
    let indexes = file::resolve(path);

    if indexes.is_empty() {
        return Err(format!("no index files at {}", path.display()).into());
    }

    let query = args.value("--query").unwrap_or("glide");
    let iterations: usize = args.number("--iterations", 50)?;
    let warmup: usize = args.number("--warmup", 5)?;
    let repeats: usize = args.number("--repeats", 1)?;
    let budget: f64 = args.number("--budget-ms", 0.0)?;

    if iterations == 0 || repeats == 0 {
        return Err("--iterations and --repeats must be at least 1".into());
    }

    let priorities = Priorities::new(&FileSearch::default());
    let search = |indexes: &[PathBuf]| {
        search::search(indexes, query, RESULT_LIMIT, None, &priorities, &AtomicBool::new(false))
    };
    let mut results = 0;
    let mut runs = Vec::with_capacity(repeats);

    for repeat in 0..repeats {
        for _ in 0..warmup {
            search(&indexes)?;
        }

        let mut samples = Vec::with_capacity(iterations);

        for _ in 0..iterations {
            let started = Instant::now();
            results = search(&indexes)?.len();
            samples.push(started.elapsed().as_secs_f64() * 1000.0);
        }

        samples.sort_by(f64::total_cmp);
        let run = [
            percentile(&samples, 0.5),
            percentile(&samples, 0.95),
            percentile(&samples, 0.99),
            percentile(&samples, 1.0),
        ];

        if repeats > 1 {
            println!("run {}: p50 {:.2} p95 {:.2} max {:.2}", repeat + 1, run[0], run[1], run[3]);
        }

        runs.push(run);
    }

    // The middle run for each figure, so one disturbed run does not decide.
    let median = |figure: usize| {
        let mut figures: Vec<f64> = runs.iter().map(|run| run[figure]).collect();
        figures.sort_by(f64::total_cmp);
        percentile(&figures, 0.5)
    };
    let entries = indexes.iter().map(|index| search::count(index)).sum::<std::io::Result<u32>>()?;

    println!("index entries: {entries}");
    println!("query: {query}");
    println!("results: {results}");
    println!("repeats: {repeats}");

    for (figure, name) in ["p50", "p95", "p99", "max"].iter().enumerate() {
        println!("{name} ms: {:.2}", median(figure));
    }

    if budget > 0.0 && median(1) > budget {
        eprintln!("Index latency gate FAILED: p95 {:.2} ms exceeds {budget:.2} ms", median(1));
        return Ok(ExitCode::from(3));
    }

    Ok(ExitCode::SUCCESS)
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    let at = (sorted.len() as f64 * fraction).ceil() as usize;
    sorted[at.clamp(1, sorted.len()) - 1]
}
