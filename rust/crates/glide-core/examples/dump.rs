//! Prints the best rows for each query over real index files, in the format of
//! `Glide.Parity dump`; `scripts\compare-engines.ps1` compares the two.

use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use glide_core::index::{file, search};
use glide_core::intent;
use glide_core::priority::Priorities;
use glide_core::settings::Settings;

const LIMIT: usize = 100;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, queries, output] = args.as_slice() else {
        return Err("dump <index folder> <query file> <output file>".into());
    };

    let settings = Settings::default();
    let priorities = Priorities::new(&settings.file_search);
    let indexes = file::resolve(Path::new(folder));
    let mut output = BufWriter::new(std::fs::File::create(output)?);

    for query in std::fs::read_to_string(queries)?.trim_start_matches('\u{feff}').lines() {
        let intent = intent::parse(query, &settings.search_filters, &settings.web_searches, &|path| {
            Path::new(path).is_dir()
        });
        let constraints = intent.constraints.as_ref();
        let never = AtomicBool::new(false);
        writeln!(output, "# {query}")?;

        for row in search::search(&indexes, &intent.text, LIMIT, constraints, &priorities, &never)? {
            let kind = if row.is_directory { 'd' } else { 'f' };
            let positions: Vec<_> = row.positions.iter().map(u32::to_string).collect();
            writeln!(output, "{}\t{kind}\t{}\t{}", row.score, positions.join(","), row.path)?;
        }
    }

    Ok(output.flush()?)
}
