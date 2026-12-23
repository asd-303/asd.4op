//! The command line: render a sound, measure it, compare two files. Errors are reported, never
//! a crash, and what is printed stays short.

use std::path::PathBuf;
use std::process::{Command, Output};

fn lab(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asd4op-lab"))
        .args(args)
        .output()
        .unwrap()
}

fn temporary(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    path.to_str().unwrap().to_string()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[track_caller]
fn succeeds(output: &Output) -> String {
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
}

#[track_caller]
fn fails_with_a_message(output: &Output, code: i32) {
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{error}");
    assert!(error.starts_with("error: "), "{error}");
    assert!(!error.contains("panicked"), "{error}");
}

const KICK: &[&str] = &[
    "--set",
    "B Level=-inf",
    "--set",
    "A Decay=300 ms",
    "--set",
    "A Sustain=0",
    "--set",
    "A Release=40 ms",
    "--set",
    "Pitch Amount=36 st",
    "--note",
    "A1:0:0.2",
    "--repeat",
    "1:12",
    "--tempo",
    "145",
];

#[test]
fn renders_a_sound_measures_it_and_compares_it() {
    let kick = temporary("kick 145 bpm.wav");
    let saved = temporary("kick.4op");
    let mut args = vec!["render", "-o", &kick, "--save-sound", &saved];
    args.extend(KICK);
    succeeds(&lab(&args));

    let summary = succeeds(&lab(&["analyse", &kick]));
    assert!(
        summary.starts_with("tempo 145.00 bpm (from the file name)"),
        "{summary}"
    );
    assert!(summary.lines().count() <= 8, "{summary}");
    assert!(summary.lines().all(|line| line.len() <= 120), "{summary}");
    assert!(summary.contains("kick"), "{summary}");

    // The saved sound plays the same.
    let again = temporary("again.wav");
    succeeds(&lab(&[
        "render", "--sound", &saved, "-o", &again, "--note", "A1:0:0.2", "--repeat", "1:12",
        "--tempo", "145",
    ]));
    assert_eq!(
        std::fs::read(&kick).unwrap(),
        std::fs::read(&again).unwrap()
    );
    let same = succeeds(&lab(&["compare", &kick, &again]));
    assert_eq!(same.trim(), "same");

    let report = temporary("report.txt");
    succeeds(&lab(&["analyse", &kick, "--report", &report]));
    let long = std::fs::read_to_string(&report).unwrap();
    assert!(long.lines().count() > 20, "{long}");

    let other = temporary("other.wav");
    let mut args = vec!["render", "-o", &other];
    args.extend(KICK);
    args.extend(["--set", "Pitch Amount=12 st"]);
    succeeds(&lab(&args));
    let output = lab(&["compare", &kick, &other, "--tempo", "145"]);
    assert_eq!(output.status.code(), Some(1));
    let different = text(&output.stdout);
    assert!(
        different.lines().last().unwrap().starts_with("different"),
        "{different}"
    );
    assert!(different.lines().count() <= 12, "{different}");
}

#[test]
fn says_how_it_is_used_and_lists_the_parameters_of_a_sound() {
    assert!(succeeds(&lab(&["help"])).starts_with("usage:"));
    let list = succeeds(&lab(&["params", "--set", "Pitch Amount=+7 st"]));
    assert!(
        list.lines().any(|line| line == "Pitch Amount = +7.0 st"),
        "{list}"
    );
    assert!(list.lines().any(|line| line == "Gain = -12.0 dB"), "{list}");
}

#[test]
fn mistakes_are_explained() {
    let out = temporary("never.wav");
    fails_with_a_message(&lab(&[]), 2);
    fails_with_a_message(&lab(&["dance"]), 2);
    fails_with_a_message(
        &lab(&[
            "render", "-o", &out, "--note", "A1:0:1", "--set", "Wobble=3",
        ]),
        2,
    );
    fails_with_a_message(
        &lab(&[
            "render",
            "-o",
            &out,
            "--note",
            "A1:0:1",
            "--set",
            "Gain=loud",
        ]),
        2,
    );
    fails_with_a_message(&lab(&["render", "-o", &out, "--note", "H9:0:1"]), 2);
    fails_with_a_message(
        &lab(&["render", "-o", &out, "--note", "A1:0:1", "--tempo", "0"]),
        2,
    );
    fails_with_a_message(
        &lab(&["render", "-o", &out, "--note", "A1:0:1", "--beats", "1e9"]),
        2,
    );
    fails_with_a_message(&lab(&["render", "-o", &out]), 2);
    fails_with_a_message(&lab(&["render", "--note", "A1:0:1"]), 2);
    let not_a_sound = temporary("not a sound.4op");
    std::fs::write(&not_a_sound, b"hello").unwrap();
    fails_with_a_message(
        &lab(&[
            "render",
            "--sound",
            &not_a_sound,
            "-o",
            &out,
            "--note",
            "A1:0:1",
        ]),
        2,
    );
    assert!(!std::path::Path::new(&out).exists());
}

#[test]
fn a_broken_or_missing_file_is_an_error() {
    let broken = temporary("broken.wav");
    std::fs::write(&broken, b"RIFF\x10\0\0\0WAVEfmt ").unwrap();
    fails_with_a_message(&lab(&["analyse", &broken]), 2);
    fails_with_a_message(&lab(&["analyse", &temporary("missing.wav")]), 2);
    fails_with_a_message(&lab(&["compare", &broken, &broken]), 2);
}
