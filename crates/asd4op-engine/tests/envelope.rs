//! The envelopes: levels, curves, loops and times scaled by the global Time, velocity and key.

use asd4op_engine::env::{EnvParams, EnvShape, Looping};
use asd4op_engine::params::*;
use asd4op_engine::{Engine, OP_A, OP_B, Patch, Rules, Tap, Transport};

const SR: f32 = 48_000.0;

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

/// A project from before the envelopes had levels, curves and loops: the values of the knobs
/// there were then, and nothing else.
fn old_project(changes: &[(usize, f64)]) -> asd4op_engine::Patch {
    let patch = patch(|id| {
        let changed = changes.iter().find(|(own, _)| *own == id);
        changed.map_or(param(id).default, |(_, value)| *value)
    });
    // As in asd.4op 0.1.0 and before.
    Patch {
        rules: Rules::FIRST,
        ..patch
    }
}

/// Notes held, pressed again while they sound, let go, and their releases.
fn performance(changes: &[(usize, f64)]) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.set_patch(&old_project(changes));
    engine.note_on(48, 0.8);
    engine.note_on(60, 1.0);
    let mut sound = render(&mut engine, 2400);
    engine.note_on(48, 0.5);
    sound.extend(render(&mut engine, 4000));
    engine.note_off(60);
    engine.note_on(67, 0.7);
    sound.extend(render(&mut engine, 3000));
    engine.release_all();
    sound.extend(render(&mut engine, 6600));
    sound
}

/// `fixtures/before-envelope-shapes.f32` holds what these projects sounded like in asd.4op 811cc7e,
/// before the envelopes had levels, curves and loops, as bare little-endian samples. Never
/// change it: old projects have to sound as they did.
#[test]
fn old_projects_render_the_same_samples() {
    // The sine comes from the system, and another version of it may differ in the last bit.
    const ROUNDING: f32 = 1e-5;
    let op = |x: usize, n: usize| OP_BASE[x] + n;
    let projects: [&[(usize, f64)]; 4] = [
        &[],
        // Slow attacks pressed again from where they are, and a quick release.
        &[
            (op(0, 3), 0.35),
            (op(1, 3), 0.3),
            (op(0, 6), 0.2),
            (op(1, 5), 0.9),
        ],
        // The filter's envelope sweeps.
        &[
            (FILTER_ON, 1.0),
            (FILTER_ENVELOPE, 0.7),
            (FILTER_ATTACK, 0.3),
            (FILTER_DECAY, 0.3),
            (FILTER_SUSTAIN, 0.2),
            (FILTER_RELEASE, 0.25),
            (FILTER_RESONANCE, 0.4),
        ],
        // One voice, pressed again while it sounds.
        &[
            (VOICE_MODE, 1.0),
            (op(0, 3), 0.3),
            (op(1, 4), 0.3),
            (op(1, 5), 0.0),
        ],
    ];
    let sound: Vec<f32> = projects.iter().flat_map(|p| performance(p)).collect();
    let (expected, _) = include_bytes!("fixtures/before-envelope-shapes.f32").as_chunks::<4>();
    assert_eq!(sound.len(), expected.len());
    for (n, (a, b)) in sound.iter().zip(expected).enumerate() {
        let b = f32::from_le_bytes(*b);
        assert!((a - b).abs() <= ROUNDING, "sample {n}: {a}, not {b}");
    }
}

/// Operator A alone at 1 kHz, starting at its crest, so that every 48th sample of its output is
/// its envelope's level. Its envelope is 100 ms for each segment, on straight lines.
fn crests(shape: EnvShape) -> Patch {
    let mut patch = Patch::default();
    let a = &mut patch.ops[OP_A];
    a.level = 1.0;
    a.fixed = true;
    a.fixed_hz = 1000.0;
    a.phase = 90.0;
    a.env = EnvParams {
        attack_s: 0.1,
        decay_s: 0.1,
        sustain: 0.5,
        release_s: 0.1,
    };
    a.env_shape = EnvShape {
        initial: 0.2,
        peak: 0.9,
        attack_curve: 0.0,
        decay_curve: 0.0,
        release_curve: 0.0,
        ..shape
    };
    patch.ops[OP_B].level = 0.0;
    patch
}

