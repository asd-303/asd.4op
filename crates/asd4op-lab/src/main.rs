#![forbid(unsafe_code)]
//! `asd4op-lab`: render an asd.4op sound to a WAV file, list a sound's parameters, measure a WAV
//! file, compare two. Exits with 0, with 1 when a comparison finds them different, and with 2
//! on an error.

use asd4op_lab::analysis::{Analysis, TempoFrom, analyse, tempo_in_name};
use asd4op_lab::compare::compare;
use asd4op_lab::render::{Note, Score, render};
use asd4op_lab::sound;
use asd4op_lab::wav::{self, Audio};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
usage:
  asd4op-lab render -o OUT.wav --note KEY:START:LENGTH[:VELOCITY]... [--repeat EVERY:TIMES]
                  [--tempo BPM] [--beats BEATS] [--rate HZ] [--sound FILE] [--set NAME=VALUE]...
                  [--save-sound FILE]
  asd4op-lab params [--sound FILE] [--set NAME=VALUE]...
  asd4op-lab analyse FILE [--tempo BPM] [--report FILE]
  asd4op-lab compare FIRST SECOND [--tempo BPM] [--all]

Keys are numbers or names (C4 is 60, A1 is 33); starts and lengths are in beats; a sound file is
an asd.4op preset or project state; values are written as on asd.4op's screen (`Pitch Amount=+24 st`).";

/// A problem, which ends the command with exit code 2.
struct Failure(String);

