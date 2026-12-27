//! With the ladder or the saturation on, the volume of a note acts after them: a filter that sounds on by
//! itself fades with its note, and nothing that a note does makes a click.

use asd4op_engine::env::{EnvParams, EnvShape, Looping};
use asd4op_engine::{
    Engine, FilterPatch, FilterType, Patch, Playing, SaturationCurve, Shape, VoiceMode, key_to_hz,
};

const SR: f32 = 48_000.0;
const KEY: u8 = 45;

/// The volume takes a millisecond to half of it, and as long all the way up again, at the least.
const FALL: f32 = std::f32::consts::LN_2 / (0.001 * SR);
const RISE: f32 = 1.0 / (0.001 * SR);

fn env(attack_s: f32, decay_s: f32, sustain: f32, release_s: f32) -> EnvParams {
    EnvParams {
        attack_s,
        decay_s,
        sustain,
        release_s,
    }
}

const FILTER_HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.0,
};

/// A sine into a filter that sounds on by itself at 330 Hz, as soft as the click would be loud.
fn whistling(poles: u8, level: f32, env: EnvParams) -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        algorithm: 11,
        filter: FilterPatch {
            on: true,
            ladder: poles,
            hz: 330.0,
            resonance: 1.0,
            env: FILTER_HELD,
            ..FilterPatch::default()
        },
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = env;
    }
    patch.ops[0].level = level;
    patch
}

/// Sounds on for the longest without a ladder, and is bent after the filter.
fn ringing(curve: SaturationCurve, env: EnvParams) -> Patch {
    let mut patch = whistling(0, 0.5, env);
    patch.filter.filter_type = FilterType::Low;
    patch.filter.saturation = 0.3;
    patch.filter.saturation_curve = curve;
    patch
}

fn render(engine: &mut Engine, seconds: f32) -> Vec<f32> {
    let mut sound = vec![0.0; (seconds * SR) as usize];
    // In blocks of a host.
    for block in sound.chunks_mut(256) {
        engine.render(block);
    }
    sound
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// The sharpest bend in a sound. A wave that is cut off has one as large as it is high there, and the end of
/// a fade one as large as its step.
fn sharpest(sound: &[f32]) -> f32 {
    let bends = sound.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs());
    bends.fold(0.0, f32::max)
}

/// Plays with an engine and gives all that it made, with the silence after it.
fn played(patch: &Patch, play: impl Fn(&mut Engine, &mut Vec<f32>)) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    let mut sound = Vec::new();
    play(&mut engine, &mut sound);
    sound.extend(render(&mut engine, 0.15));
    assert_eq!(engine.active_voices(), 0, "it has not ended");
    sound
}

/// The sharpest bend that a sound has while nothing happens to it.
fn steady(patch: &Patch) -> f32 {
    let mut held = *patch;
    for op in &mut held.ops {
        op.env = env(0.0, 0.0, 1.0, 0.0);
        op.env_shape = EnvShape::default();
    }
    let mut engine = Engine::new(SR);
    engine.set_patch(&held);
    engine.note_on(KEY, 1.0);
    let start = sharpest(&render(&mut engine, 0.3));
    start.max(sharpest(&render(&mut engine, 0.3)))
}

/// Nothing in a sound is sharper than what is steady of it and a volume that moves as fast as it may.
fn assert_no_click(patch: &Patch, sound: &[f32], moves: f32, what: &str) {
    // The fade of a volume that bends where the wave is highest.
    let most = steady(patch) * 1.3 + 1.2 * moves * peak(sound);
    let sharpest = sharpest(sound);
    assert!(sharpest < most, "{what}: {sharpest}, not {most}");
    // It would find a cut.
    assert!(peak(sound) > 5.0 * most, "{what}: {} high", peak(sound));
}

/// From none to the longest there is.
const RELEASES: [f32; 9] = [0.0, 0.0005, 0.002, 0.01, 0.05, 0.3, 1.0, 5.0, 60.0];

