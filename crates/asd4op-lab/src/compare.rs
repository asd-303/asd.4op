//! Two analyses side by side: what differs by more than can be heard, or than the measuring is
//! sure of, makes them different.

use crate::analysis::{
    Analysis, BASS_LEVEL_TIMES_MS, HARMONICS, KICK_LEVEL_TIMES_MS, PITCH_TIMES_MS,
};
use std::fmt::Write;

/// Lines of differences shown, unless all are asked for: the text is read in a small space.
pub const MOST_LINES: usize = 10;

/// Levels below this, against what they are measured against, are too quiet to tell apart.
const QUIETEST_DB: f64 = -30.0;

/// How two values of a measure are compared.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Scale {
    /// In semitones; values are in hertz.
    Pitch,
    /// Within a share of the larger, or a number of milliseconds, whichever is more.
    Time,
    /// In decibels; what is quieter than [`QUIETEST_DB`] counts as that.
    Level(f64),
    /// Within a share.
    Share(f64),
    /// Within a number.
    Within(f64),
}

impl Scale {
    fn differs(self, a: f64, b: f64) -> bool {
        match self {
            Self::Pitch => (12.0 * (b / a).log2()).abs() > 0.5,
            Self::Time => (a - b).abs() > (0.15 * a.abs().max(b.abs())).max(2.0),
            Self::Level(tolerance) => (a.max(QUIETEST_DB) - b.max(QUIETEST_DB)).abs() > tolerance,
            Self::Within(tolerance) => (a - b).abs() > tolerance,
            Self::Share(share) => (a - b).abs() > share * a.abs().max(b.abs()),
        }
    }

    fn difference(self, a: f64, b: f64) -> String {
        match self {
            Self::Pitch => format!("{:+.1} st", 12.0 * (b / a).log2()),
            _ => format!("{:+.2}", b - a),
        }
    }
}

struct Measure {
    name: String,
    value: Option<f64>,
    scale: Scale,
}

fn measures(analysis: &Analysis) -> Vec<Measure> {
    let mut all = Vec::new();
    let mut add = |name: String, value: Option<f64>, scale: Scale| {
        all.push(Measure { name, value, scale });
    };
    add("tempo bpm".into(), Some(analysis.tempo), Scale::Share(0.01));
    let kick = analysis.kick.as_ref();
    add(
        "kick found".into(),
        Some(f64::from(u8::from(kick.is_some()))),
        Scale::Within(0.5),
    );
    add(
        "kick start Hz".into(),
        kick.map(|k| k.start_hz),
        Scale::Pitch,
    );
    add("kick end Hz".into(), kick.map(|k| k.end_hz), Scale::Pitch);
    add(
        "kick drop st".into(),
        kick.map(|k| k.drop_st),
        Scale::Within(0.5),
    );
    add(
        "kick half ms".into(),
        kick.and_then(|k| k.half_ms),
        Scale::Time,
    );
    add(
        "kick within 1 st ms".into(),
        kick.and_then(|k| k.settled_ms),
        Scale::Time,
    );
    for (n, t) in PITCH_TIMES_MS.iter().enumerate() {
        add(
            format!("kick Hz at {t} ms"),
            kick.and_then(|k| k.pitch_hz[n]),
            Scale::Pitch,
        );
    }
    add(
        "kick length ms".into(),
        kick.map(|k| k.length_ms),
        Scale::Time,
    );
    for (n, t) in KICK_LEVEL_TIMES_MS.iter().enumerate() {
        add(
            format!("kick dB at {t} ms"),
            kick.and_then(|k| k.levels_db[n]),
            Scale::Level(1.5),
        );
    }
    for (n, band) in ["<60", "60-120", "120-250", "250-1k", ">1k"]
        .iter()
        .enumerate()
    {
        add(
            format!("kick dB {band} Hz"),
            kick.map(|k| k.bands_db[n]),
            Scale::Level(2.0),
        );
    }
    let bass = analysis.bass.as_ref();
    add(
        "bass found".into(),
        Some(f64::from(u8::from(bass.is_some()))),
        Scale::Within(0.5),
    );
    add(
        "bass notes a beat".into(),
        bass.map(|b| b.slots.len() as f64),
        Scale::Within(0.5),
    );
    for n in 0..bass.map_or(0, |b| b.slots.len()) {
        add(
            format!("bass note {} at", n + 1),
            bass.map(|b| b.slots[n]),
            Scale::Within(0.03),
        );
    }
    add("bass Hz".into(), bass.map(|b| b.hz), Scale::Pitch);
    add(
        "bass length ms".into(),
        bass.map(|b| b.length_ms),
        Scale::Time,
    );
    add(
        "bass dB to kick".into(),
        bass.map(|b| b.level_db),
        Scale::Level(1.5),
    );
    for (n, t) in BASS_LEVEL_TIMES_MS.iter().enumerate() {
        add(
            format!("bass dB at {t} ms"),
            bass.and_then(|b| b.levels_db[n]),
            Scale::Level(1.5),
        );
    }
    for (n, h) in HARMONICS.enumerate() {
        add(
            format!("bass harmonic {h} dB"),
            bass.map(|b| b.harmonics_db[n]),
            Scale::Level(3.0),
        );
    }
    add(
        "bass brightness".into(),
        bass.map(|b| b.brightness),
        Scale::Within(0.2),
    );
    all
}

