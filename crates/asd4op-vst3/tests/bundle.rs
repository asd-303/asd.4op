//! Looks at the finished `asd.4op.vst3` from the outside. Loading it into this process would take
//! `unsafe`, so Steinberg's validator does that, as a program of its own.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What the program prints. Panics with everything it said if it fails.
fn output_of(command: &mut Command) -> String {
    let output = command.current_dir(REPOSITORY).output();
    let output = output.unwrap_or_else(|error| panic!("{command:?} did not start: {error}"));
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{command:?}:\n{text}\n{errors}");
    text
}

/// The folder the script makes, from the build the tests use rather than the slow release one.
fn bundle() -> &'static Path {
    static BUNDLE: OnceLock<PathBuf> = OnceLock::new();
    BUNDLE.get_or_init(|| {
        let printed = output_of(Command::new("scripts/bundle-vst3.sh").arg("dev"));
        printed.trim_end().into()
    })
}

fn library() -> PathBuf {
    let architecture = format!("{}-linux", std::env::consts::ARCH);
    bundle()
        .join("Contents")
        .join(architecture)
        .join("asd.4op.so")
}

/// Every file below the folder.
fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_in(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_folder_is_laid_out_as_hosts_expect() {
    assert_eq!(bundle().file_name(), Some("asd.4op.vst3".as_ref()));
    assert_eq!(files_in(bundle()), [library()]);
}

#[test]
fn the_library_exports_the_entry_points() {
    let mut nm = Command::new("nm");
    let symbols = output_of(nm.args(["--dynamic", "--defined-only"]).arg(library()));
    let exported: Vec<_> = symbols
        .lines()
        .filter_map(|line| line.split_whitespace().last())
        .collect();
    // The last one is the CLAP plugin inside.
    for name in [
        "GetPluginFactory",
        "ModuleEntry",
        "ModuleExit",
        "clap_entry",
    ] {
        assert!(exported.contains(&name), "{name} is missing:\n{symbols}");
    }
}

#[test]
#[ignore = "needs VST3_VALIDATOR, the program that scripts/build-vst3-validator.sh makes"]
fn the_validator_finds_the_plugin_and_passes_it() {
    let validator = std::env::var_os("VST3_VALIDATOR").expect("VST3_VALIDATOR is not set");
    let mut validator = Command::new(validator);
    validator
        .arg(bundle())
        // This is the real plugin, so keep it away from the user's settings and screen.
        .env("XDG_CONFIG_HOME", env!("CARGO_TARGET_TMPDIR"))
        .env_remove("DISPLAY");
    let report = output_of(&mut validator);
    assert!(report.contains("name = asd.4op\n"), "{report}");
    // Songs are saved with it, so it never changes. The wrapper makes it from the id of the CLAP
    // plugin, and another version of the wrapper has to make the same.
    let id = "cid = 83DB10F63B975A92863C08AAE6D60678\n";
    assert!(report.contains(id), "{report}");
    assert!(report.contains(" 0 tests failed"), "{report}");
}

/// Whoever builds only the CLAP needs no C++ compiler.
#[test]
fn the_clap_builds_without_cpp() {
    let tree = output_of(Command::new(env!("CARGO")).args([
        "tree",
        "--locked",
        "--package=asd4op-clap",
        "--edges=normal,build",
        "--prefix=none",
        "--format={p}",
    ]));
    let mut packages = tree.lines().filter_map(|line| line.split(' ').next());
    assert_eq!(packages.next(), Some("asd4op-clap"));
    for package in packages {
        let compiles_cpp = ["cc", "cmake", "clap-wrapper"].contains(&package);
        assert!(!compiles_cpp, "{package} is among them:\n{tree}");
    }
}
