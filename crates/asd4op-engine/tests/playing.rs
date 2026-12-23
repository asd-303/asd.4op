//! Ways of playing: poly, mono and legato, and glide from one note to the next.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    Engine, Lfo, MatrixSource, OP_A, OP_B, Patch, PitchEnvelope, Playing, Route, Tap, Target,
    VoiceMode,
};

const SR: f32 = 48_000.0;
const MODES: [VoiceMode; 3] = [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato];

/// Operator A alone, a plain sine at full level while the key is held.
fn sine(playing: Playing) -> Patch {
    let mut patch = Patch {
        gain: 1.0,
        playing,
        ..Patch::default()
    };
    patch.ops[OP_B].level = 0.0;
    patch.ops[OP_A].env = EnvParams {
        attack_s: 0.0,
        decay_s: 0.0,
        sustain: 1.0,
        release_s: 0.05,
    };
    patch
}

/// Operator A with an envelope that is loud only at the start of a note.
fn plucked(mode: VoiceMode) -> Patch {
    let mut patch = sine(Playing {
        mode,
        ..Playing::default()
    });
    patch.ops[OP_A].env = EnvParams {
        attack_s: 0.005,
        decay_s: 0.05,
        sustain: 0.2,
        release_s: 0.05,
    };
    patch
}

fn gliding(mode: VoiceMode, glide_s: f32, glide_always: bool) -> Patch {
    sine(Playing {
        mode,
        glide_s,
        glide_always,
    })
}

/// An engine that writes what operator A plays.
fn engine(patch: &Patch) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.set_tap(Tap::Op(OP_A));
    engine
}