const MS: usize = 48;

/// A's envelope every millisecond, for a note held `held_ms`.
fn levels(patch: &Patch, key: u8, velocity: f32, held_ms: usize, ms: usize) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(key, velocity);
    let mut sound = render(&mut engine, held_ms * MS);
    engine.note_off(key);
    sound.extend(render(&mut engine, (ms - held_ms) * MS));
    sound.iter().step_by(MS).copied().collect()
}

#[track_caller]
fn assert_same_shape(faster: &[f32], as_set: &[f32], factor: usize, case: &str) {
    for (ms, level) in faster.iter().enumerate().take(as_set.len() / factor) {
        let expected = as_set[ms * factor];
        assert!(
            (level - expected).abs() < 3e-3,
            "{case}, {ms} ms: {level}, not {expected}"
        );
    }
}

// Criterion 3
#[test]
fn time_at_50_percent_halves_every_segment() {
    let as_set = crests(EnvShape::default());
    let halved = Patch {
        envelope_time: 0.5,
        ..as_set
    };
    let slow = levels(&as_set, 60, 1.0, 300, 450);
    assert!((slow[100] - 0.9).abs() < 2e-3 && (slow[250] - 0.5).abs() < 2e-3);
    let fast = levels(&halved, 60, 1.0, 150, 225);
    assert_same_shape(&fast, &slow, 2, "Time 50 %");
    // The knob's text says so too.
    let time = parse_value(Kind::EnvelopeTime, "50 %").unwrap();
    let from_knob = patch(|id| {
        if id == ENVELOPE_TIME {
            time
        } else {
            param(id).default
        }
    });
    assert!((from_knob.envelope_time - 0.5).abs() < 1e-6);
    assert_eq!(patch(|id| param(id).default).envelope_time, 1.0);
}

// Criterion 3
#[test]
fn time_at_50_percent_halves_the_pitch_and_filter_envelopes_too() {
    let mut as_set = Patch::default();
    as_set.pitch_envelope.amount = 12.0;
    as_set.pitch_envelope.attack_s = 0.05;
    as_set.pitch_envelope.decay_s = 0.2;
    as_set.filter.on = true;
    as_set.filter.envelope = 1.0;
    as_set.filter.env.attack_s = 0.3;
    let halved = Patch {
        envelope_time: 0.5,
        ..as_set
    };
    let times_two = |patch: &Patch| {
        let mut engine = Engine::new(SR);
        engine.set_patch(patch);
        engine.note_on(60, 1.0);
        render(&mut engine, 24_000)
    };
    // A sound whose envelopes run twice as fast is the same sound until they have arrived:
    // so instead, the halved one is compared with the one at twice the sample rate.
    let mut doubled = Engine::new(2.0 * SR);
    doubled.set_patch(&as_set);
    doubled.note_on(60, 1.0);
    let slow = render(&mut doubled, 48_000);
    let fast = times_two(&halved);
    // The phases of the operators run at another speed, so the loudness is compared.
    let loud = |sound: &[f32]| sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    for (n, chunk) in fast.chunks(480).enumerate() {
        let other = &slow[n * 960..(n + 1) * 960];
        let (a, b) = (loud(chunk), loud(other));
        assert!((a - b).abs() < 0.05, "{n}: {a}, not {b}");
    }
}

// Criterion 3
#[test]
fn velocity_and_key_make_the_times_shorter_or_longer() {
    let as_set = levels(&crests(EnvShape::default()), 60, 1.0, 300, 450);
    let by = |velocity: f32, key: f32| {
        crests(EnvShape {
            time_by_velocity: velocity,
            time_by_key: key,
            ..EnvShape::default()
        })
    };
    // Hard notes shorter, soft ones longer, and the other way round.
    let hard = levels(&by(1.0, 0.0), 60, 1.0, 150, 225);
    assert_same_shape(&hard, &as_set, 2, "hard");
    let soft = levels(&by(-1.0, 0.0), 60, 0.0, 150, 225);
    assert_same_shape(&soft, &as_set, 2, "soft, the other way");
    let slow = levels(&by(-1.0, 0.0), 60, 1.0, 600, 900);
    assert_same_shape(&as_set[..450], &slow, 2, "hard, the other way");
    // High notes shorter, low ones longer, and the other way round.
    let high = levels(&by(0.0, 1.0), 72, 1.0, 150, 225);
    assert_same_shape(&high, &as_set, 2, "an octave up");
    let low = levels(&by(0.0, -1.0), 48, 1.0, 150, 225);
    assert_same_shape(&low, &as_set, 2, "an octave down, the other way");
    let longer = levels(&by(0.0, 1.0), 48, 1.0, 600, 900);
    assert_same_shape(&as_set[..450], &longer, 2, "an octave down");
}

