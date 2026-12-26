//! What rendering costs, run by hand:
//! `cargo test --release -p asd4op-engine --test render_cost -- --ignored --nocapture`.

use asd4op_engine::env::{EnvParams, EnvShape, Looping};
use asd4op_engine::{
    Engine, FilterPatch, FmKind, Global, Lfo, LfoShape, Matrix, MatrixSource, Patch, PitchEnvelope,
    Playing, Route, SaturationCurve, Shape, Shaper, ShaperCurve, Source, Target, Unison,
};
use std::time::{Duration, Instant};

const SR: f32 = 48_000.0;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.1,
    sustain: 1.0,
    release_s: 0.05,
};

/// All voices with all operators in a stack of four.
fn stack() -> Patch {
    let mut patch = Patch {
        algorithm: 1,
        ..Patch::default()
    };
    for (op, ratio) in patch.ops.iter_mut().zip([1.0, 2.0, 3.0, 4.0]) {
        op.ratio = ratio;
        op.level = 0.5;
        op.env = HELD;
    }
    patch
}

fn with_pitch_envelope(decay_s: f32) -> Patch {
    Patch {
        pitch_envelope: PitchEnvelope {
            amount: 24.0,
            decay_s,
            ..PitchEnvelope::default()
        },
        ..stack()
    }
}

/// Followed with every sample while it moves.
fn in_stages(seconds: f32) -> Patch {
    Patch {
        pitch_envelope: PitchEnvelope {
            initial: 36.0,
            amount: 24.0,
            sustain: 12.0,
            end: -12.0,
            attack_s: seconds,
            decay_s: seconds,
            release_s: seconds,
            ..PitchEnvelope::default()
        },
        ..stack()
    }
}

fn with_filter(steep: bool) -> Patch {
    let filter = FilterPatch {
        on: true,
        steep,
        resonance: 0.5,
        drive: 0.5,
        envelope: 0.5,
        env: EnvParams {
            // Moves all the time.
            attack_s: 20.0,
            ..HELD
        },
        ..FilterPatch::default()
    };
    Patch { filter, ..stack() }
}

fn with_lfo(shape: LfoShape, target: Target) -> Patch {
    let lfo = Lfo {
        shape,
        amount: 0.3,
        target,
        ..Lfo::default()
    };
    Patch { lfo, ..stack() }
}

/// Every source of the matrix on two targets.
fn with_matrix() -> Patch {
    let mut targets = Target::working().skip(1);
    let matrix = Matrix(MatrixSource::ALL.map(|_| {
        std::array::from_fn(|_| Route {
            target: targets.next().unwrap(),
            amount: 0.3,
        })
    }));
    Patch { matrix, ..stack() }
}

fn measure(name: &str, patch: &Patch, source: Option<Source>) {
    measure_played(name, patch, source, |_, _| {});
}

/// What the player does with the controllers before each block, given its number.
type Play = fn(&mut Engine, usize);

fn measure_played(name: &str, patch: &Patch, source: Option<Source>, play: Play) {
    let mut engine = playing(patch, 16);
    engine.set_source(source);
    measure_engine(name, engine, play);
}

/// Holding so many notes.
fn playing(patch: &Patch, notes: u8) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    for key in 40..40 + notes {
        engine.note_on(key, 1.0);
    }
    engine
}

fn measure_engine(name: &str, mut engine: Engine, play: Play) {
    // Both sides, as the plugin renders them.
    let (mut left, mut right) = ([0.0f32; 512], [0.0f32; 512]);
    let blocks = (10.0 * SR) as usize / left.len();
    let mut worst = Duration::ZERO;
    let start = Instant::now();
    for number in 0..blocks {
        let block = Instant::now();
        play(&mut engine, number);
        engine.render_stereo(&mut left, &mut right);
        worst = worst.max(block.elapsed());
    }
    let share = start.elapsed().as_secs_f64() * 10.0;
    let worst = worst.as_secs_f64() * 1000.0;
    println!("{name}: {share:.1} % of one core, worst 512-frame block {worst:.3} ms");
}

