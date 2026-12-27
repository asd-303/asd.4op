//! The end of a note whose filter still sounds: it rings out, a voice always ends, and it does not take a
//! place from a note.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{Engine, FilterPatch, FilterType, Patch, Rules, Shape, Tap, VoiceMode};
use std::f32::consts::TAU;

const KEY: u8 = 45;
const RATES: [f32; 2] = [44_100.0, 96_000.0];
const MODES: [VoiceMode; 3] = [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato];
/// The algorithm in which all operators are heard and none moves another.
const ALL_PARALLEL: u8 = 11;

fn env(release_s: f32) -> EnvParams {
    EnvParams {
        attack_s: 0.0,
        decay_s: 0.0,
        sustain: 1.0,
        release_s,
    }
}

/// A saw that is over 9 ms after the key goes up, through a filter.
fn short(filter: FilterPatch) -> Patch {
    let mut patch = Patch {
        algorithm: ALL_PARALLEL,
        gain: 0.5,
        filter: FilterPatch { on: true, ..filter },
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = env(0.009);
        // A straight line.
        op.env_shape.release_curve = 0.0;
    }
    patch.ops[0].level = 1.0;
    patch.ops[0].wave.shape = Shape::Triangle;
    patch
}

/// The same with an operator that is silent and takes long, so that the voice stays and all that the filter
/// holds is heard.
fn never_cut(mut patch: Patch) -> Patch {
    patch.ops[3].env = env(20.0);
    patch
}

fn low(hz: f32, resonance: f32) -> FilterPatch {
    FilterPatch {
        hz,
        resonance,
        ..FilterPatch::default()
    }
}

/// Every type with both slopes, with and without resonance and drive.
fn filters(hz: f32) -> Vec<FilterPatch> {
    let mut filters = Vec::new();
    for filter_type in FilterType::ALL {
        for steep in [false, true] {
            for (resonance, drive) in [(0.0, 0.0), (1.0, 0.0), (0.3, 0.5)] {
                filters.push(FilterPatch {
                    filter_type,
                    steep,
                    drive,
                    ..low(hz, resonance)
                });
            }
        }
    }
    filters
}

fn engine(patch: &Patch, rate: f32) -> Engine {
    let mut engine = Engine::new(rate);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, seconds: f32, rate: f32) -> Vec<f32> {
    let mut sound = vec![0.0; (seconds * rate) as usize];
    for block in sound.chunks_mut(100) {
        engine.render(block);
    }
    sound
}

/// A note of 50 ms and a little more, and so long after it.
fn note(patch: &Patch, rate: f32, more: f32, after: f32) -> Vec<f32> {
    let mut engine = engine(patch, rate);
    engine.note_on(KEY, 1.0);
    let mut sound = render(&mut engine, 0.05 + more, rate);
    engine.note_off(KEY);
    sound.extend(render(&mut engine, after, rate));
    sound
}

fn furthest(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    let apart = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    apart.fold(0.0, f32::max)
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, s| most.max(s.abs()))
}

fn sharpest(sound: &[f32]) -> f32 {
    let bends = sound.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs());
    bends.fold(0.0, f32::max)
}

#[test]
fn the_filter_rings_out_as_if_the_voice_never_ended() {
    for rate in RATES {
        for filter in filters(330.0) {
            for (mode, copies) in [(MODES[0], 1), (MODES[0], 4), (MODES[1], 1), (MODES[2], 3)] {
                let mut patch = short(filter);
                patch.playing.mode = mode;
                patch.global.unison.voices = copies;
                // Anywhere in the wave.
                for more in [0.0, 0.003] {
                    let sound = note(&patch, rate, more, 0.25);
                    let whole = note(&never_cut(patch), rate, more, 0.25);
                    let apart = furthest(&sound, &whole);
                    let what = format!("{mode:?}, {copies}, {rate}, {filter:?}: {apart}");
                    // -80 dB in each of the copies, whose sum is at most some times as high.
                    assert!(apart < 5e-4, "{what}");
                }
            }
        }
    }
}