// Criterion 1
#[test]
fn levels_and_straight_curves_give_the_shape_drawn() {
    let shape = EnvShape {
        end: 0.3,
        ..EnvShape::default()
    };
    let levels = levels(&crests(shape), 60, 1.0, 300, 500);
    let along = |from: f32, to: f32, ms: usize| from + (to - from) * ms as f32 / 100.0;
    for ms in 0..100 {
        let close = |level: f32, expected: f32| (level - expected).abs() < 3e-3;
        assert!(close(levels[ms], along(0.2, 0.9, ms)), "attack, {ms} ms");
        assert!(
            close(levels[100 + ms], along(0.9, 0.5, ms)),
            "decay, {ms} ms"
        );
        assert!(
            close(levels[300 + ms], along(0.5, 0.3, ms)),
            "release, {ms} ms"
        );
    }
    // A note whose end level is not silent ends without a click, and does end.
    // The release took exactly its time, so this is the first sample of the way from there to silence.
    let first_step = 1.0 / (0.005 * SR);
    assert!((levels[400] - (0.3 - first_step)).abs() < 1e-3);
    // The end fades out in 5 ms once every carrier is there.
    assert_eq!(levels[406], 0.0);
    assert_eq!(levels[499], 0.0);
}

#[test]
fn an_end_level_that_is_not_silent_fades_out_and_lets_the_voice_go() {
    let shape = EnvShape {
        end: 1.0,
        ..EnvShape::default()
    };
    let mut engine = Engine::new(SR);
    engine.set_patch(&crests(shape));
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    render(&mut engine, 4800);
    engine.note_off(60);
    let sound = render(&mut engine, 24_000);
    assert_eq!(engine.active_voices(), 0);
    // No faster than a 2 ms swing from one end to the other.
    let steepest = sound
        .windows(2)
        .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(steepest < 0.14, "{steepest}");
}

/// Operator A's envelope every millisecond while the host's song plays at the tempos given,
/// each from a sample on, starting at `beats`.
fn with_song(shape: EnvShape, beats: f64, tempos: &[(usize, f64)], ms: usize) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    let mut patch = crests(shape);
    // On at once, back to nothing in 20 ms.
    patch.ops[OP_A].env.attack_s = 0.0;
    patch.ops[OP_A].env.decay_s = 0.02;
    patch.ops[OP_A].env.sustain = 0.0;
    engine.set_patch(&patch);
    engine.set_tap(Tap::Op(OP_A));
    engine.set_transport(&Transport {
        tempo: Some(tempos[0].1),
        tempo_step: 0.0,
        beats: Some(beats),
    });
    engine.note_on(60, 1.0);
    let mut sound = Vec::new();
    // Blocks of an awkward size, split where the tempo changes, as a host would.
    let mut cuts: Vec<usize> = (0..ms * MS).step_by(389).collect();
    cuts.extend(tempos.iter().map(|(at, _)| *at));
    cuts.sort_unstable();
    cuts.dedup();
    cuts.push(ms * MS);
    for pair in cuts.windows(2) {
        if let Some((_, tempo)) = tempos.iter().find(|(at, _)| *at == pair[0]) {
            engine.set_transport(&Transport {
                tempo: Some(*tempo),
                tempo_step: 0.0,
                beats: None,
            });
        }
        sound.extend(render(&mut engine, pair[1] - pair[0]));
    }
    sound
}