fn render(engine: &mut Engine, seconds: f32) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * SR) as usize];
    // In blocks, as a host renders.
    for block in out.chunks_mut(256) {
        engine.render(block);
    }
    out
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// The key, with cents as a fraction, that a frequency is.
fn pitch(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// The pitch of each cycle, at its middle in seconds. The crossings are placed between samples.
fn cycles(x: &[f32]) -> Vec<(f64, f64)> {
    let crossings: Vec<f64> = (1..x.len())
        .filter(|&n| x[n - 1] <= 0.0 && x[n] > 0.0)
        .map(|n| n as f64 - f64::from(x[n]) / f64::from(x[n] - x[n - 1]))
        .collect();
    let sr = f64::from(SR);
    crossings
        .windows(2)
        .map(|pair| {
            (
                (pair[0] + pair[1]) / 2.0 / sr,
                pitch(sr / (pair[1] - pair[0])),
            )
        })
        .collect()
}

/// Where a glide over `seconds` from one key to another is at a moment.
fn on_the_line(from: u8, to: u8, seconds: f64, at: f64) -> f64 {
    let (from, to) = (f64::from(from), f64::from(to));
    if at >= seconds {
        to
    } else {
        from + (to - from) * at / seconds
    }
}

/// Every cycle from `after` seconds on is on the straight line of a glide, within 3 cents, so
/// it takes the set time within a small part of 1 % and has no steps. The cycle around the end
/// of the glide is left out: it is half on the line and half on the key.
#[track_caller]
fn assert_glides(sound: &[f32], from: u8, to: u8, seconds: f32, after: f64) {
    let seconds = f64::from(seconds);
    let cycles = cycles(sound);
    assert!(cycles.len() > 20, "{} cycles", cycles.len());
    for pair in cycles.windows(2) {
        let (at, pitch) = pair[0];
        let length = pair[1].0 - at;
        if at < after || (at - seconds).abs() < length {
            continue;
        }
        let expected = on_the_line(from, to, seconds, at);
        let off = (pitch - expected) * 100.0;
        assert!(
            off.abs() < 3.0,
            "{from} to {to}, at {at:.4} s: {pitch:.3}, not {expected:.3}"
        );
    }
}

/// Every cycle from `after` seconds on is at the key.
#[track_caller]
fn assert_at(sound: &[f32], key: u8, after: f64) {
    for (at, pitch) in cycles(sound).into_iter().filter(|(at, _)| *at >= after) {
        let off = (pitch - f64::from(key)) * 100.0;
        assert!(off.abs() < 1.0, "at {at:.4} s: {pitch:.3}, not {key}");
    }
}

/// No step from one sample to the next is larger than sines this many, as high as `highest`,
/// take at full level. A click, a voice cut off or started at a high level, is.
#[track_caller]
fn assert_no_clicks(sound: &[f32], sines: f32, highest: u8) {
    let needed = sines * std::f32::consts::TAU * asd4op_engine::key_to_hz(highest) / SR;
    for (n, pair) in sound.windows(2).enumerate() {
        let step = (pair[1] - pair[0]).abs();
        assert!(step <= needed * 1.05, "sample {n}: {step}, not {needed}");
    }
}

#[test]
fn old_projects_play_poly_without_glide() {
    let playing = Patch::default().playing;
    assert_eq!(playing.mode, VoiceMode::Poly);
    assert_eq!((playing.glide_s, playing.glide_always), (0.0, false));
}

#[test]
fn mono_plays_one_voice() {
    for mode in [VoiceMode::Mono, VoiceMode::Legato] {
        let mut engine = engine(&plucked(mode));
        for key in 40..60 {
            engine.note_on(key, 1.0);
            render(&mut engine, 0.01);
            assert_eq!(engine.active_voices(), 1, "{mode:?}, key {key}");
        }
        for key in 40..60 {
            engine.note_off(key);
        }
        // Released notes too: the voice that is fading out plays the next one.
        for key in 60..70 {
            engine.note_off(key - 1);
            engine.note_on(key, 1.0);
            render(&mut engine, 0.01);
            engine.note_off(key);
            render(&mut engine, 0.01);
            assert_eq!(engine.active_voices(), 1, "{mode:?}, key {key}");
        }
    }
    let mut poly = engine(&plucked(VoiceMode::Poly));
    for key in 40..44 {
        poly.note_on(key, 1.0);
    }
    assert_eq!(poly.active_voices(), 4);
}

#[test]
fn mono_starts_the_envelopes_again_and_legato_keeps_them_running() {
    for (mode, restarts) in [(VoiceMode::Mono, true), (VoiceMode::Legato, false)] {
        let mut engine = engine(&plucked(mode));
        engine.note_on(48, 1.0);
        let held = render(&mut engine, 0.3);
        let sustained = peak(&held[held.len() - 2400..]);
        assert!((sustained - 0.2).abs() < 0.01, "{mode:?}: {sustained}");

        // Played while the first is held.
        engine.note_on(52, 1.0);
        let next = peak(&render(&mut engine, 0.02));
        if restarts {
            assert!(next > 0.6, "{mode:?}: {next}");
        } else {
            assert!((next - 0.2).abs() < 0.01, "{mode:?}: {next}");
        }

        // Played after every key is up: both start again.
        engine.note_off(48);
        engine.note_off(52);
        render(&mut engine, 0.01);
        engine.note_on(55, 1.0);
        let separate = peak(&render(&mut engine, 0.02));
        assert!(separate > 0.6, "{mode:?}: {separate}");
    }
}

#[test]
fn glide_takes_its_time_up_and_down() {
    for mode in [VoiceMode::Mono, VoiceMode::Legato] {
        for (from, to) in [(57, 69), (69, 57), (45, 72), (60, 61), (72, 48)] {
            for seconds in [0.5, 1.2] {
                let mut engine = engine(&gliding(mode, seconds, false));
                engine.note_on(from, 1.0);
                assert_at(&render(&mut engine, 0.1), from, 0.0);
                engine.note_on(to, 1.0);
                let sound = render(&mut engine, seconds * 1.3);
                assert_glides(&sound, from, to, seconds, 0.0);
            }
        }
    }
}

#[test]
fn a_note_returned_to_off_the_held_keys_glides_back() {
    for mode in [VoiceMode::Mono, VoiceMode::Legato] {
        let mut engine = engine(&gliding(mode, 0.5, false));
        engine.note_on(57, 1.0);
        engine.note_on(60, 1.0);
        engine.note_on(69, 1.0);
        render(&mut engine, 1.0);
        // A key that is not the newest goes up without a sound.
        engine.note_off(60);
        assert_at(&render(&mut engine, 0.2), 69, 0.0);
        engine.note_off(69);
        let back = render(&mut engine, 0.7);
        assert_glides(&back, 69, 57, 0.5, 0.0);
        assert_eq!(engine.active_voices(), 1, "{mode:?}");
        engine.note_off(57);
        render(&mut engine, 0.2);
        assert_eq!(engine.active_voices(), 0, "{mode:?}");
    }
}

#[test]
fn only_overlapping_notes_glide_unless_glide_is_always() {
    for mode in MODES {
        for always in [false, true] {
            let mut engine = engine(&gliding(mode, 0.5, always));
            engine.note_on(57, 1.0);
            render(&mut engine, 0.1);
            engine.note_off(57);
            // The first note has faded out.
            render(&mut engine, 0.2);
            engine.note_on(69, 1.0);
            let separate = render(&mut engine, 0.7);
            if always {
                assert_glides(&separate, 57, 69, 0.5, 0.0);
            } else {
                assert_at(&separate, 69, 0.0);
            }
        }
    }
}

#[test]
fn a_new_poly_voice_glides_from_the_last_note_played() {
    let mut engine = engine(&gliding(VoiceMode::Poly, 0.5, false));
    engine.note_on(57, 1.0);
    render(&mut engine, 0.1);
    engine.note_on(69, 1.0);
    // The first voice fades out, so that the second one can be heard alone.
    engine.note_off(57);
    let sound = render(&mut engine, 0.7);
    assert_glides(&sound, 57, 69, 0.5, 0.08);
}

#[test]
fn without_glide_time_nothing_glides() {
    for mode in MODES {
        let mut engine = engine(&gliding(mode, 0.0, true));
        engine.note_on(57, 1.0);
        render(&mut engine, 0.1);
        engine.note_on(69, 1.0);
        engine.note_off(57);
        assert_at(&render(&mut engine, 0.3), 69, 0.08);
    }
}

#[test]
fn an_operator_with_a_fixed_frequency_does_not_glide() {
    let mut patch = gliding(VoiceMode::Mono, 0.5, false);
    patch.ops[OP_A].fixed = true;
    patch.ops[OP_A].fixed_hz = 220.0;
    let mut engine = engine(&patch);
    engine.note_on(48, 1.0);
    render(&mut engine, 0.1);
    engine.note_on(72, 1.0);
    assert_at(&render(&mut engine, 0.5), 57, 0.0);
}

/// The pitch of each cycle of a glide less that of the same notes played without it is the
/// glide alone: what else moves the pitch adds up with it.
#[track_caller]
fn assert_adds_up(patch: Patch, from: u8, to: u8) {
    const SECONDS: f32 = 0.5;
    let play = |glide_s: f32| {
        let mut patch = patch;
        patch.playing.glide_s = glide_s;
        let mut engine = engine(&patch);
        engine.note_on(from, 1.0);
        render(&mut engine, 0.1);
        engine.note_on(to, 1.0);
        render(&mut engine, SECONDS * 1.3)
    };
    let (with, without) = (play(SECONDS), play(0.0));
    assert_no_clicks(&with, 1.0, 84);
    let without = cycles(&without);
    // The pitch without glide at a moment, along a straight line between two cycles.
    let pitch_without = |at: f64| {
        let after = without.iter().position(|(t, _)| *t >= at)?;
        let ((t0, p0), (t1, p1)) = (without[after.checked_sub(1)?], without[after]);
        Some(p0 + (p1 - p0) * (at - t0) / (t1 - t0))
    };
    let cycles = cycles(&with);
    for pair in cycles.windows(2) {
        let (at, pitch) = pair[0];
        if (at - f64::from(SECONDS)).abs() < pair[1].0 - at {
            continue;
        }
        let Some(other) = pitch_without(at) else {
            continue;
        };
        let glide = on_the_line(from, to, SECONDS.into(), at) - f64::from(to);
        let off = (pitch - other - glide) * 100.0;
        assert!(off.abs() < 3.0, "at {at:.4} s: {off:.2} ct");
    }
}

#[test]
fn glide_adds_up_with_the_pitch_envelope_the_lfo_and_the_matrix() {
    let mut envelope = gliding(VoiceMode::Mono, 0.0, false);
    envelope.pitch_envelope = PitchEnvelope {
        amount: 5.0,
        decay_s: 1.0,
        ..PitchEnvelope::default()
    };
    let mut lfo = gliding(VoiceMode::Legato, 0.0, false);
    lfo.lfo = Lfo {
        amount: 0.1,
        target: Target::Pitch,
        ..Lfo::default()
    };
    let mut matrix = gliding(VoiceMode::Mono, 0.0, false);
    matrix.matrix.0[MatrixSource::Key as usize][0] = Route {
        target: Target::Pitch,
        amount: 0.5,
    };
    for (name, patch) in [("envelope", envelope), ("lfo", lfo), ("matrix", matrix)] {
        for (from, to) in [(57, 69), (69, 50)] {
            eprintln!("{name}, {from} to {to}");
            assert_adds_up(patch, from, to);
        }
    }
}

#[test]
fn changing_the_way_of_playing_while_notes_sound_hangs_no_note_and_makes_no_click() {
    let shaped = |mode| {
        let mut patch = gliding(mode, 0.05, false);
        patch.ops[OP_A].env = EnvParams {
            attack_s: 0.005,
            decay_s: 0.1,
            sustain: 0.5,
            release_s: 0.05,
        };
        patch
    };
    for first in MODES {
        for second in MODES {
            let mut engine = engine(&shaped(first));
            let mut sound = Vec::new();
            for key in [36, 40, 43] {
                engine.note_on(key, 1.0);
                sound.extend(render(&mut engine, 0.03));
            }
            engine.set_patch(&shaped(second));
            sound.extend(render(&mut engine, 0.03));
            engine.note_on(48, 1.0);
            sound.extend(render(&mut engine, 0.1));
            engine.note_off(48);
            sound.extend(render(&mut engine, 0.1));
            engine.note_on(38, 1.0);
            sound.extend(render(&mut engine, 0.03));
            engine.set_patch(&shaped(first));
            sound.extend(render(&mut engine, 0.03));
            engine.note_off(40);
            sound.extend(render(&mut engine, 0.03));
            for key in [36, 38, 43] {
                engine.note_off(key);
            }
            sound.extend(render(&mut engine, 0.3));
            let case = format!("{first:?} to {second:?}");
            assert_eq!(engine.active_voices(), 0, "{case}");
            assert!(peak(&sound[sound.len() - 256..]) == 0.0, "{case}");
            eprintln!("{case}");
            assert_no_clicks(&sound, 5.0, 48);
        }
    }
}

#[test]
fn a_solo_mode_chosen_while_a_chord_is_held_goes_on_with_one_voice() {
    for mode in [VoiceMode::Mono, VoiceMode::Legato] {
        let mut engine = engine(&gliding(VoiceMode::Poly, 0.0, false));
        engine.note_on(57, 1.0);
        engine.note_on(64, 1.0);
        render(&mut engine, 0.1);
        engine.set_patch(&gliding(mode, 0.0, false));
        // The voice of the newest key goes back to the one still held.
        engine.note_off(64);
        let sound = render(&mut engine, 0.3);
        assert_eq!(engine.active_voices(), 1, "{mode:?}");
        assert_at(&sound, 57, 0.1);
        engine.note_off(57);
        render(&mut engine, 0.1);
        assert_eq!(engine.active_voices(), 0, "{mode:?}");
    }
}
