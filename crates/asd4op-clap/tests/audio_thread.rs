//! Playing never takes or gives back memory, and never calls the system. To watch that from Rust
//! would take `unsafe`, so C does it, `audio_watch.h`: a host in C, `audio_thread.c`, with the plugin
//! as hosts load it, and a library loaded before a host in Rust that also has the plugin's screen.
//! It replaces functions of glibc and uses a feature of Linux, so it is for that system only.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use asd4op_engine::Rules;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CRATE: &str = env!("CARGO_MANIFEST_DIR");
/// For the host, and for the plugin instead of the user's own settings.
const FOLDER: &str = env!("CARGO_TARGET_TMPDIR");

fn run(command: &mut Command) -> Output {
    let output = command.output();
    output.unwrap_or_else(|error| panic!("{command:?} did not start: {error}"))
}

/// What the program prints. Panics with everything it said if it fails.
fn output_of(command: &mut Command) -> String {
    let output = run(command);
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    let status = output.status;
    assert!(status.success(), "{status}\n{text}\n{errors}");
    text
}

/// Compiles one of the files in C beside this one.
fn compile(source: &str, file: &str, options: &[&str]) -> PathBuf {
    let script = Path::new(CRATE).join("../../scripts/clap-headers.sh");
    let headers = output_of(&mut Command::new(script));
    let file = Path::new(FOLDER).join(file);
    // The linker that Rust uses, so it is there.
    let mut compiler = Command::new("cc");
    compiler
        .args(["-std=gnu11", "-O1", "-g", "-Wall", "-pthread"])
        .args(options)
        .args(["-I", headers.trim_end(), "-o"])
        .arg(&file)
        .arg(Path::new(CRATE).join("tests").join(source))
        .args(["-ldl", "-lm"]);
    output_of(&mut compiler);
    file
}

/// Builds a part of this crate the way the tests are built. Cargo has it from them already, but only
/// in a place that changes with its version.
fn build(part: &str, file: &str) -> PathBuf {
    let target = Path::new(FOLDER).parent().unwrap();
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .args(["build", "--locked", "--package=asd4op-clap", part])
        .arg("--target-dir")
        .arg(target)
        .current_dir(CRATE);
    output_of(&mut cargo);
    target.join("debug").join(file)
}

/// The factory sounds, those of asd.4op 0.1.0, which have its rules, and each of these again with the
/// newest ones, whose drive and waves are played in another way, and with phases in A's drawn wave.
/// After them those that use all that a sound can have, such as sync and upward FM.
fn sounds() -> Vec<PathBuf> {
    let sounds_in = |folder: &str| {
        let files = std::fs::read_dir(Path::new(CRATE).join(folder)).unwrap();
        let files = files.map(|file| file.unwrap().path());
        let sounds = files.filter(|file| file.extension().is_some_and(|own| own == "4op"));
        sounds.collect::<Vec<PathBuf>>()
    };
    let number = Rules::NEWEST.number().to_le_bytes();
    // Half a turn for the first partial.
    let phases = b"PHAS\x08\0\0\0\x01\0\0\x34\x43\0\0\0";
    let old = sounds_in("tests/releases/0.1.0");
    let own = Path::new(FOLDER).join("newest rules");
    std::fs::create_dir_all(&own).unwrap();
    let newest: Vec<PathBuf> = old
        .iter()
        .map(|old| {
            let content = [
                &std::fs::read(old).unwrap(),
                &phases[..],
                &b"RULE\x04\0\0\0"[..],
                &number,
            ]
            .concat();
            let new = own.join(old.file_name().unwrap());
            std::fs::write(&new, content).unwrap();
            new
        })
        .collect();
    let all = sounds_in("tests/releases/0.2.0/format");
    let mut sounds = [sounds_in("../../presets"), old, newest, all].concat();
    sounds.sort_unstable();
    sounds
}

#[test]
fn playing_takes_no_memory_and_never_calls_the_system() {
    let mut playing = Command::new(compile("audio_thread.c", "audio_thread", &["-rdynamic"]));
    playing
        .arg(build("--lib", "libasd4op_clap.so"))
        .args(sounds())
        .env("XDG_CONFIG_HOME", FOLDER)
        .env_remove("DISPLAY");
    println!("{}", output_of(&mut playing));
}

#[test]
fn neither_does_playing_on_the_screen() {
    let watch = compile("audio_watch.c", "audio_watch.so", &["-shared", "-fPIC"]);
    let host = build("--example=played_on_screen", "examples/played_on_screen");
    let watched = || {
        let mut playing = Command::new(&host);
        playing.env("LD_PRELOAD", &watch).env_remove("DISPLAY");
        playing
    };
    println!("{}", output_of(&mut watched()));

    let careless = run(watched().arg("careless"));
    let errors = String::from_utf8_lossy(&careless.stderr);
    assert!(!careless.status.success(), "memory is noticed");
    assert!(errors.contains("malloc on the audio thread"), "{errors}");
}