/// The samples at which an attack starts again.
fn restarts(sound: &[f32]) -> Vec<usize> {
    let crests: Vec<f32> = sound.iter().step_by(MS).copied().collect();
    let up = |n: &usize| crests[*n] > crests[n - 1] + 0.3;
    (1..crests.len()).filter(up).map(|n| n * MS).collect()
}

// Criterion 2
#[test]
fn a_synced_loop_starts_on_the_steps_of_the_song_as_its_tempo_changes() {
    // 1/16 notes at 145 beats a minute, from 0.1 beats past a step; then 90.
    let shape = EnvShape {
        looping: Looping::Synced(0.25),
        ..EnvShape::default()
    };
    let change = 48_000;
    let sound = with_song(shape, 3.1, &[(0, 145.0), (change, 90.0)], 2000);
    let mut expected = Vec::new();
    let mut beats = 3.1;
    for n in 0..2000 * MS {
        let tempo = if n < change { 145.0 } else { 90.0 };
        let next = beats + tempo / 60.0 / f64::from(SR);
        if (next / 0.25).floor() > (beats / 0.25).floor() {
            expected.push(n + 1);
        }
        beats = next;
    }
    let found = restarts(&sound);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (found, expected) in found.iter().zip(&expected) {
        // Seen on the next crest of the tone.
        assert!(
            (0..=MS).contains(&(found - expected)),
            "{found}, not {expected}"
        );
    }
}

// Criterion 2
#[test]
fn a_beat_loop_counts_beats_from_the_note() {
    let shape = EnvShape {
        looping: Looping::Beats(0.75),
        ..EnvShape::default()
    };
    // 0.75 beats are 375 ms at 120 beats a minute, wherever the song is.
    for beats in [0.0, 3.3] {
        let sound = with_song(shape, beats, &[(0, 120.0)], 1600);
        let found: Vec<usize> = restarts(&sound).iter().map(|n| n / MS).collect();
        for (found, expected) in found.iter().zip([375, 750, 1125, 1500]) {
            assert!((found - expected) <= 1, "{beats}: {found}, not {expected}");
        }
        assert_eq!(found.len(), 4, "{beats}");
    }
}

// Criterion 5
#[test]
fn every_new_parameter_starts_as_envelopes_always_were() {
    let defaults = patch(|id| param(id).default);
    for op in defaults.ops {
        assert_eq!(op.env_shape, EnvShape::default());
    }
    assert_eq!(defaults.filter.env_shape, EnvShape::default());
    assert_eq!(defaults.envelope_time, 1.0);
}

// Criterion 5
#[test]
fn each_envelope_reads_its_own_parameters() {
    for (envelope, base) in ENV_BASE.into_iter().enumerate() {
        let names = [
            "Initial",
            "Peak",
            "End",
            "Attack Curve",
            "Decay Curve",
            "Release Curve",
            "Loop",
            "Loop Beats",
            "Loop Step",
            "Time by Velocity",
            "Time by Key",
        ];
        let who = ["A", "B", "C", "D", "Filter"][envelope];
        for (n, name) in names.into_iter().enumerate() {
            assert_eq!(param(base + n).name, format!("{who} {name}"));
        }
        let values = [0.1, 0.2, 0.3, -0.4, 0.5, -0.6, 2.0, 0.5, 12.0, 0.7, -0.8];
        let read = patch(|id| match id.checked_sub(base) {
            Some(n) if n < ENV_PARAMS => values[n],
            _ => param(id).default,
        });
        let shape = if envelope == FILTER_ENV {
            read.filter.env_shape
        } else {
            read.ops[envelope].env_shape
        };
        let expected = EnvShape {
            initial: 0.1,
            peak: 0.2,
            end: 0.3,
            attack_curve: -0.4,
            decay_curve: 0.5,
            release_curve: -0.6,
            looping: Looping::Beats(1.0),
            time_by_velocity: 0.7,
            time_by_key: -0.8,
        };
        assert_eq!(shape, expected, "{who}");
        // The step of the song, for a loop that follows it.
        let synced = patch(|id| match id.checked_sub(base) {
            Some(6) => 3.0,
            Some(8) => 15.0,
            _ => param(id).default,
        });
        let synced = if envelope == FILTER_ENV {
            synced.filter.env_shape
        } else {
            synced.ops[envelope].env_shape
        };
        assert_eq!(synced.looping, Looping::Synced(0.5), "{who}");
    }
}

