//! Everything that songs and hosts depend on, as a text: one fact in a line, in sections. The first
//! field of a line is what the fact is about, and is there once in its section.
//!
//! The matches here have no `_`, so that whoever adds a kind of value has to say what it means.

use asd4op_clap::params::{
    ENV_BASE, FILTER_LADDER, FILTER_SATURATION_CURVE, GAIN, Kind, LFO_FADE_IN, LFO_PHASE,
    LFO_RANDOM, LFO_RATE, OP_BASE, OP_EXTRA_BASE, OP_FM, OP_SYNC, OP_WAVE_BASE, PARAMS, ParamDef,
    TONE, choices, matrix_target,
};
use asd4op_engine::{
    ALGORITHMS, FmKind, LfoRate, LfoShape, Looping, MatrixSource, NUM_OPS, Patch, ROUTES, Random,
    Rules, SaturationCurve, Series, ShaperCurve, Target,
};
use asd4op_ui::Page;
use std::collections::BTreeMap;
use std::fmt::{Display, Write};

/// What a new sound has may change at any time: every saved sound has values of its own.
const NOT_FROZEN: &str = "in a new sound";
/// The one section in which a line may go on: with more places of a range.
const AMOUNTS: &str = "amounts";

const INTRODUCTION: &str = "\
# What songs and hosts depend on. Made and compared by tests/releases.rs, which says how.
# Never edit it once its version is out: every later one has to have all of this, unchanged.
#
# Not here, because other tests hold it: the id of the CLAP plugin (asd4op-clap/tests/host.rs), of
# the VST3 (asd4op-vst3/tests/bundle.rs) and of the Audio Unit (asd4op-au/tests/mac_plugins.rs), and
# the names of the downloads (asd4op-vst3/tests/downloads.rs).
";

/// Five digits, which tell curves apart. Systems differ from the 15th on, or for an `f32` from the
/// 7th, so a number so close to the middle between two texts could become either of them.
pub fn digits(value: impl Into<f64>) -> String {
    let value = value.into();
    let text = |value: f64| {
        let rounded: f64 = format!("{value:.4e}").parse().unwrap();
        // Adding 0 takes the sign off a zero.
        (rounded + 0.0).to_string()
    };
    let (below, above) = (text(value * (1.0 - 3e-7)), text(value * (1.0 + 3e-7)));
    assert_eq!(
        below, above,
        "{value} may be another text on another system"
    );
    text(value)
}

fn joined<T: Display>(parts: impl IntoIterator<Item = T>) -> String {
    let parts: Vec<String> = parts.into_iter().map(|part| part.to_string()).collect();
    parts.join(", ")
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Db => "decibels",
        Kind::Coarse => "coarse ratio",
        Kind::Fine => "fine ratio",
        Kind::Percent => "share",
        Kind::SignedPercent => "share both ways",
        Kind::Level => "level in decibels",
        Kind::Time => "time",
        Kind::Algorithm => "algorithm",
        Kind::Switch => "switch",
        Kind::Hz => "fixed frequency",
        Kind::Multiplier => "multiplier",
        Kind::LfoShape => "lfo shape",
        Kind::Random => "random levels",
        Kind::LfoRate => "lfo rate",
        Kind::NoteLength => "note length",
        Kind::Degrees => "degrees",
        Kind::Semitones => "semitones",
        Kind::Pitches => "pitches",
        Kind::Target => "target",
        Kind::Cutoff => "filter frequency",
        Kind::FilterType => "filter type",
        Kind::VoiceMode => "voice mode",
        Kind::GlideTime => "glide time",
        Kind::Transpose => "whole semitones",
        Kind::Pan => "pan",
        Kind::ShaperCurve => "shaper curve",
        Kind::Voices => "count",
        Kind::Cents => "cents",
        Kind::Loop => "loop",
        Kind::Beats => "beats",
        Kind::EnvelopeTime => "envelope time",
        Kind::Shape => "shape",
        Kind::Harmonics => "harmonics",
        Kind::Partials => "partials",
        Kind::Series => "series",
        Kind::Sync => "sync",
        Kind::Fm => "fm kind",
        Kind::Ladder => "ladder",
        Kind::SaturationCurve => "saturation curve",
    }
}

/// What the numbers of a kind stand for.
pub enum Meaning {
    /// Amounts: some of its values, and what the engine makes of them for a parameter with this id.
    Amount(Vec<f64>, usize, fn(&Patch) -> f64),
    /// Things in a list, by their numbers, and what is to say of each beside its name.
    List(fn(f64) -> String),
    /// Something that has a section of its own.
    Own,
}

