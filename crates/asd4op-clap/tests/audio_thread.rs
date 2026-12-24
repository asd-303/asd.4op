//! Playing never takes or gives back memory, and never calls the system. To watch that from Rust
//! would take `unsafe`, so a host in C does it, `audio_thread.c`, with the plugin as hosts load it.
//! It replaces functions of glibc and uses a feature of Linux, so it is for that system only.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const CRATE: &str = env!("CARGO_MANIFEST_DIR");
/// For the host, and for the plugin instead of the user's own settings.
const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");

/// What the program prints. Panics with everything it said if it fails.
fn output_of(command: &mut Command) -> String {
    let output = command.output();
    let output = output.unwrap_or_else(|error| panic!("{command:?} did not start: {error}"));
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    let status = output.status;
    assert!(status.success(), "{status}\n{text}\n{errors}");
    text
}

fn host() -> PathBuf {
    let script = Path::new(CRATE).join("../../scripts/clap-headers.sh");
    let headers = output_of(&mut Command::new(script));
    let host = Path::new(FOLDER).join("audio_thread");
    // The linker that Rust uses, so it is there.
    let mut compiler = Command::new("cc");
    compiler
        .args(["-std=gnu11", "-O1", "-g", "-Wall", "-rdynamic", "-pthread"])
        .args(["-I", headers.trim_end(), "-o"])
        .arg(&host)
        .arg(Path::new(CRATE).join("tests/audio_thread.c"))
        .args(["-ldl", "-lm"]);
    output_of(&mut compiler);
    host
}

/// Builds the plugin the way the tests are built. Cargo has it from them already, but only in a place
/// that changes with its version.
fn plugin() -> PathBuf {
    let target = Path::new(FOLDER).parent().unwrap();
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .args(["build", "--locked", "--package=asd4op-clap", "--lib"])
        .arg("--target-dir")
        .arg(target)
        .current_dir(CRATE);
    output_of(&mut cargo);
    target.join("debug/libasd4op_clap.so")
}

fn factory_sounds() -> Vec<PathBuf> {
    let folder = Path::new(CRATE).join("../../presets");
    let files = std::fs::read_dir(folder).unwrap();
    let mut sounds: Vec<PathBuf> = files.map(|file| file.unwrap().path()).collect();
    sounds.sort_unstable();
    sounds
}

#[test]
fn playing_takes_no_memory_and_never_calls_the_system() {
    let mut playing = Command::new(host());
    playing
        .arg(plugin())
        .args(factory_sounds())
        .env("XDG_CONFIG_HOME", FOLDER)
        .env_remove("DISPLAY");
    println!("{}", output_of(&mut playing));
}
