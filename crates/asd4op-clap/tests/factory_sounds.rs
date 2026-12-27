//! Goes through all files of `presets/`, so that whatever is put there is fit to come with the
//! plugin.

use asd4op_clap::factory_sounds::{FACTORY_SOUNDS, FactorySound};
use asd4op_clap::params::{PARAMS, Params};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_engine::Engine;
use asd4op_ui::{PRESET_KINDS, preset_kind};
use std::fs;
use std::path::Path;
use std::sync::Arc;

const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK: usize = 512;

/// The engine with a factory sound.
fn engine(sound: &FactorySound) -> Engine {
    let params = Params::default();
    params.load(sound.content).unwrap();
    let drawn = Arc::clone(params.drawn_waves());
    let mut engine = Engine::with_drawn_waves(SAMPLE_RATE, drawn);
    engine.set_patch(&params.patch());
    engine
}

/// The highest sample on either side while the engine plays on for so long.
fn peak(engine: &mut Engine, seconds: f32) -> f32 {
    let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
    let blocks = (seconds * SAMPLE_RATE / BLOCK as f32).ceil() as usize;
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        engine.render_stereo(&mut left, &mut right);
        for sample in left.iter().chain(&right) {
            assert!(sample.is_finite());
            peak = peak.max(sample.abs());
        }
    }
    peak
}

/// Lists all sounds with a problem at once, for whoever puts many of them there.
#[track_caller]
fn check_all(problem: impl Fn(&FactorySound) -> Option<String>) {
    let problems: Vec<String> = FACTORY_SOUNDS
        .iter()
        .filter_map(|sound| Some(format!("{}: {}", sound.name, problem(sound)?)))
        .collect();
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn every_file_of_the_folder_is_built_in() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../presets");
    // Its names are those that a preset of the user can have too, on any system.
    let names = PresetFolder::at(&folder).names();
    assert_eq!(names.len(), fs::read_dir(&folder).unwrap().count());
    assert_eq!(names.len(), FACTORY_SOUNDS.len());
    for sound in FACTORY_SOUNDS {
        let file = fs::read(folder.join(format!("{}.4op", sound.name))).unwrap();
        assert!(sound.content == file, "{}", sound.name);
    }
    // They would be the same file on some systems.
    let mut letters: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    letters.dedup();
    assert_eq!(letters.len(), names.len(), "names differ only in capitals");
}

#[test]
fn every_kind_on_the_preset_page_has_its_sounds() {
    let counts = PRESET_KINDS.map(|kind| {
        let kinds = FACTORY_SOUNDS.iter().map(|sound| preset_kind(sound.name));
        (kind, kinds.filter(|other| *other == Some(kind)).count())
    });
    let expected = [
        ("bass", 13),
        ("brass", 2),
        ("chord", 5),
        ("clap", 2),
        ("crash", 1),
        ("fm", 9),
        ("fx", 6),
        ("hat", 4),
        ("keys", 5),
        ("kick", 5),
        ("lead", 11),
        ("pad", 5),
        ("perc", 6),
        ("pluck", 5),
        ("ride", 2),
        ("snare", 2),
        ("strings", 2),
        ("wind", 2),
    ];
    assert_eq!(counts, expected);
    check_all(|sound| {
        let kind = preset_kind(sound.name);
        let first = sound.name.split(' ').next();
        (kind != first).then(|| format!("is shown as {kind:?}"))
    });
}

#[test]
fn every_value_is_known_and_taken_as_it_is() {
    check_all(|sound| {
        let params = Params::default();
        if let Err(problem) = params.load(sound.content) {
            return Some(problem.to_string());
        }
        let (header, rest) = sound.content.split_at(12);
        let count = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
        let (values, waves) = rest.split_at(8 * count);
        let mut seen = Vec::new();
        for entry in values.chunks(8) {
            let id = u32::from_le_bytes(entry[..4].try_into().unwrap()) as usize;
            let value = f32::from_le_bytes(entry[4..].try_into().unwrap());
            let Some(def) = PARAMS.iter().find(|def| def.id == id) else {
                return Some(format!("no parameter has the id {id}"));
            };
            if seen.contains(&id) {
                return Some(format!("{} is there twice", def.name));
            }
            if params.get(id) != f64::from(value) {
                return Some(format!("{} cannot be {value}", def.name));
            }
            seen.push(id);
        }
        // Only the drawn waves may follow, and nothing of a project, such as the name of
        // another preset.
        let written = params.save();
        (waves != &written[12 + 8 * PARAMS.len()..])
            .then(|| "something unknown follows the values".to_string())
    });
}

#[test]
fn each_makes_sound_and_falls_silent_after_the_key() {
    // As long as the longest release takes.
    const PATIENCE_S: usize = 20;
    check_all(|sound| {
        let mut heard = 0.0f32;
        // A bass may leave little of a high note, and a high sound little of a low one.
        for key in [36, 60] {
            let mut engine = engine(sound);
            engine.note_on(key, 0.8);
            heard = heard.max(peak(&mut engine, 2.0));
            engine.note_off(key);
            for _ in 0..PATIENCE_S {
                if engine.active_voices() == 0 {
                    break;
                }
                peak(&mut engine, 1.0);
            }
            let left = peak(&mut engine, 0.1);
            if left > 0.0 {
                return Some(format!(
                    "still sounds after {PATIENCE_S} s, with a peak of {left}"
                ));
            }
        }
        // -40 dB
        (heard < 0.01).then(|| format!("a note is hardly heard, its peak is {heard}"))
    });
}

/// A chord of four, and for what is only ever played one note at a time, single notes: checked as
/// chords, kicks, basses, percussion and effects would have to be far too quiet.
#[test]
fn nothing_clips_the_way_it_is_played() {
    let clips = |sound: &FactorySound, keys: &[u8]| {
        let mut engine = engine(sound);
        for key in keys {
            engine.note_on(*key, 0.8);
        }
        let loudest = peak(&mut engine, 4.0);
        (loudest > 1.0).then(|| format!("the peak of the keys {keys:?} is {loudest}"))
    };
    check_all(|sound| {
        if ["kick", "bass", "perc", "fx"]
            .iter()
            .any(|kind| sound.name.starts_with(kind))
        {
            [28, 32, 36, 43, 48, 60]
                .iter()
                .find_map(|key| clips(sound, &[*key]))
        } else {
            clips(sound, &[48, 55, 60, 64])
        }
    });
}
