//! Gives the executable its icon and version, as a resource file for the
//! linker.

use std::path::PathBuf;
use std::{env, fs, io};

const ICON: &str = "../../../src/Glide.App/glide.ico";

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
/// The number Windows looks for when it wants the icon of a program.
const APPLICATION_ICON: u16 = 32512;
const ENGLISH: u16 = 0x0409;
const UTF16: u16 = 1200;

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed=build.rs");

    let mut resources = Vec::new();
    // A resource file begins with an empty entry.
    add(&mut resources, 0, 0, &[]);
    add_icon(&mut resources, &fs::read(ICON)?);
    add(&mut resources, RT_VERSION, 1, &version());

    let file = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo")).join("glide.res");
    fs::write(&file, resources)?;
    println!("cargo::rustc-link-arg-bins={}", file.display());

    // Only someone with a screen reader needs it, and it takes a megabyte.
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo::rustc-link-arg-bins=/DELAYLOAD:uiautomationcore.dll");
        println!("cargo::rustc-link-arg-bins=delayimp.lib");
    }

    Ok(())
}

fn add(resources: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    const HEADER_SIZE: u32 = 32;
    const MOVEABLE_PURE: u16 = 0x0030;

    let numbered = |number: u16| if kind == 0 { [0, 0] } else { [0xFFFF, number] };
    let ([a, b], [c, d]) = (numbered(kind), numbered(name));
    let (flags, language) = if kind == 0 { (0, 0) } else { (MOVEABLE_PURE, ENGLISH) };

    resources.extend((data.len() as u32).to_le_bytes());
    resources.extend(HEADER_SIZE.to_le_bytes());
    resources
        .extend([a, b, c, d, 0, 0, flags, language, 0, 0, 0, 0].iter().flat_map(|word| word.to_le_bytes()));
    resources.extend(data);
    align(resources);
}

/// An icon file is a directory with a picture for each size. In a program, each
/// picture is a resource of its own, and the directory names their numbers.
fn add_icon(resources: &mut Vec<u8>, file: &[u8]) {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;

    let count = u16::from_le_bytes([file[4], file[5]]);
    let mut directory = file[..HEADER].to_vec();

    for (number, entry) in (1..=count).zip(file[HEADER..].as_chunks::<ENTRY>().0) {
        let field = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().expect("4 bytes")) as usize;
        let (size, start) = (field(8), field(12));
        add(resources, RT_ICON, number, &file[start..start + size]);
        directory.extend(&entry[..12]);
        directory.extend(number.to_le_bytes());
    }

    add(resources, RT_GROUP_ICON, APPLICATION_ICON, &directory);
}

/// What the file's properties and the Task Manager show.
fn version() -> Vec<u8> {
    let number = |name: &str| -> u32 { env::var(name).expect("set by cargo").parse().expect("a number") };
    let (major, minor) = (number("CARGO_PKG_VERSION_MAJOR"), number("CARGO_PKG_VERSION_MINOR"));
    let (high, low) = (major << 16 | minor, number("CARGO_PKG_VERSION_PATCH") << 16);
    let version = env::var("CARGO_PKG_VERSION").expect("set by cargo");

    const SIGNATURE: u32 = 0xFEEF_04BD;
    const LAYOUT: u32 = 0x0001_0000;
    const WINDOWS_NT: u32 = 0x0004_0004;
    const PROGRAM: u32 = 1;
    let fixed = [SIGNATURE, LAYOUT, high, low, high, low, 0x3F, 0, WINDOWS_NT, PROGRAM, 0, 0, 0];
    let fixed: Vec<u8> = fixed.iter().flat_map(|part| part.to_le_bytes()).collect();

    let texts = [
        ("FileDescription", "Glide"),
        ("FileVersion", &version),
        ("OriginalFilename", "glide-rs.exe"),
        ("ProductName", "Glide"),
        ("ProductVersion", &version),
    ];
    let texts = texts.map(|(key, text)| {
        let units: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        block(key, &units, units.len() / 2, true, &[])
    });
    let table = block(&format!("{ENGLISH:04X}{UTF16:04X}"), &[], 0, true, &texts);
    let translation: Vec<u8> = [ENGLISH, UTF16].iter().flat_map(|part| part.to_le_bytes()).collect();
    let translation = block("Translation", &translation, translation.len(), false, &[]);
    let children =
        [block("StringFileInfo", &[], 0, true, &[table]), block("VarFileInfo", &[], 0, true, &[translation])];
    block("VS_VERSION_INFO", &fixed, fixed.len(), false, &children)
}

/// A piece of version information: its size, its name, its value, and the
/// pieces in it. `length` is in units for text and in bytes for the rest.
fn block(key: &str, value: &[u8], length: usize, is_text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut block = vec![0, 0];
    block.extend((length as u16).to_le_bytes());
    block.extend(u16::from(is_text).to_le_bytes());
    block.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    align(&mut block);
    block.extend(value);

    for child in children {
        align(&mut block);
        block.extend(child);
    }

    let size = block.len() as u16;
    block[..2].copy_from_slice(&size.to_le_bytes());
    block
}

fn align(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}
