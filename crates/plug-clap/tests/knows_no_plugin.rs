//! Nothing here knows a plugin that is made with it.

use std::fs;
use std::path::Path;

#[test]
fn no_plugin_is_named_and_no_crate_of_one_is_used() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = fs::read_to_string(here.join("Cargo.toml")).unwrap();
    let mut section = "";
    let mut crates = Vec::new();
    for line in manifest.lines() {
        if line.starts_with('[') {
            section = line;
        } else if section.contains("dependencies")
            && let Some((name, _)) = line.split_once(" = ")
        {
            crates.push((section, name));
        }
    }
    let expected = [
        ("[dependencies]", "plug-core"),
        ("[dependencies]", "clack-plugin"),
        ("[dependencies]", "clack-extensions"),
        ("[dev-dependencies]", "clack-host"),
        ("[dev-dependencies]", "clack-extensions"),
    ];
    assert_eq!(crates, expected);

    let files = fs::read_dir(here.join("src")).unwrap();
    let sources = files.map(|file| {
        let file = file.unwrap().path();
        let source = fs::read_to_string(&file).unwrap();
        (file.display().to_string(), source)
    });
    for (file, text) in sources.chain([("Cargo.toml".to_string(), manifest)]) {
        let text = text.to_lowercase();
        for name in ["4op", "asd", "opal", "synth"] {
            assert!(!text.contains(name), "{file} has {name:?}");
        }
    }
}