pub fn meaning(kind: Kind) -> Meaning {
    use Meaning::{Amount, List, Own};
    let eighths = || (0..=8).map(|n| f64::from(n) / 8.0).collect();
    let steps = |last: u8| (0..=last).map(f64::from).collect();
    let nothing = |_| String::new();
    match kind {
        Kind::Db => Amount(vec![-48.0, -24.0, -12.0, -6.0, 0.0, 6.0], GAIN, |p| {
            p.gain.into()
        }),
        Kind::Coarse => Amount(steps(48), OP_BASE[0], |p| p.ops[0].ratio.into()),
        Kind::Fine => Amount(vec![0.0, 1.0, 498.0, 1000.0], OP_BASE[0] + 1, |p| {
            p.ops[0].ratio.into()
        }),
        Kind::Percent => Amount(vec![0.0, 0.3, 1.0], OP_BASE[0] + 5, |p| {
            p.ops[0].env.sustain.into()
        }),
        Kind::SignedPercent => Amount(vec![-1.0, 0.0, 0.3, 1.0], TONE, |p| p.global.tone.into()),
        // Only a way to write a share.
        Kind::Level => Own,
        // In seconds.
        Kind::Time => Amount(eighths(), LFO_FADE_IN, |p| p.lfo.fade_in_s.into()),
        Kind::Algorithm => Own,
        Kind::Switch => Amount(vec![0.0, 0.4, 0.6, 1.0], OP_EXTRA_BASE[0], |p| {
            f64::from(u8::from(p.ops[0].on))
        }),
        // In Hz.
        Kind::Hz => Amount(eighths(), OP_EXTRA_BASE[0] + 2, |p| {
            p.ops[0].fixed_hz.into()
        }),
        Kind::Multiplier => Amount(steps(4), OP_EXTRA_BASE[0] + 3, |p| {
            p.ops[0].fixed_multi.into()
        }),
        Kind::LfoShape => List(|number| {
            let shape = LfoShape::from_number(number as u8);
            // Between its corners and jumps.
            let wave = (0..8).map(|n| digits(shape.at((f64::from(n) + 0.5) / 8.0)));
            format!("goes through {}", joined(wave))
        }),
        Kind::Random => Own,
        // In Hz.
        Kind::LfoRate => Amount(eighths(), LFO_RATE, |p| match p.lfo.rate {
            LfoRate::Free { hz } => hz.into(),
            LfoRate::Synced { .. } => panic!("not in time with the song"),
        }),
        Kind::NoteLength => List(|number| {
            let beats = asd4op_clap::params::note_beats(number);
            format!("{} beats", digits(beats))
        }),
        Kind::Degrees => Amount(vec![0.0, 90.0, 360.0], LFO_PHASE, |p| p.lfo.phase.into()),
        Kind::Semitones => Amount(vec![-60.0, 0.0, 12.0, 60.0], id_of("Pitch Amount"), |p| {
            p.pitch_envelope.amount.into()
        }),
        Kind::Pitches => {
            List(|number| format!("moves {}", Target::from_number(number as u8).name()))
        }
        Kind::Target => Own,
        // In Hz.
        Kind::Cutoff => Amount(eighths(), id_of("Filter Frequency"), |p| p.filter.hz.into()),
        Kind::FilterType => List(nothing),
        Kind::VoiceMode => List(nothing),
        // In seconds.
        Kind::GlideTime => Amount(eighths(), id_of("Glide Time"), |p| p.playing.glide_s.into()),
        Kind::Transpose => Amount(vec![-48.0, 0.0, 12.0, 48.0], id_of("Transpose"), |p| {
            p.global.transpose.into()
        }),
        Kind::Pan => Amount(vec![-1.0, 0.0, 0.3, 1.0], id_of("Pan"), |p| {
            p.global.pan.into()
        }),
        Kind::ShaperCurve => List(|number| {
            let curve = ShaperCurve::from_step(number);
            let bent = [0.3, 0.8, 1.4, 2.5].map(|x| digits(curve.shape(x)));
            format!("bends 0.3, 0.8, 1.4, 2.5 to {}", joined(bent))
        }),
        Kind::Voices => Amount(vec![1.0, 8.0, 32.0], id_of("Voices"), |p| {
            p.global.voices.into()
        }),
        Kind::Cents => Amount(vec![0.0, 20.0, 100.0], id_of("Unison Detune"), |p| {
            p.global.unison.detune.into()
        }),
        Kind::Loop => List(nothing),
        Kind::Beats => Amount(eighths(), ENV_BASE[0] + 7, |p| {
            match p.ops[0].env_shape.looping {
                Looping::Beats(beats) => beats.into(),
                other => panic!("no beats but {other:?}"),
            }
        }),
        // A factor.
        Kind::EnvelopeTime => Amount(eighths(), id_of("Envelope Time"), |p| {
            p.envelope_time.into()
        }),
        Kind::Shape => List(nothing),
        Kind::Harmonics => Amount(steps(45), OP_WAVE_BASE[0] + 1, |p| {
            p.ops[0].wave.harmonics.into()
        }),
        Kind::Partials => Amount(steps(2), OP_WAVE_BASE[0] + 2, |p| {
            p.ops[0].wave.partials.into()
        }),
        Kind::Series => List(|number| {
            let series = Series::from_step(number);
            let partials = (1..=6).filter(|partial| series.contains(*partial));
            format!("of the first 6 partials {}", joined(partials))
        }),
        Kind::Sync => Own,
        Kind::Fm => Own,
        Kind::Ladder => Own,
        Kind::SaturationCurve => Own,
    }
}