#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_all_voices() {
    let plain = stack();
    let mut feedback = plain;
    for op in &mut feedback.ops {
        op.feedback = 1.0;
    }
    let every_target: Source = |moment, offsets| {
        let offset = 0.3 * (moment.clock as f32 * 1e-4).sin();
        for target in Target::working() {
            offsets.add(target, offset);
        }
    };
    measure("nothing moving", &plain, None);
    for shape in [Shape::Saw, Shape::Drawn, Shape::Noise] {
        let mut waves = plain;
        for op in &mut waves.ops {
            op.wave.shape = shape;
        }
        measure(&format!("all operators on {}", shape.name()), &waves, None);
    }
    measure("full feedback", &feedback, None);
    measure("pitch envelope moving", &with_pitch_envelope(20.0), None);
    measure("pitch envelope settled", &with_pitch_envelope(0.03), None);
    measure("pitch envelope in stages, moving", &in_stages(20.0), None);
    measure("pitch envelope in stages, settled", &in_stages(0.01), None);
    // Each voice glides from the note before for the whole time.
    let playing = Playing {
        glide_s: 20.0,
        glide_always: true,
        ..Playing::default()
    };
    measure("gliding", &Patch { playing, ..plain }, None);
    measure("every target moving", &plain, Some(every_target));
    measure("filter", &with_filter(false), None);
    measure("filter with 24 dB", &with_filter(true), None);
    measure(
        "filter with 24 dB, every target moving",
        &with_filter(true),
        Some(every_target),
    );
    for target in [Target::Volume, Target::Pitch] {
        for shape in [LfoShape::Sine, LfoShape::Square] {
            let name = format!("lfo, {} on {}", shape.name(), target.name());
            measure(&name, &with_lfo(shape, target), None);
        }
    }
    measure("matrix, controllers at rest", &with_matrix(), None);
    let every_controller: Play = |engine, block| {
        // Another place in every block, so that something always glides.
        let place = (block % 100) as f32 / 100.0;
        engine.aftertouch(place);
        engine.key_aftertouch(40, 1.0 - place);
        engine.bend(2.0 * place - 1.0);
        engine.mod_wheel(place);
    };
    measure_played(
        "matrix, every controller moving",
        &with_matrix(),
        None,
        every_controller,
    );
    let everything = Patch {
        matrix: with_matrix().matrix,
        lfo: with_lfo(LfoShape::Sine, Target::PitchB).lfo,
        filter: with_filter(true).filter,
        ..with_pitch_envelope(20.0)
    };
    measure_played("everything at once", &everything, None, every_controller);
    // Twice the voices.
    let spread = Global {
        spread: 0.5,
        ..Global::default()
    };
    measure(
        "spread",
        &Patch {
            global: spread,
            ..plain
        },
        None,
    );
    let shaped = Global {
        tone: 0.5,
        shaper: Shaper {
            on: true,
            curve: ShaperCurve::Soft,
            drive: 0.8,
            mix: 0.7,
        },
        ..spread
    };
    measure(
        "spread, tone and the shaper",
        &Patch {
            global: shaped,
            ..plain
        },
        None,
    );
    measure_played(
        "everything at once, with spread, tone and the shaper",
        &Patch {
            global: shaped,
            ..everything
        },
        None,
        every_controller,
    );
    // The same times without curves or loops, as envelopes were before.
    let mut plain_envelopes = looping();
    for op in &mut plain_envelopes.ops {
        op.env_shape = EnvShape::default();
    }
    plain_envelopes.filter.env_shape = EnvShape::default();
    measure("envelopes plain", &plain_envelopes, None);
    measure("envelopes curved and looping", &looping(), None);
    // Every voice works out its envelopes again in every block.
    let time_turned: Play = |engine, block| {
        let mut patch = looping();
        patch.envelope_time = 0.5 + (block % 100) as f32 / 100.0;
        engine.set_patch(&patch);
    };
    measure_played("envelope time turned", &looping(), None, time_turned);
}

/// Eight notes of one operator that another, silent one starts again, and all four operators where
/// three do so.
#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_sync() {
    let still = |_: &mut Engine, _: usize| {};
    for shape in [Shape::Sine, Shape::Saw] {
        for voices in [1, 8] {
            let mut two = stack();
            two.algorithm = 11;
            two.global.unison.voices = voices;
            two.ops[0].ratio = 2.7;
            two.ops[0].wave.shape = shape;
            for op in &mut two.ops[1..] {
                op.level = 0.0;
            }
            let mut four = two;
            for (op, ratio) in four.ops.iter_mut().zip([2.7, 3.3, 1.4, 1.0]) {
                op.level = 0.5;
                op.ratio = ratio;
                op.wave.shape = shape;
            }
            for (name, patch, followers) in [("one operator", two, 1), ("four", four, 3)] {
                let mut synced = patch;
                for (x, op) in synced.ops.iter_mut().enumerate().take(followers) {
                    op.sync = Some(x + 1);
                }
                for (with, patch) in [("without", patch), ("with", synced)] {
                    let name = format!("{name}, {}, {voices} copies, {with} sync", shape.name());
                    measure_engine(&name, playing(&patch, 8), still);
                }
            }
        }
    }
}