/// The bass that this was found with.
#[test]
fn a_low_note_was_cut_and_is_not_any_more() {
    let cut = |rules: Rules| {
        let patch = Patch {
            rules,
            ..short(low(113.0, 0.0))
        };
        let apart = [0.0, 0.001, 0.002, 0.003, 0.004].map(|more| {
            furthest(
                &note(&patch, 44_100.0, more, 0.2),
                &note(&never_cut(patch), 44_100.0, more, 0.2),
            )
        });
        apart.into_iter().fold(0.0, f32::max)
    };
    assert!(cut(Rules::NEWEST) < 2e-4);
    // Sounds from before keep it.
    assert!(cut(Rules::FIRST) > 0.02);
}

#[test]
fn a_voice_always_ends() {
    for rate in RATES {
        for hz in [20.0, 113.0, 20_000.0] {
            for filter in filters(hz) {
                let mut patch = short(filter);
                patch.ops[0].env.release_s = 0.0;
                let mut engine = engine(&patch, rate);
                engine.note_on(24, 1.0);
                render(&mut engine, 0.3, rate);
                engine.note_off(24);
                // The slowest there is: 20 Hz with full resonance.
                render(&mut engine, 2.0, rate);
                assert_eq!(engine.active_voices(), 0, "{rate}, {filter:?}");
                assert_eq!(peak(&render(&mut engine, 0.01, rate)), 0.0);
            }
        }
    }
}

/// So does one of which something else than the mix is heard, where nothing goes through the filter.
#[test]
fn a_voice_ends_at_every_tap() {
    let mut engine = engine(&short(low(113.0, 1.0)), 44_100.0);
    engine.note_on(KEY, 1.0);
    render(&mut engine, 0.1, 44_100.0);
    engine.set_tap(Tap::Op(0));
    engine.note_off(KEY);
    render(&mut engine, 0.02, 44_100.0);
    assert_eq!(engine.active_voices(), 0);
}

#[test]
fn without_a_filter_a_note_ends_with_its_operators() {
    for (rules, on) in [
        (Rules::NEWEST, false),
        (Rules::FIRST, false),
        (Rules::FIRST, true),
    ] {
        let mut patch = short(low(113.0, 1.0));
        (patch.rules, patch.filter.on) = (rules, on);
        let mut engine = engine(&patch, 44_100.0);
        engine.note_on(KEY, 1.0);
        render(&mut engine, 0.05, 44_100.0);
        engine.note_off(KEY);
        render(&mut engine, 0.0095, 44_100.0);
        assert_eq!(engine.active_voices(), 0, "{rules:?}, {on}");
    }
}

#[test]
fn a_filter_that_is_changed_while_it_rings_out_does_not_click() {
    type Set = fn(&mut FilterPatch);
    let changes: [(&str, Set); 7] = [
        ("off", |filter| filter.on = false),
        ("high", |filter| filter.filter_type = FilterType::High),
        ("steep", |filter| filter.steep = true),
        ("frequency", |filter| filter.hz = 900.0),
        ("resonance", |filter| filter.resonance = 0.0),
        ("ladder", |filter| filter.ladder = 4),
        ("saturation", |filter| filter.saturation = 0.3),
    ];
    for rate in RATES {
        for (what, set) in changes {
            let patch = short(low(330.0, 1.0));
            let mut changed = patch;
            set(&mut changed.filter);
            for wait in [0.010, 0.011, 0.012] {
                let mut engine = engine(&patch, rate);
                engine.note_on(KEY, 1.0);
                render(&mut engine, 0.05, rate);
                engine.note_off(KEY);
                let mut sound = render(&mut engine, wait, rate);
                assert_eq!(engine.active_voices(), 1);
                engine.set_patch(&changed);
                let at = sound.len();
                sound.extend(render(&mut engine, 0.5, rate));
                assert_eq!(engine.active_voices(), 0, "{what} does not end");
                let sharp = sharpest(&sound[at - 2..]);
                // As a sine at the highest frequency here, and the ways to the new filter and out of the
                // old one, both in 5 ms.
                let loud = peak(&sound[at - (0.003 * rate) as usize..at]);
                let most = loud * ((TAU * 900.0 / rate).powi(2) + 2.4 / (0.005 * rate));
                assert!(sharp < most, "{what}, {rate}, {wait}: {sharp}, not {most}");
            }
        }
    }
}

