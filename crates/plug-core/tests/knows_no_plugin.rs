//! Nothing here knows a plugin that is made with it, nor needs another crate.

use std::fs;
use std::path::Path;

#[test]
fn no_plugin_is_named_and_no_crate_is_used() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = fs::read_to_string(here.join("Cargo.toml")).unwrap();
    let mut sections = manifest.lines().filter(|line| line.starts_with('['));
    assert_eq!(sections.next(), Some("[package]"));
    assert_eq!(
        sections.next(),
        None,
        "crates, or something else to look at"
    );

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