/// Eight notes of a stack of four, whose operators modulate each other in one way or the other.
#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_upward_fm() {
    let still = |_: &mut Engine, _: usize| {};
    for shape in [Shape::Sine, Shape::Saw] {
        for voices in [1, 8] {
            for sync in [None, Some(3)] {
                for fm in [FmKind::Phase, FmKind::Up] {
                    let mut patch = stack();
                    patch.global.unison.voices = voices;
                    for op in &mut patch.ops {
                        op.fm = fm;
                        op.level = 0.2;
                    }
                    patch.ops[0].wave.shape = shape;
                    patch.ops[0].sync = sync;
                    let with = if sync.is_some() { ", with sync" } else { "" };
                    let name = shape.name();
                    let name = format!("{}, {name}, {voices} copies{with}", fm.name());
                    measure_engine(&name, playing(&patch, 8), still);
                }
            }
        }
    }
}

/// Eight notes with four operators and the filter.
#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_unison() {
    let with = |spread: f32, voices: u8| Patch {
        global: Global {
            spread,
            unison: Unison {
                voices,
                ..Unison::default()
            },
            ..Global::default()
        },
        ..with_filter(false)
    };
    let still = |_: &mut Engine, _: usize| {};
    measure_engine("8 notes", playing(&with(0.0, 1), 8), still);
    measure_engine("8 notes, spread", playing(&with(0.5, 1), 8), still);
    for voices in [2, 4, 8] {
        let name = format!("8 notes, {voices} copies");
        measure_engine(&name, playing(&with(0.0, voices), 8), still);
    }
    let mut saws = with(0.0, 8);
    for op in &mut saws.ops {
        op.wave.shape = Shape::Saw;
    }
    measure_engine("8 notes, 8 copies of saws", playing(&saws, 8), still);
    let mut turned = with(0.0, 8);
    turned.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::UnisonDetune,
        amount: 0.8,
    };
    let wheel: Play = |engine, block| engine.mod_wheel((block % 100) as f32 / 100.0);
    let name = "8 notes, 8 copies, the wheel moving their detune";
    measure_engine(name, playing(&turned, 8), wheel);
}

/// Every envelope on a curve, and looping: the operators' in time with the song, the filter's
/// by itself.
fn looping() -> Patch {
    let mut patch = with_filter(true);
    let shape = EnvShape {
        attack_curve: 0.5,
        decay_curve: -0.5,
        looping: Looping::Synced(0.25),
        time_by_velocity: 0.5,
        ..EnvShape::default()
    };
    for op in &mut patch.ops {
        op.env = EnvParams {
            attack_s: 0.01,
            decay_s: 0.05,
            sustain: 0.5,
            release_s: 0.05,
        };
        op.env_shape = shape;
    }
    patch.filter.env.attack_s = 0.05;
    patch.filter.env_shape = EnvShape {
        looping: Looping::Free,
        ..shape
    };
    patch
}

/// Eight notes with and without the soft top, at the sample rate and at twice that.
#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_the_soft_top() {
    let still = |_: &mut Engine, _: usize| {};
    for (at, sync) in [("the sample rate", None), ("twice the rate", Some(1))] {
        for copies in [1, 8] {
            let mut patch = stack();
            patch.algorithm = 11;
            patch.ops[0].sync = sync;
            patch.global.unison.voices = copies;
            for op in &mut patch.ops {
                op.wave.shape = Shape::Saw;
            }
            for (with, on) in [("without", false), ("with", true)] {
                patch.global.soft_top = on;
                let name = format!("saws at {at}, {copies} copies, {with} the soft top");
                measure_engine(&name, playing(&patch, 8), still);
            }
        }
    }
}

/// Eight notes with the ladder and with the saturation, beside the filter that is not a ladder.
#[test]
#[ignore = "measures, checks nothing"]
fn cost_of_the_ladder_and_the_saturation() {
    let still = |_: &mut Engine, _: usize| {};
    for copies in [1, 8] {
        let measure_with = |name: &str, change: &dyn Fn(&mut FilterPatch)| {
            let mut patch = with_filter(true);
            patch.global.unison.voices = copies;
            change(&mut patch.filter);
            measure_engine(
                &format!("{name}, {copies} copies"),
                playing(&patch, 8),
                still,
            );
        };
        measure_with("no filter", &|filter| filter.on = false);
        measure_with("24 dB", &|filter| filter.drive = 0.0);
        measure_with("24 dB and drive", &|_| {});
        measure_with("ladder", &|filter| filter.ladder = 4);
        for curve in SaturationCurve::ALL {
            let name = curve.name();
            let saturate = |filter: &mut FilterPatch| {
                filter.saturation = 0.5;
                filter.saturation_curve = curve;
            };
            measure_with(&format!("{name} saturation alone"), &|filter| {
                filter.on = false;
                saturate(filter);
            });
            measure_with(&format!("ladder and {name} saturation"), &|filter| {
                filter.ladder = 4;
                saturate(filter);
            });
        }
    }
}
