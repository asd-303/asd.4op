//! The stages of the pitch envelope: its levels, curves and loops, measured in what is rendered.

use asd4op_engine::env::{EnvParams, EnvShape};
use asd4op_engine::params::*;
use asd4op_engine::{
    Engine, Looping, NUM_OPS, OP_A, Patch, PitchEnvelope, Playing, Rules, Shape, Tap, Target,
    Transport, VoiceMode, key_to_hz,
};
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
const MS: usize = 48;
/// The lowest F of the kick.
const F1: u8 = 29;

/// Operator A alone, a sine that starts at once and still sounds long after the note.
fn sine(pitch_envelope: PitchEnvelope) -> Patch {
    let mut patch = Patch {
        algorithm: 11,
        gain: 1.0,
        pitch_envelope,
        ..Patch::default()
    };
    for (x, op) in patch.ops.iter_mut().enumerate() {
        op.ratio = 1.0;
        op.level = if x == OP_A { 1.0 } else { 0.0 };
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 20.0,
        };
        op.env_shape = EnvShape {
            release_curve: 0.0,
            ..EnvShape::default()
        };
    }
    patch
}

/// From F9 to F6, F2 and F1, as it is set on the page.
fn kick() -> PitchEnvelope {
    let settings = [
        (PITCH_INITIAL, "+96 st"),
        (PITCH_AMOUNT, "+60 st"),
        (PITCH_SUSTAIN, "+12 st"),
        (PITCH_END, "0 st"),
        (PITCH_ATTACK, "3 ms"),
        (PITCH_DECAY, "40 ms"),
        (PITCH_RELEASE, "60 ms"),
        (PITCH_LOOP, "one shot"),
    ];
    patch(|id| {
        let set = settings.iter().find(|(own, _)| *own == id);
        set.map_or(param(id).default, |(_, text)| {
            parse_value(param(id).kind, text).unwrap()
        })
    })
    .pitch_envelope
}

fn straight(envelope: PitchEnvelope) -> PitchEnvelope {
    PitchEnvelope {
        attack_curve: 0.0,
        decay_curve: 0.0,
        release_curve: 0.0,
        ..envelope
    }
}

/// 20, 30 and 40 ms between levels that lie well apart, on straight lines.
fn stairs() -> PitchEnvelope {
    straight(PitchEnvelope {
        initial: -12.0,
        amount: 24.0,
        sustain: 6.0,
        end: -5.0,
        attack_s: 0.02,
        decay_s: 0.03,
        release_s: 0.04,
        looping: Looping::Off,
        ..PitchEnvelope::default()
    })
}

/// What happens to an engine at a sample.
type Event<'a> = (usize, &'a dyn Fn(&mut Engine));

/// What operator A plays in blocks of `size`, which the events split.
fn play(patch: &Patch, size: usize, samples: usize, events: &[Event]) -> Vec<f32> {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.set_tap(Tap::Op(OP_A));
    let mut sound = vec![0.0; samples];
    let mut at = 0;
    while at < samples {
        for (_, event) in events.iter().filter(|(when, _)| *when == at) {
            event(&mut engine);
        }
        let next_event = events
            .iter()
            .map(|(when, _)| *when)
            .filter(|when| *when > at);
        let end = next_event
            .min()
            .unwrap_or(samples)
            .min(at + size)
            .min(samples);
        engine.render(&mut sound[at..end]);
        at = end;
    }
    sound
}

/// The pitch at every sample, in semitones beside the key: from the sine and one that starts a
/// quarter of a cycle later, which together tell the phase.
fn pitches(patch: &Patch, key: u8, samples: usize, events: &[Event]) -> Vec<f64> {
    let mut later = *patch;
    later.ops[OP_A].phase = 90.0;
    let (sine, cosine) = (
        play(patch, 512, samples, events),
        play(&later, 512, samples, events),
    );
    let phases: Vec<f64> = sine
        .iter()
        .zip(&cosine)
        .map(|(sine, cosine)| f64::from(*sine).atan2(f64::from(*cosine)) / TAU)
        .collect();
    let hz = phases.windows(2).map(|pair| {
        let step = pair[1] - pair[0];
        (step - step.floor()) * f64::from(SR)
    });
    hz.map(|hz| 12.0 * (hz / f64::from(key_to_hz(key))).log2())
        .collect()
}

