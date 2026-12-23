//! Index builds over real data, without a volume or administrator rights.
//!
//! `build from-index <index> <record file>` makes the journal records that an
//! index could have come from; `build <record file> <volume root> <quiet
//! folder> <index>` makes an index of such a file, which `Glide.Parity` also
//! reads and, with `capture`, writes from a volume.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Instant;

use glide_core::index::builder::{self, Block};
use glide_core::index::{file, usn};

const BLOCK_SIZE: usize = 1 << 20;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["from-index", index, records] => from_index(Path::new(index), Path::new(records))?,
        [records, root, own, index] => {
            let started = Instant::now();
            let mut block = Vec::new();
            let built = builder::build(Path::new(index), root, Some(own), &mut |visit| {
                read_blocks(Path::new(records), &mut block, visit)
            })?;

            println!(
                "{} entries ({} records, {} directories, {} quiet) in {} ms",
                built.entries,
                built.records,
                built.directories,
                built.quiet.len(),
                started.elapsed().as_millis()
            );
        }
        _ => {
            return Err(
                "build <record file> <root> <quiet folder> <index> | from-index <index> <record file>".into(),
            );
        }
    }

    Ok(())
}

fn read_blocks(records: &Path, block: &mut Vec<u8>, visit: Block) -> io::Result<()> {
    let mut records = File::open(records)?;
    let mut length = [0; 4];

    loop {
        match records.read_exact(&mut length) {
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => return Ok(()),
            read => read?,
        }

        block.resize(u32::from_le_bytes(length) as usize, 0);
        records.read_exact(block)?;
        visit(block)?;
    }
}

fn from_index(index: &Path, records: &Path) -> io::Result<()> {
    let mut paths = BufReader::new(file::open(index)?);
    let mut output = BufWriter::new(File::create(records)?);
    let mut block = Vec::new();
    let mut folders = HashMap::new();
    let mut entry = Vec::new();
    let mut id = 100;

    paths.seek_relative(file::HEADER_SIZE as i64)?;

    loop {
        // The flags come first, and may be zero like the end of a path.
        let mut flags = [0];
        let is_last = paths.read(&mut flags)? == 0;
        entry.clear();
        paths.read_until(0, &mut entry)?;

        if is_last || block.len() > BLOCK_SIZE - 0x1_0000 {
            output.write_all(&(block.len() as u32).to_le_bytes())?;
            output.write_all(&block)?;
            block.clear();
        }

        let [path @ .., 0] = entry.as_slice() else {
            return output.flush();
        };

        let path = std::str::from_utf8(path).map_err(io::Error::other)?;
        let (parent, name) = path.rsplit_once('\\').ok_or(ErrorKind::InvalidData)?;
        let is_directory = flags[0] & file::DIRECTORY_FLAG != 0;

        // A folder may come before its parent, so both get their number when
        // they are first named.
        let mut number = |folder: &str| {
            if folder.len() == 2 {
                return usn::ROOT;
            }

            *folders.entry(folder.to_owned()).or_insert_with(|| {
                id += 1;
                id
            })
        };

        let parent = number(parent);
        let id = if is_directory { number(path) } else { 1 << 40 };
        push_record(&mut block, id, parent, name, if is_directory { usn::DIRECTORY } else { 0 });
    }
}

fn push_record(block: &mut Vec<u8>, id: u64, parent: u64, name: &str, attributes: u32) {
    const HEADER: usize = 60;
    let start = block.len();
    let name_length = name.encode_utf16().count() * 2;

    block.resize(start + HEADER, 0);
    block.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    block.resize(start + (HEADER + name_length).next_multiple_of(8), 0);

    let length = (block.len() - start) as u32;
    let record = &mut block[start..];
    record[..4].copy_from_slice(&length.to_le_bytes());
    record[4] = 2;
    record[8..16].copy_from_slice(&id.to_le_bytes());
    record[16..24].copy_from_slice(&parent.to_le_bytes());
    record[52..56].copy_from_slice(&attributes.to_le_bytes());
    record[56..58].copy_from_slice(&(name_length as u16).to_le_bytes());
    record[58] = HEADER as u8;
}