// Criterion 5
#[test]
fn the_new_values_read_and_type_as_text() {
    for (number, name) in ["off", "free", "beats", "sync", "one shot"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(format_value(Kind::Loop, number as f64), name);
        assert_eq!(parse_value(Kind::Loop, name), Some(number as f64));
    }
    assert_eq!(parse_value(Kind::Loop, " One Shot "), Some(4.0));
    assert_eq!(parse_value(Kind::Loop, "forever"), None);
    assert_eq!(format_value(Kind::Loop, 9.0), "one shot");
    assert!(Kind::Loop.is_stepped());

    for (value, text) in [(0.0, "0.062 beats"), (0.5, "1 beat"), (0.625, "2.00 beats")] {
        let shown = format_value(Kind::Beats, value);
        assert_eq!(shown, text);
    }
    assert_eq!(format_value(Kind::Beats, 1.0), "16.0 beats");
    let beats = |text| parse_value(Kind::Beats, text).map(loop_beats);
    let close = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-9, "{a:?}, not {b}");
    close(beats("3 beats"), 3.0);
    close(beats("1 beat"), 1.0);
    close(beats("0.5"), 0.5);
    close(beats("100 beats"), 16.0);
    assert_eq!(parse_value(Kind::Beats, "0 beats"), None);

    for (value, text) in [(0.0, "1.00 %"), (2.0 / 3.0, "100 %"), (1.0, "1000 %")] {
        assert_eq!(format_value(Kind::EnvelopeTime, value), text);
    }
    let factor = |text| parse_value(Kind::EnvelopeTime, text).map(time_factor);
    close(factor("50 %"), 0.5);
    close(factor("250"), 2.5);
    close(factor("5000 %"), 10.0);
    assert_eq!(parse_value(Kind::EnvelopeTime, "-5 %"), None);
    for kind in [Kind::Beats, Kind::EnvelopeTime] {
        for value in [0.0, 0.1, 0.37, 0.8, 1.0] {
            let back = parse_value(kind, &format_value(kind, value)).unwrap();
            assert!((back - value).abs() < 1e-3, "{kind:?}: {value}");
        }
    }
}

/// Hosts know them by these, and projects hold their values, so none of it ever changes.
#[test]
fn the_envelope_parameters_never_change() {
    let time = param(ENVELOPE_TIME);
    assert_eq!(
        (time.id, time.name, time.module),
        (300, "Envelope Time", "")
    );
    assert_eq!(
        (time.min, time.max, time.kind),
        (0.0, 1.0, Kind::EnvelopeTime)
    );
    assert_eq!(ENV_BASE, [304, 320, 336, 352, 368]);
    let expected = [
        (0.0, 1.0, 0.0, Kind::Percent),
        (0.0, 1.0, 1.0, Kind::Percent),
        (0.0, 1.0, 0.0, Kind::Percent),
        (-1.0, 1.0, 0.0, Kind::SignedPercent),
        (-1.0, 1.0, 1.0, Kind::SignedPercent),
        (-1.0, 1.0, 1.0, Kind::SignedPercent),
        (0.0, 4.0, 0.0, Kind::Loop),
        (0.0, 1.0, 0.5, Kind::Beats),
        (0.0, 21.0, 12.0, Kind::NoteLength),
        (-1.0, 1.0, 0.0, Kind::SignedPercent),
        (-1.0, 1.0, 0.0, Kind::SignedPercent),
    ];
    let modules = [
        "Operator A",
        "Operator B",
        "Operator C",
        "Operator D",
        "Filter",
    ];
    for (base, module) in ENV_BASE.into_iter().zip(modules) {
        for (n, (min, max, default, kind)) in expected.into_iter().enumerate() {
            let def = param(base + n);
            assert_eq!(
                (def.min, def.max, def.default),
                (min, max, default),
                "{}",
                def.name
            );
            assert_eq!((def.kind, def.module), (kind, module), "{}", def.name);
        }
    }
}