fn note(envelope: PitchEnvelope, key: u8, held: usize, samples: usize) -> Vec<f64> {
    pitches(
        &sine(envelope),
        key,
        samples,
        &[
            (0, &|engine| engine.note_on(key, 1.0)),
            (held, &|engine| engine.note_off(key)),
        ],
    )
}

#[track_caller]
fn assert_near(actual: f64, expected: f64, within: f64, what: &str) {
    let away = (actual - expected).abs();
    assert!(away <= within, "{what}: {actual} st, not {expected}");
}

/// Where a segment with a curve is after a share of its time, as the curves are defined.
fn along(from: f64, to: f64, curve: f64, share: f64) -> f64 {
    let nepers = curve * 1000f64.ln();
    let way = if curve == 0.0 {
        share
    } else if curve == 1.0 {
        1.0 - (-nepers * share).exp()
    } else {
        (1.0 - (-nepers * share).exp()) / (1.0 - (-nepers).exp())
    };
    from + (to - from) * way
}

/// The stages of a one shot: from and to how many semitones, for how long, its curve, and the
/// time of that curve.
fn stages(envelope: &PitchEnvelope) -> [(f64, f64, f64, f64, f64); 3] {
    let [initial, amount, sustain, end] = [
        envelope.initial,
        envelope.amount,
        envelope.sustain,
        envelope.end,
    ]
    .map(f64::from);
    // To the amount and from it is a whole way, and so are 96 semitones.
    let whole = |from: f64, to: f64| ((to - from).abs() / 96.0).min(1.0);
    [
        (
            initial,
            amount,
            1.0,
            envelope.attack_s,
            envelope.attack_curve,
        ),
        (amount, sustain, 1.0, envelope.decay_s, envelope.decay_curve),
        (
            sustain,
            end,
            whole(sustain, end),
            envelope.release_s,
            envelope.release_curve,
        ),
    ]
    .map(|(from, to, distance, seconds, curve)| {
        let seconds = f64::from(seconds);
        // The plain exponential ends when a ten thousandth of a whole way is left.
        let length = if curve == 1.0 {
            seconds * (distance / 1e-4).ln().max(0.0) / 1000f64.ln()
        } else {
            seconds
        };
        (from, to, length, curve.into(), seconds)
    })
}

/// The cycles that a sine on `key` has gone through at each of the times, which go up: the
/// integral of its frequency, whatever the sample rate.
fn cycles(envelope: &PitchEnvelope, key: u8, times: impl Iterator<Item = f64>) -> Vec<f64> {
    let stages = stages(envelope);
    let base = f64::from(key_to_hz(key));
    let hz = |semitones: f64| base * 2f64.powf(semitones / 12.0);
    let (mut at, mut stage, mut started, mut sum) = (0.0, 0, 0.0, 0.0);
    let mut result = Vec::new();
    for time in times {
        while at < time {
            let Some(&(from, to, length, curve, seconds)) = stages.get(stage) else {
                sum += hz(envelope.end.into()) * (time - at);
                at = time;
                break;
            };
            let until = time.min(started + length);
            if until > at {
                // By Simpson's rule, in steps so short that they do not count.
                let steps = ((until - at) / 1e-5).ceil();
                let step = (until - at) / steps;
                let value = |time: f64| hz(along(from, to, curve, (time - started) / seconds));
                for n in 0..steps as usize {
                    let left = at + n as f64 * step;
                    let ends = value(left) + value(left + step);
                    sum += (ends + 4.0 * value(left + step / 2.0)) * step / 6.0;
                }
            }
            at = until;
            if until >= started + length {
                started += length;
                stage += 1;
            }
        }
        result.push(sum);
    }
    result
}