/// The two together are what each of them is alone.
#[test]
fn a_new_note_leaves_what_rings_out_as_it_is() {
    const SR: f32 = 44_100.0;
    let patch = short(low(200.0, 1.0));
    let play = |first: bool, second: bool| {
        let mut engine = engine(&patch, SR);
        if first {
            engine.note_on(KEY, 1.0);
        }
        let mut sound = render(&mut engine, 0.05, SR);
        engine.note_off(KEY);
        sound.extend(render(&mut engine, 0.015, SR));
        assert_eq!(engine.active_voices(), usize::from(first));
        if second {
            // The same key, which has gone up.
            engine.note_on(KEY, 0.5);
        }
        assert_eq!(
            engine.active_voices(),
            usize::from(first) + usize::from(second)
        );
        sound.extend(render(&mut engine, 0.2, SR));
        sound
    };
    let (first, second) = (play(true, false), play(false, true));
    let sum: Vec<f32> = first.iter().zip(&second).map(|(a, b)| a + b).collect();
    assert!(furthest(&play(true, true), &sum) < 1e-6);
}

/// With one voice, whether by the mode or by the number of voices, what rings out makes room for the next
/// note, and does not click.
#[test]
fn what_rings_out_makes_room_where_there_is_one_voice() {
    for rate in RATES {
        for mode in MODES {
            let mut patch = short(low(200.0, 1.0));
            patch.playing.mode = mode;
            patch.global.voices = 1;
            // Nothing is heard of the second note.
            patch.global.volume_by_velocity = 1.0;
            let mut engine = engine(&patch, rate);
            engine.note_on(KEY, 1.0);
            render(&mut engine, 0.05, rate);
            engine.note_off(KEY);
            let mut sound = render(&mut engine, 0.012, rate);
            let at = sound.len();
            engine.note_on(52, 0.0);
            assert_eq!(engine.active_voices(), 2, "{mode:?}");
            sound.extend(render(&mut engine, 0.0055, rate));
            assert_eq!(engine.active_voices(), 1, "{mode:?}");
            let loud = peak(&sound[at - (0.005 * rate) as usize..at]);
            assert!(loud > 0.05, "{mode:?}: {loud}");
            let step = (sound[at] - sound[at - 1]).abs();
            assert!(step < 0.05 * loud, "{mode:?}: {step} of {loud}");
            assert!(sharpest(&sound[at - 2..]) < 0.02 * loud, "{mode:?}");
        }
    }
}

/// What rings out takes no voice from a note, and there are never more voices than the sound has, but for
/// those that fade.
#[test]
fn a_note_is_never_taken_for_what_rings_out() {
    const SR: f32 = 44_100.0;
    for mode in MODES {
        let mut patch = short(low(20.0, 1.0));
        patch.global.voices = 4;
        patch.playing.mode = mode;
        let voices = if mode == VoiceMode::Poly { 4 } else { 1 };
        let mut engine = engine(&patch, SR);
        if mode == VoiceMode::Poly {
            engine.note_on(30, 1.0);
        }
        for n in 0..60 {
            let key = 40 + n % 24;
            engine.note_on(key, 1.0);
            render(&mut engine, 0.01, SR);
            engine.note_off(key);
            render(&mut engine, 0.02, SR);
            let active = engine.active_voices();
            assert!(active <= voices, "{mode:?}, {n}: {active}");
        }
        if mode == VoiceMode::Poly {
            // Long after all the others have rung out, the held one is still there.
            render(&mut engine, 2.0, SR);
            assert_eq!(engine.active_voices(), 1);
            engine.limit_notes(1);
            render(&mut engine, 0.01, SR);
            assert_eq!(engine.active_voices(), 1);
        }
    }
}