#[test]
fn a_filter_that_sounds_by_itself_ends_with_its_note() {
    for poles in 1..=4 {
        for release in RELEASES {
            if release > 5.0 && poles != 4 {
                continue;
            }
            let patch = whistling(poles, 0.3, env(0.0, 0.0, 1.0, release));
            // Let go of at several places of the wave.
            for held in [0.25, 0.2508, 0.2515] {
                let sound = played(&patch, |engine, sound| {
                    engine.note_on(KEY, 1.0);
                    sound.extend(render(engine, held));
                    engine.note_off(KEY);
                    sound.extend(render(engine, release * 1.5 + 0.02));
                });
                let what = format!("{poles} poles, release {release}");
                assert_no_click(&patch, &sound, FALL, &what);
            }
        }
    }
}

#[test]
fn a_saturated_filter_that_rings_ends_with_its_note() {
    for curve in SaturationCurve::ALL {
        for release in [0.0, 0.002, 0.05, 1.0] {
            let patch = ringing(curve, env(0.0, 0.0, 1.0, release));
            let sound = played(&patch, |engine, sound| {
                engine.note_on(KEY, 1.0);
                sound.extend(render(engine, 0.25));
                engine.note_off(KEY);
                sound.extend(render(engine, release * 1.5 + 0.02));
            });
            assert_no_click(&patch, &sound, FALL, &format!("{curve:?}, {release}"));
        }
    }
}

#[test]
fn it_is_silent_as_soon_as_a_note_with_the_same_release_would_be() {
    let patch = whistling(4, 0.3, env(0.0, 0.0, 1.0, 0.1));
    let mut engine = Engine::new(SR);
    engine.set_patch(&patch);
    engine.note_on(KEY, 1.0);
    render(&mut engine, 0.3);
    engine.note_off(KEY);
    // -80 dB, where an envelope ends, comes after 4/3 of the time.
    render(&mut engine, 0.1 * 4.0 / 3.0 + 0.001);
    assert_eq!(engine.active_voices(), 0);
    assert_eq!(peak(&render(&mut engine, 0.1)), 0.0);
}

/// Carriers whose envelopes have nothing in common: one is short, one comes late, one ends last.
#[test]
fn several_carriers_with_envelopes_of_their_own_do_not_click() {
    let mut patch = whistling(4, 0.5, env(0.0, 0.06, 0.0, 0.0));
    patch.ops[1].level = 0.2;
    patch.ops[1].ratio = 1.5;
    patch.ops[1].env = env(0.1, 0.0, 1.0, 0.0);
    patch.ops[2].level = 0.3;
    patch.ops[2].ratio = 2.0;
    patch.ops[2].env = env(0.0, 0.02, 0.4, 0.2);
    for held in [0.01, 0.05, 0.2, 0.4] {
        let sound = played(&patch, |engine, sound| {
            engine.note_on(KEY, 1.0);
            sound.extend(render(engine, held));
            engine.note_off(KEY);
            sound.extend(render(engine, 0.4));
        });
        assert_no_click(&patch, &sound, FALL, &format!("held for {held}"));
    }
}

/// One of two carriers that is silent, or only sounds as long as the other does not, holds nothing back.
#[test]
fn a_carrier_counts_by_how_loud_it_is() {
    let mut patch = whistling(4, 0.5, env(0.0, 0.05, 0.0, 0.0));
    // It is held, but nothing is heard of it.
    patch.ops[1].env = env(0.0, 0.0, 1.0, 0.0);
    let mut engine = Engine::new(SR);
    engine.set_patch(&patch);
    engine.note_on(KEY, 1.0);
    assert!(peak(&render(&mut engine, 0.03)) > 0.1);
    render(&mut engine, 0.07);
    assert!(peak(&render(&mut engine, 0.1)) < 1e-3);
}