#[test]
fn the_kick_falls_to_each_of_its_notes_in_time() {
    for envelope in [kick(), straight(kick())] {
        let pitch = note(envelope, F1, 9600, 9600);
        for (ms, semitones, name) in [(0, 96.0, "F9"), (3, 60.0, "F6"), (43, 12.0, "F2")] {
            // The first sample of a segment is already a step on its way.
            assert_near(pitch[(ms * MS).max(1) - 1], semitones, 0.5, name);
        }
        assert_near(pitch[103 * MS], 0.0, 0.5, "F1");
        for pitch in &pitch[130 * MS..] {
            assert_near(*pitch, 0.0, 0.01, "after the last stage");
        }
    }
}

/// Compares notes with sines whose phase is the integral of the pitch, which no choice of samples
/// goes into. A reference that adds up one pitch for each sample has the engine's own error, if
/// that does the same.
#[test]
fn the_fastest_stage_is_as_smooth_as_the_integral_of_its_pitch() {
    let bent = PitchEnvelope {
        attack_curve: 0.6,
        decay_curve: 0.8,
        release_curve: -0.4,
        ..kick()
    };
    let faster = PitchEnvelope {
        attack_s: 0.0017,
        decay_s: 0.0093,
        ..straight(kick())
    };
    let rising = PitchEnvelope {
        initial: -40.0,
        amount: 48.0,
        sustain: 60.0,
        end: 7.0,
        attack_s: 0.0041,
        ..bent
    };
    for envelope in [kick(), straight(kick()), bent, faster, rising] {
        let phases = cycles(
            &envelope,
            F1,
            (0..9600).map(|n| f64::from(n) / f64::from(SR)),
        );
        for size in [1, 7, 16, 100, 512, 9600] {
            let on: Event = (0, &|engine| engine.note_on(F1, 1.0));
            let sound = play(&sine(envelope), size, 9600, &[on]);
            let mut furthest = 0.0f64;
            for (sample, phase) in sound.iter().zip(&phases) {
                furthest = furthest.max((f64::from(*sample) - (TAU * phase).sin()).abs());
            }
            assert!(
                furthest < 0.01,
                "{envelope:?}, blocks of {size}: {furthest}"
            );
        }
    }
}

/// The times of the upward and downward zero crossings from `after` on, in seconds.
fn crossings(sound: &[f32], rate: f32, after: f64) -> Vec<f64> {
    let first = (after * f64::from(rate)) as usize;
    (first..sound.len() - 1)
        .filter(|&n| (sound[n] < 0.0) != (sound[n + 1] < 0.0))
        .map(|n| {
            let (a, b) = (f64::from(sound[n]), f64::from(sound[n + 1]));
            (n as f64 + a / (a - b)) / f64::from(rate)
        })
        .collect()
}

