//! Builds the factory sounds into the plugin: every `presets/*.4op` of the repo, so that adding or
//! removing a file there is all it takes.

use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

fn main() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../presets");
    println!("cargo::rerun-if-changed={}", folder.display());

    let entries = fs::read_dir(&folder).expect("the repo has a folder `presets`");
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "4op"));
    // The system gives them in any order, and the plugin should come out the same every time.
    paths.sort();

    let mut list = String::from("&[\n");
    for path in paths {
        let name = path.file_stem().unwrap().to_str();
        let name = name.unwrap_or_else(|| panic!("{path:?} is not named in UTF-8"));
        writeln!(
            list,
            "FactorySound {{ name: {name:?}, content: include_bytes!({path:?}) }},"
        )
        .unwrap();
    }
    list.push(']');
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("factory_sounds.rs");
    fs::write(out, list).unwrap();
}