#[test]
fn an_envelope_that_loops_does_not_click() {
    for (looping, sustain) in [
        (Looping::Free, 0.0),
        (Looping::Free, 0.5),
        (Looping::Beats(0.25), 0.3),
        (Looping::OneShot, 0.6),
    ] {
        for attack in [0.0, 0.01] {
            let mut patch = whistling(4, 0.4, env(attack, 0.04, sustain, 0.0));
            for op in &mut patch.ops {
                op.env_shape.looping = looping;
            }
            let sound = played(&patch, |engine, sound| {
                engine.note_on(KEY, 1.0);
                sound.extend(render(engine, 0.5));
                engine.note_off(KEY);
                sound.extend(render(engine, 0.02));
            });
            let what = format!("{looping:?}, attack {attack}");
            assert_no_click(&patch, &sound, RISE, &what);
        }
    }
}

/// The one voice of a solo mode goes from note to note, and its volume from where it is.
#[test]
fn a_solo_voice_that_glides_does_not_click() {
    for mode in [VoiceMode::Mono, VoiceMode::Legato] {
        for (attack, decay) in [(0.0, 0.05), (0.02, 0.2)] {
            let mut patch = whistling(4, 0.4, env(attack, decay, 0.2, 0.05));
            patch.playing = Playing {
                mode,
                glide_s: 0.05,
                ..Playing::default()
            };
            let sound = played(&patch, |engine, sound| {
                for (key, velocity, after) in [(45, 1.0, 0.1), (52, 0.4, 0.013), (40, 0.9, 0.1)] {
                    engine.note_on(key, velocity);
                    sound.extend(render(engine, after));
                }
                engine.note_off(40);
                sound.extend(render(engine, 0.05));
                engine.note_off(45);
                engine.note_off(52);
                // While it still sounds, and as it has just ended.
                sound.extend(render(engine, 0.03));
                engine.note_on(47, 1.0);
                sound.extend(render(engine, 0.05));
                engine.note_off(47);
                sound.extend(render(engine, 0.1));
            });
            assert_no_click(&patch, &sound, RISE, &format!("{mode:?}, {attack}"));
        }
    }
}

#[test]
fn a_note_that_gives_way_does_not_click() {
    let mut patch = whistling(4, 0.4, env(0.0, 0.0, 1.0, 0.1));
    patch.global.voices = 2;
    let sound = played(&patch, |engine, sound| {
        for key in 40..48 {
            engine.note_on(key, 1.0);
            sound.extend(render(engine, 0.0213));
        }
        engine.release_all();
        sound.extend(render(engine, 0.2));
    });
    assert_no_click(&patch, &sound, FALL, "stolen");
}

#[test]
fn unison_spread_velocity_and_level_do_not_click() {
    for copies in [1, 2, 8] {
        for velocity in [0.1, 1.0] {
            let mut patch = whistling(4, 0.4, env(0.0, 0.1, 0.5, 0.003));
            patch.global.unison.voices = copies;
            patch.global.spread = 0.5;
            patch.ops[0].level_by_velocity = 0.5;
            let sound = played(&patch, |engine, sound| {
                engine.note_on(KEY, velocity);
                sound.extend(render(engine, 0.25));
                engine.note_off(KEY);
                sound.extend(render(engine, 0.03));
            });
            let what = format!("{copies} copies at {velocity}");
            assert_no_click(&patch, &sound, FALL, &what);
        }
    }
}