/// The wave after a fall is where the integral of the pitch puts it, so it is the same at every
/// sample rate, wherever in a block the note starts and wherever between two samples a stage ends.
#[test]
fn the_wave_after_a_fall_does_not_depend_on_the_sample_rate() {
    const KEY: u8 = 33;
    let measured = PitchEnvelope {
        initial: 96.0,
        amount: 39.7,
        sustain: 11.5,
        end: -1.3,
        attack_s: 0.0034,
        decay_s: 0.0322,
        release_s: 0.0896,
        ..PitchEnvelope::default()
    };
    let shapes = [
        measured,
        straight(measured),
        PitchEnvelope {
            attack_curve: -0.9,
            decay_curve: 0.9,
            release_curve: 0.5,
            ..measured
        },
        PitchEnvelope {
            attack_curve: 0.95,
            decay_curve: -0.6,
            attack_s: 0.0007,
            ..measured
        },
        // Shorter than a sample, and nothing at all.
        PitchEnvelope {
            attack_s: 0.000_013,
            ..straight(measured)
        },
        PitchEnvelope {
            attack_s: 0.0,
            decay_s: 0.0051,
            ..measured
        },
    ];
    let mut problems = Vec::new();
    for (number, envelope) in shapes.iter().enumerate() {
        // The wave from 90 ms on, in steps of a microsecond, for its zero crossings.
        let times = || (0..60_000).map(|n| 0.09 + f64::from(n) * 1e-6);
        let half_cycles = cycles(envelope, KEY, times()).into_iter().map(|c| 2.0 * c);
        let steps: Vec<(f64, f64)> = times().zip(half_cycles).collect();
        let expected: Vec<f64> = steps
            .windows(2)
            .filter(|pair| pair[0].1.floor() != pair[1].1.floor())
            .map(|pair| pair[1].0)
            .collect();
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for start in [0, 1, 37, 511, 700] {
                let mut engine = Engine::new(rate);
                engine.set_patch(&sine(*envelope));
                engine.set_tap(Tap::Op(OP_A));
                let mut sound = Vec::new();
                let mut render = |engine: &mut Engine, mut samples: usize| {
                    while samples > 0 {
                        // To the end of the block, as a host with a note inside it does.
                        let block = (512 - sound.len() % 512).min(samples);
                        let mut out = vec![0.0; block];
                        engine.render(&mut out);
                        sound.extend(out);
                        samples -= block;
                    }
                };
                render(&mut engine, start);
                engine.note_on(KEY, 1.0);
                render(&mut engine, (0.151 * rate) as usize);
                let found = crossings(&sound[start..], rate, 0.09);
                let furthest = expected.iter().map(|expected| {
                    let away = found.iter().map(|found| (found - expected) * 1000.0);
                    away.min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap()
                });
                let furthest = furthest.max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
                if furthest.abs() > 0.02 {
                    problems.push(format!(
                        "{number} at {rate} Hz from {start}: {furthest:.3} ms"
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn curve_0_is_a_straight_line_in_semitones_and_curves_bend_both_ways() {
    let held = 80 * MS;
    let line = note(stairs(), 60, held, 160 * MS);
    let expected = |ms: f64| match ms {
        ms if ms < 20.0 => -12.0 + 36.0 * ms / 20.0,
        ms if ms < 50.0 => 24.0 - 18.0 * (ms - 20.0) / 30.0,
        ms if ms < 80.0 => 6.0,
        ms if ms < 120.0 => 6.0 - 11.0 * (ms - 80.0) / 40.0,
        _ => -5.0,
    };
    for (n, pitch) in line.iter().enumerate() {
        let ms = (n + 1) as f64 / MS as f64;
        assert_near(*pitch, expected(ms), 0.05, &format!("{ms} ms"));
    }
    for (curve, early) in [(0.6, true), (1.0, true), (-0.6, false), (-1.0, false)] {
        let bent = PitchEnvelope {
            attack_curve: curve,
            decay_curve: curve,
            release_curve: curve,
            ..stairs()
        };
        let pitch = note(bent, 60, held, 160 * MS);
        for (ms, up) in [(10, true), (35, false), (100, false)] {
            let above = pitch[ms * MS] > line[ms * MS] + 1.0;
            let below = pitch[ms * MS] < line[ms * MS] - 1.0;
            let first = if up { above } else { below };
            let last = if up { below } else { above };
            assert_eq!((first, last), (early, !early), "{curve} at {ms} ms");
        }
        assert_near(pitch[159 * MS], -5.0, 0.01, "the end");
    }
}

#[test]
fn one_shot_runs_through_whatever_the_length_of_the_note() {
    let envelope = PitchEnvelope {
        looping: Looping::OneShot,
        ..stairs()
    };
    let held = note(envelope, 60, 9000, 9600);
    assert_near(held[70 * MS], 0.5, 0.05, "in the release");
    assert_near(held[95 * MS], -5.0, 0.01, "the end");
    for length in [1, 10 * MS, 35 * MS, 60 * MS] {
        let short = note(envelope, 60, length, 9600);
        for (n, (short, held)) in short.iter().zip(&held).enumerate() {
            assert_near(
                *short,
                *held,
                0.01,
                &format!("{length} samples long, sample {n}"),
            );
        }
    }
    // Without it the end of the note starts the release from where the pitch is.
    let released = note(stairs(), 60, 10 * MS, 9600);
    assert_near(released[10 * MS], 6.0, 0.1, "let go in the attack");
    assert!(released[12 * MS] < 6.0);
    assert_near(released[60 * MS], -5.0, 0.01, "the end");
}

/// The milliseconds at which an attack starts again: where the pitch goes up again.
fn restarts(pitch: &[f64]) -> Vec<usize> {
    let levels: Vec<f64> = pitch.iter().step_by(MS).copied().collect();
    let up = |n: usize| levels[n + 1] > levels[n] + 0.5;
    (1..levels.len() - 1)
        .filter(|&n| up(n) && !up(n - 1))
        .collect()
}

#[track_caller]
fn assert_times(actual: &[usize], expected: &[usize]) {
    let close = |(a, b): (&usize, &usize)| a.abs_diff(*b) <= 1;
    let all = actual.len() == expected.len() && actual.iter().zip(expected).all(close);
    assert!(all, "{actual:?}, not {expected:?}");
}

#[test]
fn loops_repeat_at_their_times_against_the_song() {
    let song = |tempo: f64, beats: f64| {
        move |engine: &mut Engine| {
            engine.set_transport(&Transport {
                tempo: Some(tempo),
                beats: Some(beats),
                ..Transport::default()
            });
        }
    };
    let start = song(120.0, 4.25);
    let on = |engine: &mut Engine| engine.note_on(60, 1.0);
    let looping = |looping| {
        sine(PitchEnvelope {
            looping,
            ..stairs()
        })
    };
    let samples = 600 * MS;
    // By itself every time the attack and the decay are through.
    let free = pitches(&looping(Looping::Free), 60, samples, &[(0, &on)]);
    assert_times(&restarts(&free)[..4], &[50, 100, 150, 200]);
    // Half a beat is 250 ms at 120 beats a minute, from the note on.
    let events: [Event; 2] = [(0, &start), (0, &on)];
    let beats = pitches(&looping(Looping::Beats(0.5)), 60, samples, &events);
    assert_times(&restarts(&beats), &[250, 500]);
    // The song is a quarter of a beat into its beat, so the next half is 125 ms away.
    let synced = pitches(&looping(Looping::Synced(0.5)), 60, samples, &events);
    assert_times(&restarts(&synced), &[125, 375]);
    // Twice as fast from 400 ms on, when the song is at 5.05 beats: the next half beat is
    // 0.45 beats away, and then one comes every 125 ms.
    let faster = song(240.0, 5.05);
    let events: [Event; 3] = [(0, &start), (0, &on), (400 * MS, &faster)];
    let synced = pitches(&looping(Looping::Synced(0.5)), 60, samples, &events);
    assert_times(&restarts(&synced), &[125, 375, 512]);
}

#[test]
fn velocity_key_and_the_time_of_all_envelopes_scale_its_times() {
    let as_set = note(stairs(), 60, 9000, 9600);
    let scaled = PitchEnvelope {
        time_by_velocity: 1.0,
        ..stairs()
    };
    let by_key = PitchEnvelope {
        time_by_key: 1.0,
        ..stairs()
    };
    let mut halved = sine(stairs());
    halved.envelope_time = 0.5;
    let on: Event = (0, &|engine| engine.note_on(60, 1.0));
    for (name, half) in [
        ("velocity", note(scaled, 60, 9000, 9600)),
        ("key", note(by_key, 72, 9000, 9600)),
        ("time", pitches(&halved, 60, 9600, &[on])),
    ] {
        for ms in 1..80 {
            assert_near(half[ms * MS / 2], as_set[ms * MS], 0.1, name);
        }
    }
}

#[test]
fn nothing_jumps_when_a_setting_changes_while_a_note_sounds() {
    let before = PitchEnvelope {
        attack_s: 0.05,
        decay_s: 0.05,
        release_s: 0.05,
        ..stairs()
    };
    let old = PitchEnvelope {
        amount: 24.0,
        decay_s: 0.05,
        ..PitchEnvelope::default()
    };
    let changed = [
        PitchEnvelope {
            initial: 24.0,
            ..before
        },
        PitchEnvelope {
            amount: -24.0,
            ..before
        },
        PitchEnvelope {
            sustain: 24.0,
            ..before
        },
        PitchEnvelope {
            end: 24.0,
            ..before
        },
        PitchEnvelope {
            attack_curve: 1.0,
            decay_curve: -1.0,
            release_curve: 0.5,
            ..before
        },
        PitchEnvelope {
            looping: Looping::Free,
            ..before
        },
        PitchEnvelope {
            looping: Looping::Beats(0.1),
            ..before
        },
        PitchEnvelope {
            looping: Looping::OneShot,
            ..before
        },
        PitchEnvelope {
            on: false,
            ..before
        },
        old,
    ];
    // No sample may be further from the next than in a sine at the highest pitch there is.
    let highest = f64::from(key_to_hz(F1)) * 4.0;
    let largest = (TAU * highest / f64::from(SR)) as f32 + 1e-3;
    let mut from_to = Vec::new();
    for after in changed {
        from_to.extend([(before, after), (after, before)]);
    }
    for (from, to) in from_to {
        for at in [20 * MS + 5, 80 * MS, 140 * MS + 3, 220 * MS + 1] {
            let sound = play(
                &sine(from),
                333,
                400 * MS,
                &[
                    (0, &|engine| engine.note_on(F1, 1.0)),
                    (180 * MS, &|engine| engine.note_off(F1)),
                    (at, &|engine| engine.set_patch(&sine(to))),
                ],
            );
            for (n, pair) in sound.windows(2).enumerate() {
                let step = (pair[1] - pair[0]).abs();
                assert!(step <= largest, "{from:?} to {to:?}, sample {n}: {step}");
            }
        }
    }
}

/// The pitch itself glides too, so that no change is heard as a step.
#[test]
fn a_level_that_is_held_glides_to_its_new_value() {
    let after = PitchEnvelope {
        end: 7.0,
        ..stairs()
    };
    let change: Event = (150 * MS, &|engine| engine.set_patch(&sine(after)));
    let events: [Event; 3] = [
        (0, &|engine| engine.note_on(60, 1.0)),
        (60 * MS, &|engine| engine.note_off(60)),
        change,
    ];
    let pitch = pitches(&sine(stairs()), 60, 300 * MS, &events);
    assert_near(pitch[149 * MS], -5.0, 0.01, "before");
    assert_near(pitch[299 * MS], 7.0, 0.01, "after");
    for pair in pitch[140 * MS..].windows(2) {
        assert!((pair[1] - pair[0]).abs() < 0.2, "{pair:?}");
    }
}

/// The one voice of mono goes on from note to note. A kick whose fall is over has its whole
/// fall again.
#[test]
fn a_new_note_on_a_sounding_voice_falls_from_the_start_again() {
    let mut patch = sine(straight(kick()));
    patch.playing = Playing {
        mode: VoiceMode::Mono,
        ..Playing::default()
    };
    let again = 200 * MS;
    let on = |engine: &mut Engine| engine.note_on(F1, 1.0);
    let pitch = pitches(&patch, F1, 2 * again, &[(0, &on), (again, &on)]);
    for n in 0..again - 1 {
        assert_near(pitch[again + n], pitch[n], 0.02, &format!("sample {n}"));
    }
}

#[test]
fn a_source_moves_the_amount_and_leaves_the_other_levels() {
    let slow = straight(PitchEnvelope {
        initial: 5.0,
        amount: 0.0,
        sustain: -7.0,
        attack_s: 0.05,
        decay_s: 0.05,
        ..stairs()
    });
    let mut patch = sine(slow);
    patch.matrix.0[0][0] = asd4op_engine::Route {
        target: Target::PitchEnvelopeAmount,
        amount: 0.1,
    };
    let events: [Event; 1] = [(0, &|engine| engine.note_on(60, 1.0))];
    let moved = pitches(&patch, 60, 9600, &events);
    // The velocity at 10 % is 12 semitones.
    for (ms, semitones) in [(1, 5.14), (25, 8.5), (50, 12.0), (75, 2.5), (150, -7.0)] {
        assert_near(moved[ms * MS - 1], semitones, 0.05, &format!("{ms} ms"));
    }
}

#[test]
fn only_its_target_moves() {
    for (moved, target) in [
        Target::PitchA,
        Target::PitchB,
        Target::PitchC,
        Target::PitchD,
    ]
    .into_iter()
    .enumerate()
    {
        let mut patch = sine(PitchEnvelope {
            target,
            ..straight(kick())
        });
        for op in &mut patch.ops {
            op.level = 1.0;
        }
        for x in 0..NUM_OPS {
            let mut engine = Engine::new(SR);
            engine.set_patch(&patch);
            engine.set_tap(Tap::Op(x));
            engine.note_on(F1, 1.0);
            let mut sound = vec![0.0; 480];
            engine.render(&mut sound);
            let crossings = sound.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0);
            // Many cycles, or half of one.
            assert_eq!(crossings.count() > 5, x == moved, "{x}, {target:?}");
        }
    }
}

#[test]
fn stays_finite_at_the_ends_of_every_setting() {
    let ways = [
        Looping::Off,
        Looping::Free,
        Looping::Beats(1.0 / 16.0),
        Looping::Synced(0.125),
        Looping::OneShot,
    ];
    for rate in [8_000.0, 192_000.0] {
        for (level, time) in [(96.0, 0.0), (-96.0, 1e-5), (96.0, 20.0), (-96.0, 0.01)] {
            for curve in [-1.0, 0.0, 1.0] {
                for looping in ways {
                    let mut patch = sine(PitchEnvelope {
                        initial: level,
                        amount: -level.clamp(-60.0, 60.0),
                        sustain: level,
                        end: -level,
                        attack_s: time,
                        decay_s: time,
                        release_s: time,
                        attack_curve: curve,
                        decay_curve: curve,
                        release_curve: curve,
                        looping,
                        time_by_velocity: 1.0,
                        time_by_key: -1.0,
                        ..PitchEnvelope::default()
                    });
                    patch.ops[OP_A].wave.shape = Shape::Saw;
                    patch.global.spread = 1.0;
                    let mut engine = Engine::new(rate);
                    engine.set_patch(&patch);
                    for key in [0, 60, 127] {
                        engine.note_on(key, 1.0);
                    }
                    let mut sound = vec![0.0; 2048];
                    engine.render(&mut sound);
                    engine.release_all();
                    engine.render(&mut sound);
                    assert!(sound.iter().all(|s| s.is_finite() && s.abs() <= 12.0));
                }
            }
        }
    }
}

/// A late curve that is over within a sample, from where the pitch is almost at the amount: how much is
/// left to go was no number there, and neither was any pitch of the note, nor any later note.
#[test]
fn a_key_pressed_again_next_to_the_amount_has_a_pitch() {
    for rules in [Rules::FIRST, Rules::NEWEST] {
        for (mode, again) in [(VoiceMode::Mono, 50), (VoiceMode::Poly, 48)] {
            for attack_s in [1e-9, 2e-7, 1e-5] {
                for gap in [1, 2, 5, 10, 20, 48, 96, 144, 240] {
                    let what = format!("{rules:?}, {mode:?}, {attack_s} s, {gap} samples");
                    let mut patch = sine(PitchEnvelope {
                        amount: 24.0,
                        attack_s,
                        decay_s: 0.8,
                        attack_curve: -1.0,
                        decay_curve: -1.0,
                        ..PitchEnvelope::default()
                    });
                    patch.rules = rules;
                    patch.playing.mode = mode;
                    patch.global.tone = 0.3;
                    let mut engine = Engine::new(SR);
                    engine.set_patch(&patch);
                    engine.note_on(48, 1.0);
                    engine.render(&mut vec![0.0; gap]);
                    engine.note_on(again, 1.0);
                    let mut sound = vec![0.0; 20 * MS];
                    engine.render(&mut sound);
                    assert!(sound.iter().all(|s| s.is_finite()), "{what}");
                    // Silence would be no number either, only made harmless.
                    let peak =
                        |sound: &[f32]| sound.iter().fold(0.0f32, |most, s| most.max(s.abs()));
                    let quietest = sound[MS..].chunks(10 * MS).map(peak).fold(1.0, f32::min);
                    assert!(quietest > 0.5, "{what}: {quietest}");
                }
            }
        }
    }
}
