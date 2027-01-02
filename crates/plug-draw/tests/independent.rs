//! The crate is for any plugin: nothing in it names the synth it came out of or uses one of its crates,
//! and it needs no others.

use std::fs;
use std::path::{Path, PathBuf};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// In small letters. The synth, its crates, its maker and its letters in saved files.
const NAMES: [&str; 5] = ["asd4op", "asd.4op", "asd-303", "asd.303", "opal"];

/// The files of a folder and of those inside it.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    paths
        .flat_map(|path| match path.is_dir() {
            true => files_in(&path),
            false => vec![path],
        })
        .collect()
}

#[test]
fn nothing_names_the_synth() {
    let mut files = files_in(&Path::new(CRATE).join("src"));
    assert!(files.len() > 10, "the sources are elsewhere: {files:?}");
    files.push(Path::new(CRATE).join("Cargo.toml"));
    for file in files {
        let content = fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&content).to_lowercase();
        let place = file.display();
        for name in NAMES {
            assert!(!text.contains(name), "{place} names {name}");
        }
    }
}

#[test]
fn it_needs_no_other_crate() {
    let manifest = fs::read_to_string(Path::new(CRATE).join("Cargo.toml")).unwrap();
    let tables = manifest.lines().filter(|line| line.starts_with('['));
    let needs: Vec<&str> = tables
        .filter(|name| name.contains("dependencies"))
        .collect();
    assert!(needs.is_empty(), "{needs:?}");
}

#[test]
fn it_has_no_unsafe_code() {
    let root = fs::read_to_string(Path::new(CRATE).join("src/lib.rs")).unwrap();
    assert!(root.starts_with("#![forbid(unsafe_code)]"));
}