/// Another algorithm makes other operators carriers, whose envelopes may be over.
#[test]
fn other_carriers_take_the_note_over_or_end_it_without_a_click() {
    for (from, to) in [(11, 1), (1, 11), (4, 6), (6, 4), (9, 5)] {
        for wait in [0.05, 0.0513, 0.2] {
            let mut patch = whistling(4, 0.4, env(0.0, 0.1, 0.0, 0.01));
            patch.ops[2].level = 0.3;
            patch.ops[2].env = env(0.0, 0.0, 1.0, 0.01);
            patch.algorithm = from;
            let after = Patch {
                algorithm: to,
                ..patch
            };
            let sound = played(&patch, |engine, sound| {
                engine.note_on(KEY, 1.0);
                sound.extend(render(engine, wait));
                engine.set_patch(&after);
                sound.extend(render(engine, 0.1));
                engine.note_off(KEY);
                sound.extend(render(engine, 0.05));
            });
            let loud = Patch {
                algorithm: 11,
                ..patch
            };
            assert_no_click(&loud, &sound, RISE, &format!("{from} to {to} at {wait}"));
        }
    }
}

/// While the ladder or the saturation is switched on and off, and at the end of a note just after that.
#[test]
fn a_note_that_ends_while_the_filter_changes_does_not_click() {
    let with = whistling(4, 0.4, env(0.0, 0.0, 1.0, 0.0));
    let mut without = with;
    without.filter.ladder = 0;
    without.filter.resonance = 0.0;
    for (from, to) in [(with, without), (without, with)] {
        for wait in [0.0, 0.001, 0.003, 0.02, 0.1] {
            let sound = played(&from, |engine, sound| {
                engine.note_on(KEY, 1.0);
                sound.extend(render(engine, 0.2));
                engine.set_patch(&to);
                sound.extend(render(engine, wait));
                // The sine itself is not cut, or that would be heard without a ladder too.
                engine.set_patch(&with_release(&to, 0.02));
                engine.note_off(KEY);
                sound.extend(render(engine, 0.1));
            });
            let what = format!("to {} poles, {wait}", to.filter.ladder);
            assert_no_click(&with, &sound, RISE, &what);
        }
    }
}

fn with_release(patch: &Patch, release_s: f32) -> Patch {
    let mut patch = *patch;
    for op in &mut patch.ops {
        op.env.release_s = release_s;
    }
    patch
}

/// What goes through a filter that bends nothing is what the envelope says, however fast that is.
#[test]
fn the_envelope_is_kept_to_the_sample() {
    for env in [
        env(0.0, 0.003, 0.0, 0.0),
        env(0.0, 0.05, 0.3, 0.0),
        env(0.002, 0.02, 0.1, 0.0),
    ] {
        let patch = |saturation| {
            let mut patch = whistling(0, 0.01, env);
            patch.filter.on = false;
            patch.ops[0].ratio = 1000.0 / key_to_hz(KEY);
            patch.filter.saturation = saturation;
            patch.filter.saturation_curve = SaturationCurve::Soft;
            patch
        };
        let sound = |saturation| {
            let mut engine = Engine::new(SR);
            engine.set_patch(&patch(saturation));
            engine.note_on(KEY, 1.0);
            render(&mut engine, 0.1)
        };
        // Next to nothing of it, and a wave far too low to be bent.
        let (mut plain, through) = (sound(0.0), sound(1e-4));
        // What the pole at the end of its way does to it.
        let to_middle = 1.0 - (-std::f32::consts::TAU * 14.65 / SR).exp();
        let mut middle = 0.0;
        for sample in &mut plain {
            middle += to_middle * (*sample - middle);
            *sample -= middle;
        }
        // The start of a sine is a bend, which the way to twice the rate rounds off.
        let pairs = plain.iter().zip(&through).skip(24);
        let apart = pairs.fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
        assert!(apart < 0.01 * peak(&plain), "{env:?}: {apart}");
    }
}