fn id_of(name: &str) -> usize {
    PARAMS.iter().find(|def| def.name == name).unwrap().id
}

/// What the engine makes of a value of a kind, by some rules.
fn made_of(rules: Rules, id: usize, value: f64, read: fn(&Patch) -> f64) -> f64 {
    let loops_in_beats = ENV_BASE[0] + 6;
    read(&rules.patch(|other| match other {
        _ if other == id => value,
        _ if other == loops_in_beats => 2.0,
        // So that a ratio is what Coarse or Fine makes of 1.
        _ => PARAMS.iter().find(|def| def.id == other).unwrap().default,
    }))
}

/// The kinds that parameters have, in the order of the first parameter of each.
pub fn kinds() -> Vec<(Kind, &'static ParamDef)> {
    let mut kinds: Vec<(Kind, &ParamDef)> = Vec::new();
    for def in PARAMS {
        if kinds.iter().all(|(kind, _)| *kind != def.kind) {
            kinds.push((def.kind, def));
        }
    }
    kinds
}

fn all_rules() -> impl Iterator<Item = Rules> {
    (0..=Rules::NEWEST.number()).map(Rules::from_number)
}

fn letters(operators: impl Fn(usize) -> bool) -> impl Iterator<Item = char> {
    ('A'..)
        .zip(0..NUM_OPS)
        .filter(move |(_, x)| operators(*x))
        .map(|(letter, _)| letter)
}

/// A value of its unit that a target is moved from: such that it can go both ways.
fn moved_from(target: Target) -> f32 {
    use Target::*;
    match target {
        Pitch | PitchA | PitchB | PitchC | PitchD => 440.0,
        LevelA | LevelB | LevelC | LevelD | Feedback | Resonance | UnisonWidth | Saturation => 0.4,
        FmDepth => 1.0,
        Volume => 0.25,
        FilterFrequency => 700.0,
        LfoRate => 3.0,
        None | LfoAmount | PitchEnvelopeAmount => 0.0,
        UnisonDetune => 20.0,
        RatioA | RatioB | RatioC | RatioD => 3.0,
    }
}

fn page_name(page: Page) -> &'static str {
    match page {
        Page::Main => "main",
        Page::Lfo => "lfo",
        Page::Pitch => "pitch",
        Page::Matrix => "matrix",
        Page::Filter => "filter",
        Page::Global => "global",
    }
}