impl<T: Into<String>> From<T> for Failure {
    fn from(message: T) -> Self {
        Self(message.into())
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(Failure(message)) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, Failure> {
    let Some((command, rest)) = args.split_first() else {
        return Err(format!("no command\n{USAGE}").into());
    };
    if matches!(command.as_str(), "help" | "-h" | "--help") {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    let options = Options::parse(rest)?;
    match command.as_str() {
        "render" => render_command(&options),
        "params" => {
            options.only(&["--sound", "--set"])?;
            options.files::<0>()?;
            print!("{}", sound::list(&options.sound()?));
            Ok(ExitCode::SUCCESS)
        }
        "analyse" => {
            options.only(&["--tempo", "--report"])?;
            let [file] = options.files::<1>()?;
            let analysis = analyse_file(file, "the file", &options)?;
            print!("{}", analysis.summary());
            if let Some(report) = options.last("--report") {
                std::fs::write(report, analysis.report())
                    .map_err(|e| format!("cannot write the report: {e}"))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        "compare" => {
            options.only(&["--tempo", "--all"])?;
            let [first, second] = options.files::<2>()?;
            let first = analyse_file(first, "the first file", &options)?;
            let second = analyse_file(second, "the second file", &options)?;
            let comparison = compare(&first, &second);
            print!("{}", comparison.text(options.has("--all")));
            Ok(if comparison.same() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        other => Err(format!("no command is named `{other}`\n{USAGE}").into()),
    }
}

/// Flags with their values, in the order given, and the files.
struct Options {
    flags: Vec<(String, Option<String>)>,
    files: Vec<String>,
}

const SWITCHES: &[&str] = &["--all"];
const WITH_VALUES: &[&str] = &[
    "-o",
    "--note",
    "--repeat",
    "--tempo",
    "--beats",
    "--rate",
    "--sound",
    "--set",
    "--save-sound",
    "--report",
];

impl Options {
    fn parse(args: &[String]) -> Result<Self, Failure> {
        let mut flags = Vec::new();
        let mut files = Vec::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if SWITCHES.contains(&arg.as_str()) {
                flags.push((arg.clone(), None));
            } else if WITH_VALUES.contains(&arg.as_str()) {
                let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
                flags.push((arg.clone(), Some(value.clone())));
            } else if arg.starts_with('-') && arg.len() > 1 {
                return Err(format!("no option is named `{arg}`\n{USAGE}").into());
            } else {
                files.push(arg.clone());
            }
        }
        Ok(Self { flags, files })
    }

    fn only(&self, allowed: &[&str]) -> Result<(), Failure> {
        match self
            .flags
            .iter()
            .find(|(flag, _)| !allowed.contains(&flag.as_str()))
        {
            Some((flag, _)) => Err(format!("{flag} does not belong to this command").into()),
            None => Ok(()),
        }
    }

    fn all<'a>(&'a self, flag: &'a str) -> impl Iterator<Item = &'a str> {
        self.flags
            .iter()
            .filter(move |(f, _)| f == flag)
            .filter_map(|(_, value)| value.as_deref())
    }

    fn last(&self, flag: &str) -> Option<&str> {
        let (_, value) = self.flags.iter().rev().find(|(f, _)| f == flag)?;
        value.as_deref()
    }

    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|(f, _)| f == flag)
    }

    fn number(&self, flag: &str) -> Result<Option<f64>, Failure> {
        self.last(flag)
            .map(|text| {
                text.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| Failure(format!("{flag}: `{text}` is not a number")))
            })
            .transpose()
    }

    fn files<const N: usize>(&self) -> Result<[&str; N], Failure> {
        let files: Vec<&str> = self.files.iter().map(String::as_str).collect();
        files
            .try_into()
            .map_err(|_| Failure(format!("{N} file(s) are needed\n{USAGE}")))
    }

    /// The sound of `--sound`, or a new one, with every `--set` in turn.
    fn sound(&self) -> Result<asd4op_clap::params::Params, Failure> {
        let params = match self.last("--sound") {
            Some(path) => sound::read(Path::new(path))?,
            None => sound::new(),
        };
        for setting in self.all("--set") {
            sound::set(&params, setting)?;
        }
        Ok(params)
    }
}

fn render_command(options: &Options) -> Result<ExitCode, Failure> {
    options.only(&[
        "-o",
        "--note",
        "--repeat",
        "--tempo",
        "--beats",
        "--rate",
        "--sound",
        "--set",
        "--save-sound",
    ])?;
    options.files::<0>()?;
    let out = options.last("-o").ok_or("-o names the WAV file to write")?;
    let sound = options.sound()?;
    let mut notes = options
        .all("--note")
        .map(Note::parse)
        .collect::<Result<Vec<Note>, String>>()?;
    if notes.is_empty() {
        return Err("no --note to play".into());
    }
    if let Some(repeat) = options.last("--repeat") {
        notes = repeated(&notes, repeat)?;
    }
    let ends = notes.iter().map(|n| n.start + n.length).fold(0.0, f64::max);
    let score = Score {
        tempo: options.number("--tempo")?.unwrap_or(120.0),
        beats: options.number("--beats")?.unwrap_or(ends.ceil() + 1.0),
        notes,
    };
    let rate = options.number("--rate")?.unwrap_or(48_000.0);
    score.check(rate)?;
    let audio = Audio {
        sample_rate: rate.round() as u32,
        samples: render(&sound, &score, rate.round() as f32),
    };
    wav::write(Path::new(out), &audio)?;
    if let Some(path) = options.last("--save-sound") {
        std::fs::write(path, sound.save()).map_err(|e| format!("cannot save the sound: {e}"))?;
    }
    Ok(ExitCode::SUCCESS)
}

/// Most notes in a score, so that a mistyped repeat does not fill the memory.
const MOST_NOTES: usize = 1_000_000;

/// `notes` again and again, from `EVERY:TIMES`: every so many beats, so many times in all.
fn repeated(notes: &[Note], repeat: &str) -> Result<Vec<Note>, Failure> {
    let wrong = || Failure(format!("--repeat `{repeat}` is not EVERY:TIMES, like 1:16"));
    let (every, times) = repeat.split_once(':').ok_or_else(wrong)?;
    let every: f64 = every.trim().parse().map_err(|_| wrong())?;
    let times: usize = times.trim().parse().map_err(|_| wrong())?;
    if !(every.is_finite() && every > 0.0) || times == 0 {
        return Err(wrong());
    }
    if times.saturating_mul(notes.len()) > MOST_NOTES {
        return Err(format!("more than {MOST_NOTES} notes").into());
    }
    Ok((0..times)
        .flat_map(|n| {
            notes.iter().map(move |note| Note {
                start: note.start + n as f64 * every,
                ..*note
            })
        })
        .collect())
}

/// Measures a file, at the tempo given or the one in its name if either. Errors name it by
/// `which`, not by its name: the names of reference tracks stay out of what is printed.
fn analyse_file(file: &str, which: &str, options: &Options) -> Result<Analysis, Failure> {
    let path = PathBuf::from(file);
    let audio = wav::read(&path).map_err(|e| format!("{which}: {e}"))?;
    let named = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(tempo_in_name);
    let tempo = options.number("--tempo")?;
    let mut analysis = analyse(&audio, tempo.or(named)).map_err(|e| format!("{which}: {e}"))?;
    if tempo.is_none() && named.is_some() {
        analysis.tempo_from = TempoFrom::FileName;
    }
    Ok(analysis)
}