pub struct Row {
    pub name: String,
    pub first: Option<f64>,
    pub second: Option<f64>,
    pub differs: bool,
    difference: String,
}

pub struct Comparison {
    pub rows: Vec<Row>,
}

pub fn compare(first: &Analysis, second: &Analysis) -> Comparison {
    let mut second_measures = measures(second);
    let mut rows = Vec::new();
    for measure in measures(first) {
        let other = second_measures
            .iter()
            .position(|m| m.name == measure.name)
            .map(|at| second_measures.remove(at));
        let other_value = other.and_then(|m| m.value);
        rows.push(row(measure.name, measure.value, other_value, measure.scale));
    }
    // Bass notes that only the second has.
    for measure in second_measures {
        rows.push(row(measure.name, None, measure.value, measure.scale));
    }
    Comparison { rows }
}

fn row(name: String, first: Option<f64>, second: Option<f64>, scale: Scale) -> Row {
    let (differs, difference) = match (first, second, scale) {
        (Some(a), Some(b), _) => (scale.differs(a, b), scale.difference(a, b)),
        (None, None, _) => (false, String::new()),
        // A level that is not there, because the sound has ended, is too quiet to tell apart.
        (Some(level), None, Scale::Level(_)) | (None, Some(level), Scale::Level(_)) => {
            (level > QUIETEST_DB, "only one".into())
        }
        _ => (true, "only one".into()),
    };
    Row {
        name,
        first,
        second,
        differs,
        difference,
    }
}

impl Comparison {
    pub fn same(&self) -> bool {
        self.rows.iter().all(|r| !r.differs)
    }

    /// What differs, a line each up to [`MOST_LINES`], or with `all` every measure; then `same`, or
    /// `different` with how many differ.
    pub fn text(&self, all: bool) -> String {
        let mut out = String::new();
        let value = |v: Option<f64>| v.map_or("-".into(), |v| format!("{v:.2}"));
        let shown: Vec<&Row> = self.rows.iter().filter(|r| all || r.differs).collect();
        let most = if all { shown.len() } else { MOST_LINES };
        for r in shown.iter().take(most) {
            let mark = if r.differs { "*" } else { " " };
            let _ = writeln!(
                out,
                "{mark} {:<22} {:>10} {:>10} {:>10}",
                r.name,
                value(r.first),
                value(r.second),
                r.difference
            );
        }
        if shown.len() > most {
            let _ = writeln!(out, "  and {} more", shown.len() - most);
        }
        let differing = self.rows.iter().filter(|r| r.differs).count();
        if differing == 0 {
            out.push_str("same\n");
        } else {
            let _ = writeln!(
                out,
                "different: {differing} of {} measures",
                self.rows.len()
            );
        }
        out
    }
}