/// The parts of a project after its values, by their names.
pub fn parts(project: &[u8]) -> Vec<(String, &[u8])> {
    let word = |at: usize| u32::from_le_bytes(project[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 12 + 8 * word(8);
    let mut parts = Vec::new();
    while at < project.len() {
        let name = String::from_utf8(project[at..at + 4].to_vec()).unwrap();
        let end = at + 8 + word(at + 4);
        parts.push((name, &project[at + 8..end]));
        at = end;
    }
    parts
}

/// The table of this build. `ports` are those that a host is told of, and `project` is one that has
/// every part, as the plugin saves it.
pub fn of_this_build(ports: &[String], project: &[u8]) -> String {
    let mut out = INTRODUCTION.to_string();
    let mut section = |name: &str, comment: &str, lines: Vec<String>| {
        write!(out, "\n[{name}]\n").unwrap();
        if !comment.is_empty() {
            writeln!(out, "# {comment}").unwrap();
        }
        for line in lines {
            writeln!(out, "{line}").unwrap();
        }
    };

    let version = u32::from_le_bytes(project[4..8].try_into().unwrap());
    let mut saved = vec![
        format!("begins with | {}", String::from_utf8_lossy(&project[..4])),
        format!("version | {version}"),
    ];
    let names = parts(project).into_iter().map(|(name, _)| name);
    saved.extend(names.map(|name| format!("{name} | a part after the values")));
    section("saved state", "", saved);
    section("ports", "", ports.to_vec());

    let numbers = Page::ALL
        .iter()
        .map(|page| (page.number(), page_name(*page)));
    let numbers: BTreeMap<u8, &str> = numbers.collect();
    let pages = numbers
        .into_iter()
        .map(|(number, name)| format!("{number} | {name}"));
    section("pages", "", pages.collect());

    let parameter = |def: &ParamDef| {
        let stepped = if def.kind.is_stepped() {
            "stepped"
        } else {
            "smooth"
        };
        format!(
            "{} | {} | {} | {} to {} | {} | {} | {} | {stepped}",
            def.id,
            def.name,
            if def.module.is_empty() {
                "-"
            } else {
                def.module
            },
            def.min,
            def.max,
            def.default,
            kind_name(def.kind),
            kind_name(def.shown_as),
        )
    };
    section(
        "parameters",
        "id | name | module | range | value of a sound that lacks it | kind | shown as | for hosts",
        PARAMS.iter().map(parameter).collect(),
    );
    let new = PARAMS
        .iter()
        .filter(|def| def.in_new_sound() != def.default);
    section(
        NOT_FROZEN,
        "The parameters that have another value there than above. These alone may change.",
        new.map(|def| format!("{} | {}", def.id, def.in_new_sound()))
            .collect(),
    );

    let mut amounts = Vec::new();
    for (kind, _) in kinds() {
        if let Meaning::Amount(places, id, read) = meaning(kind) {
            for rules in all_rules() {
                let values = places
                    .iter()
                    .map(|place| format!("{place} = {}", digits(made_of(rules, id, *place, read))));
                let number = rules.number();
                amounts.push(format!(
                    "{} by rules {number} | {}",
                    kind_name(kind),
                    joined(values)
                ));
            }
        }
    }
    section(
        AMOUNTS,
        "What the engine makes of some values of each kind: a gain, seconds, Hz, a factor, a count.",
        amounts,
    );
    for (kind, def) in kinds() {
        if let Meaning::List(more) = meaning(kind) {
            let numbers = (def.min as usize..=def.max as usize).map(|number| number as f64);
            let lines = numbers.map(|number| {
                let line = format!(
                    "{number} | {} | {}",
                    Rules::NEWEST.format_value(def.shown_as, number),
                    more(number)
                );
                line.trim_end_matches([' ', '|']).to_string()
            });
            section(kind_name(kind), "", lines.collect());
        }
    }

    let sync = OP_SYNC.iter().zip('A'..).flat_map(|(id, follower)| {
        let leaders = choices(*id)
            .unwrap()
            .iter()
            .filter(|number| **number != 0.0);
        leaders.map(move |number| {
            let leader = made_of(Rules::NEWEST, *id, *number, |p| {
                let mut leaders = p.ops.iter().filter_map(|op| op.sync);
                leaders.next().unwrap() as f64
            });
            let leader = letters(|x| x == leader as usize).next().unwrap();
            format!("{number} of {follower} | {leader} restarts {follower}")
        })
    });
    section("sync", "", sync.collect());

    // Without the numbers that have no kind yet: those may get one.
    let kinds_of_fm = choices(OP_FM[1]).unwrap().iter().map(|number| {
        let name = Rules::NEWEST.format_value(Kind::Fm, *number);
        let raises = made_of(Rules::NEWEST, OP_FM[1], *number, |p| match p.ops[1].fm {
            FmKind::Phase => 0.0,
            FmKind::Up => 1.0,
        });
        let acts = if raises == 0.0 {
            "moves the phase"
        } else {
            "raises the frequency"
        };
        format!("{number} | {name} | {acts}")
    });
    section("fm kinds", "", kinds_of_fm.collect());
    // The same: only those that there are.
    let of_choices = |id: usize, more: &dyn Fn(f64) -> String| {
        let kind = PARAMS.iter().find(|def| def.id == id).unwrap().kind;
        let numbers = choices(id).unwrap().iter();
        let line = |number: &f64| {
            let name = Rules::NEWEST.format_value(kind, *number);
            let line = format!("{number} | {name} | {}", more(*number));
            line.trim_end_matches([' ', '|']).to_string()
        };
        numbers.map(line).collect::<Vec<String>>()
    };
    let random_levels = of_choices(LFO_RANDOM, &|number| {
        Random::from_number(number as u8).map_or(String::new(), |random| {
            let wave = [0.25, 0.75, 1.25, 1.75].map(|cycles| digits(random.at(7, cycles)));
            format!("goes through {}", joined(wave))
        })
    });
    section("random levels", "", random_levels);
    let ladders = of_choices(FILTER_LADDER, &|number| {
        let made = |read| digits(made_of(Rules::NEWEST, FILTER_LADDER, number, read));
        // Two octaves above the default frequency, where the slopes are apart.
        format!(
            "{} poles, 4 kHz times {}",
            made(|p| p.filter.ladder.into()),
            made(|p| p.filter.response(4000.0).into())
        )
    });
    section("ladders", "", ladders);
    let curves = of_choices(FILTER_SATURATION_CURVE, &|number| {
        let curve = SaturationCurve::from_number(number as u8).unwrap();
        let bent = [-3.0, -0.5, 0.5, 3.0].map(|x| digits(curve.shape(x)));
        format!("bends -3, -0.5, 0.5, 3 to {}", joined(bent))
    });
    section("saturation curves", "", curves);

    let algorithms = (1..).zip(&ALGORITHMS).map(|(number, algorithm)| {
        let ways = ('A'..).zip(algorithm.mods).flat_map(|(to, mods)| {
            letters(move |x| mods & 1 << x != 0).map(move |from| format!("{from}>{to}"))
        });
        let ways: Vec<String> = ways.collect();
        let ways = if ways.is_empty() {
            "-".into()
        } else {
            ways.join(" ")
        };
        let heard: String = letters(|x| algorithm.carriers & 1 << x != 0).collect();
        format!("{number} | {ways} | {heard}")
    });
    section(
        "algorithms",
        "number | which operator modulates which | which are heard",
        algorithms.collect(),
    );

    let targets = || Target::working().filter(|target| *target != Target::None);
    let names = targets().map(|target| format!("{} | {}", target.number(), target.name()));
    section("targets", "", names.collect());
    let mut moved = Vec::new();
    for target in targets() {
        let base = moved_from(target);
        for rules in all_rules() {
            let to = [-2.0, -1.0, -0.3, 0.3, 1.0, 2.0]
                .map(|offset| digits(rules.moved(target, base, offset)));
            let number = rules.number();
            moved.push(format!(
                "{} by rules {number} | {base} | {}",
                target.name(),
                joined(to)
            ));
        }
    }
    section(
        "how far targets go",
        "target | from | where sources lead it that add up to -200, -100, -30, 30, 100 and 200 %",
        moved,
    );
    let sources = MatrixSource::ALL.into_iter().map(|source| {
        let ids = (0..ROUTES).map(|route| matrix_target(source, route));
        let from = if source.goes_both_ways() { -1 } else { 0 };
        let name = source.name();
        format!(
            "{name} | sets the targets {}, each by the amount after it | {from} to 1",
            joined(ids)
        )
    });
    section("sources", "", sources.collect());
    out
}

/// The lines of a table by their sections and first fields, without what may change.
fn facts(table: &str) -> BTreeMap<(&str, &str), &str> {
    let mut facts = BTreeMap::new();
    let mut section = "";
    for line in table
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']');
        } else {
            let (key, _) = line.split_once(" | ").unwrap();
            let before = facts.insert((section, key), line);
            assert_eq!(before, None, "[{section}] {key} is there twice");
        }
    }
    facts
}

/// What a released table says and this build does not: each with the line it has instead.
pub fn broken(released: &str, now: &str) -> Vec<String> {
    let now = facts(now);
    let released = facts(released).into_iter();
    let frozen = released.filter(|((section, _), _)| *section != NOT_FROZEN);
    let broken = frozen.filter_map(|(key, line)| match now.get(&key) {
        Some(same) if *same == line => None,
        Some(longer) if key.0 == AMOUNTS && longer.starts_with(&format!("{line}, ")) => None,
        other => {
            let now = other.copied().unwrap_or("not there any more");
            Some(format!("[{}]\n  was {line}\n  now {now}", key.0))
        }
    });
    broken.collect()
}

/// Whether two tables say the same.
pub fn are_same(one: &str, other: &str) -> bool {
    facts(one) == facts(other)
}