/// A decay does not change how hard the ladder bends: the sound gets quieter and keeps its colour.
#[test]
fn a_decay_does_not_change_the_colour() {
    let colour = |level: f32, decay_s: f32| {
        let mut patch = whistling(4, level, env(0.0, decay_s, 0.0, 0.0));
        patch.filter.resonance = 0.0;
        patch.filter.hz = 2000.0;
        patch.ops[0].wave.shape = Shape::Sine;
        patch.ops[0].ratio = 100.0 / key_to_hz(KEY);
        let mut engine = Engine::new(SR);
        engine.set_patch(&patch);
        engine.note_on(KEY, 1.0);
        render(&mut engine, 0.3);
        let sound = render(&mut engine, 0.1);
        let part = |hz: f32| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (n, s) in sound.iter().enumerate() {
                let turn = std::f64::consts::TAU * f64::from(hz) * n as f64 / f64::from(SR);
                let place = std::f64::consts::PI * n as f64 / sound.len() as f64;
                re += f64::from(*s) * turn.cos() * place.sin().powi(2);
                im += f64::from(*s) * turn.sin() * place.sin().powi(2);
            }
            20.0 * re.hypot(im).log10()
        };
        (part(300.0) - part(100.0), part(100.0))
    };
    let (held, loud) = colour(1.0, 1000.0);
    let (fallen, quiet) = colour(1.0, 1.0);
    assert!(quiet < loud - 15.0);
    assert!((held - fallen).abs() < 0.5, "{fallen}, not {held}");
    // A lower level does: that drives it less.
    assert!(colour(0.2, 1000.0).0 < held - 10.0);
}

/// What is left of a note that is over is no note: in a solo mode the next one starts afresh, as it does
/// without a ladder, and at its limit the number of voices counts only notes.
#[test]
fn what_is_left_of_a_note_is_no_note() {
    let mut patch = whistling(4, 0.4, env(0.0, 0.0, 1.0, 0.0));
    patch.playing.mode = VoiceMode::Mono;
    let mut engine = Engine::new(SR);
    engine.set_patch(&patch);
    engine.note_on(KEY, 1.0);
    render(&mut engine, 0.1);
    engine.note_off(KEY);
    // The envelopes are over, and the filter fades.
    render(&mut engine, 0.003);
    assert_eq!(engine.active_voices(), 1);

    engine.note_on(KEY, 1.0);
    let second = render(&mut engine, 0.1);
    // The same note without the one before.
    let mut alone = Engine::new(SR);
    alone.set_patch(&patch);
    alone.note_on(KEY, 1.0);
    alone.note_off(KEY);
    render(&mut alone, 0.2);
    alone.note_on(KEY, 1.0);
    let fresh = render(&mut alone, 0.1);
    let off = |from: usize| {
        let pairs = second[from..].iter().zip(&fresh[from..]);
        pairs.fold(0.0f32, |most, (a, b)| most.max((a - b).abs()))
    };
    // Once the rest of the first has faded too.
    assert!(off(4320) < 1e-3, "{}", off(4320));
}

/// What is left of notes that are over takes up places too. A flood of them filled all, and then a note that
/// was still held gave up its own, without a fade.
#[test]
fn a_flood_of_short_notes_leaves_a_held_one_alone() {
    let patch = ringing(SaturationCurve::Soft, env(0.0, 0.0, 1.0, 0.0));
    for rate in [48_000.0, 192_000.0] {
        let mut engine = Engine::new(rate);
        engine.set_patch(&patch);
        engine.note_on(40, 1.0);
        let mut second = vec![0.0; rate as usize / 5];
        engine.render(&mut second);
        let loud = |sound: &[f32]| sound.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        let before = loud(&second[second.len() / 2..]);
        assert!(before > 0.05, "{before}");
        let mut most = 0;
        for n in 0..200 {
            let key = 60 + (n % 40) as u8;
            engine.note_on(key, 0.3);
            engine.render(&mut vec![0.0; rate as usize / 2000]);
            engine.note_off(key);
            most = most.max(engine.active_voices());
        }
        assert_eq!(most, 48, "every place was taken");
        engine.render(&mut vec![0.0; rate as usize / 2]);
        engine.render(&mut second);
        let after = loud(&second);
        assert!((after / before - 1.0).abs() < 0.05, "{after}, not {before}");
    }
}
