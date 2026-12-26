//! Upward FM of an operator that another one restarts. When the modulator is restarted with it, both
//! begin anew at the same moment. A triangle at half the leader's ratio, from its lowest point on, then
//! is a ramp from 0 to 1 in each cycle of the leader, and leads the carrier along
//! start + R × (u + k × u² / 2), u being 0..1 through that cycle.

mod spectrum;

use asd4op_engine::env::EnvParams;
use asd4op_engine::wave::MAX_PARTIALS;
use asd4op_engine::{
    Engine, FmKind, Levels, MatrixSource, OP_A, OP_B, OP_C, OP_D, OpPatch, Patch, Phases, Route,
    Shape, Target, algorithm, key_to_hz,
};
use spectrum::{REACH, is_off_partials, windowed_spectrum};
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
const LEN: usize = 1 << 15;
const DEPTH: f64 = 16.0;
/// Of the carrier to the leader.
const RATIO: f64 = 2.0;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

/// The levels and the phases, in degrees, of the first partials of a drawn wave.
type Drawn = &'static [(f64, f64)];

const SINE: Drawn = &[(1.0, 0.0)];
const DRAWN: Drawn = &[
    (0.6, 30.0),
    (0.5, 200.0),
    (0.4, 90.0),
    (0.3, 0.0),
    (0.35, 310.0),
    (0.2, 140.0),
    (0.15, 60.0),
    (0.1, 250.0),
];

/// C restarts A and B, and B raises A by up to `k` times.
fn ramp(k: f64) -> Patch {
    let op = OpPatch {
        env: HELD,
        ..OpPatch::default()
    };
    let mut patch = Patch {
        ops: [op; 4],
        gain: 0.5,
        ..Patch::default()
    };
    patch.ops[OP_A].level = 1.0;
    patch.ops[OP_A].ratio = RATIO as f32;
    patch.ops[OP_A].phase = 40.0;
    patch.ops[OP_A].sync = Some(OP_C);
    patch.ops[OP_A].wave.shape = Shape::Drawn;
    patch.ops[OP_B].level = (k / DEPTH) as f32;
    patch.ops[OP_B].ratio = 0.5;
    patch.ops[OP_B].phase = 270.0;
    patch.ops[OP_B].sync = Some(OP_C);
    patch.ops[OP_B].fm = FmKind::Up;
    patch.ops[OP_B].wave.shape = Shape::Triangle;
    patch
}

fn fix(op: &mut OpPatch, hz: f64) {
    op.fixed = true;
    op.fixed_hz = hz as f32;
    op.fixed_multi = 1.0;
}

/// With all of them at fixed frequencies, C on a bin of the spectrum.
fn at_bin(patch: &Patch, bin: usize, rate: f32) -> Patch {
    let hz = bin as f64 * f64::from(rate) / LEN as f64;
    let mut patch = *patch;
    for op in &mut patch.ops {
        fix(op, hz * f64::from(op.ratio));
    }
    patch
}

/// The odd bin that is nearest to a key.
fn bin_of(key: u8, rate: f32) -> usize {
    let bins = key_to_hz(key) * LEN as f32 / rate;
    2 * (bins / 2.0) as usize + 1
}

fn engine(patch: &Patch, drawn: Drawn, rate: f32) -> Engine {
    let mut engine = Engine::new(rate);
    let (mut levels, mut phases): (Levels, Phases) = ([0.0; MAX_PARTIALS], [0.0; MAX_PARTIALS]);
    for (place, (level, phase)) in drawn.iter().enumerate() {
        (levels[place], phases[place]) = (*level as f32, *phase as f32);
    }
    engine.drawn_waves().set_partials(OP_A, &levels, &phases);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, len: usize) -> Vec<f32> {
    let mut sound = vec![0.0; len];
    for block in sound.chunks_mut(256) {
        engine.render(block);
    }
    sound
}

fn held(patch: &Patch, drawn: Drawn, rate: f32, len: usize) -> Vec<f32> {
    let mut engine = engine(patch, drawn, rate);
    engine.note_on(60, 1.0);
    render(&mut engine, 4096);
    render(&mut engine, len)
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

fn furthest(x: &[f32], y: &[f32]) -> f32 {
    let apart = x.iter().zip(y).map(|(x, y)| (x - y).abs());
    apart.fold(0.0, f32::max)
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

/// The height of the first `count` partials of a wave that begins again in each cycle of the leader, and
/// is `at(u)` through it.
fn exact_partials(count: usize, at: impl Fn(f64) -> f64) -> Vec<f64> {
    const STEPS: usize = 1 << 15;
    let wave: Vec<f64> = (0..STEPS)
        .map(|step| at((step as f64 + 0.5) / STEPS as f64))
        .collect();
    (1..=count)
        .map(|n| {
            let turn = |step: usize| TAU * n as f64 * (step as f64 + 0.5) / STEPS as f64;
            let sum = |of: fn(f64) -> f64| -> f64 {
                let steps = wave.iter().enumerate();
                steps.map(|(step, value)| value * of(turn(step))).sum()
            };
            2.0 / STEPS as f64 * sum(f64::cos).hypot(sum(f64::sin))
        })
        .collect()
}

/// What the carrier plays by the formula.
fn formula(drawn: Drawn, k: f64, u: f64) -> f64 {
    let cycles = 40.0 / 360.0 + RATIO * (u + k * u * u / 2.0);
    let partials = drawn.iter().zip(1..);
    let wave = partials.map(|((level, phase), n)| {
        level * (TAU * f64::from(n) * cycles + phase.to_radians()).sin()
    });
    0.5 * wave.sum::<f64>()
}

/// The height of a partial in a [`windowed_spectrum`], whose window takes this much from all.
fn height(bins: &[f64], bin: usize) -> f64 {
    bins[bin] / 0.35875
}

fn loudest_off(sound: &[f32], bin: usize, rate: f32) -> f64 {
    let bins = windowed_spectrum(sound);
    let end = (20_000.0 * sound.len() as f32 / rate) as usize;
    let loudest = |off: bool| {
        let own = bins[..end].iter().enumerate().skip(REACH + 1);
        own.filter(|(at, _)| is_off_partials(*at, bin) == off)
            .fold(0.0f64, |most, (_, height)| most.max(*height))
    };
    db(loudest(true) / loudest(false))
}

#[test]
fn a_ramp_raises_the_carrier_along_the_formula() {
    for (name, drawn) in [("sine", SINE), ("drawn", DRAWN)] {
        for k in [1.0, 3.25, 6.0] {
            for rate in [44_100.0, 48_000.0, 96_000.0] {
                for key in [32, 44, 56, 68, 80] {
                    let bin = bin_of(key, rate);
                    let patch = at_bin(&ramp(k), bin, rate);
                    let sound = held(&patch, drawn, rate, LEN);
                    let bins = windowed_spectrum(&sound);
                    let hz = f64::from(rate) / LEN as f64 * bin as f64;
                    let count = (16_000.0 / hz) as usize;
                    let expected = exact_partials(count, |u| formula(drawn, k, u));
                    let loudest = expected.iter().copied().fold(0.0, f64::max);
                    let mut worst = 0.0f64;
                    for (expected, n) in expected.iter().zip(1..) {
                        if db(expected / loudest) > -40.0 {
                            worst = worst.max(db(height(&bins, n * bin) / expected).abs());
                        }
                    }
                    let off = loudest_off(&sound, bin, rate);
                    let case = format!("{name}, k {k}, {rate}, key {key}");
                    println!("{case}: partials within {worst:.2} dB, what folds {off:.1} dB");
                    // On high keys the eighth partial goes past the top of the band and back.
                    let (most, limit) = match key {
                        80 if rate < 50_000.0 => (2.0, -55.0),
                        68.. => (1.0, -70.0),
                        _ => (0.4, -95.0),
                    };
                    assert!(worst < most, "{case}: {worst} dB");
                    assert!(off < limit, "{case}: {off} dB");
                }
            }
        }
    }
}

/// So many steps of the [`simulation`] to a sample.
const STEPS: usize = 32;

/// What a patch plays at 48 kHz, worked out in small steps, with each restart at its exact moment, for the
/// level of B in the course of the note. Without phase modulation and feedback.
fn simulation(patch: &Patch, drawn: Drawn, len: usize, level: impl Fn(f64) -> f64) -> Vec<f64> {
    let step = 1.0 / (f64::from(SR) * STEPS as f64);
    let hz = patch.ops.map(|op| op.hz(key_to_hz(60)));
    let starts = patch.ops.map(|op| f64::from(op.phase) / 360.0);
    let wave = |x: usize, cycles: f64| match patch.ops[x].wave.shape {
        Shape::Triangle => (TAU * cycles).sin().asin() * 4.0 / TAU,
        Shape::Drawn => {
            let partials = drawn.iter().zip(1..);
            let partial = |((level, phase), n): (&(f64, f64), u32)| {
                level * (TAU * f64::from(n) * cycles + phase.to_radians()).sin()
            };
            partials.map(partial).sum()
        }
        _ => (TAU * cycles).sin(),
    };
    let wires = algorithm(patch.algorithm).mods;
    let (mut phase, mut own) = (starts, starts);
    let mut before = [None; 4];
    let mut sound = Vec::new();
    for n in 0..len * STEPS {
        let mut out = [0.0; 4];
        // The share of the last step that lies after a restart, for the operators that had one in it.
        let mut after = [None; 4];
        for x in (0..4).rev() {
            let raise: f64 = (x + 1..4)
                .filter(|from| wires[x] & 1 << from != 0)
                .map(|from| {
                    let level = match from {
                        OP_B => level(n as f64 * step),
                        _ => f64::from(patch.ops[from].level),
                    };
                    DEPTH * level * (1.0 + out[from]) / 2.0
                })
                .sum();
            let speed = hz[x] * (1.0 + raise);
            // A modulator that jumped has the old speed until then and the new one after it.
            let jump =
                (x + 1..4).find_map(|from| after[from].filter(|_| wires[x] & 1 << from != 0));
            let share = jump.unwrap_or(0.5);
            let mean = |before: f64| before * (1.0 - share) + speed * share;
            phase[x] += step * before[x].map_or(0.0, mean);
            // Where the leader has come round, and by how much.
            if let Some(leader) = patch.ops[x].sync.filter(|_| n > 0) {
                let past = own[leader].fract();
                if past < hz[leader] * step {
                    phase[x] = starts[x] + past / hz[leader] * speed;
                    after[x] = Some(past / hz[leader] / step);
                }
            }
            before[x] = Some(speed);
            out[x] = wave(x, phase[x]);
        }
        // After all of them: those that it restarts come later in this loop, and see where it is now.
        for (own, hz) in own.iter_mut().zip(hz) {
            *own += hz * step;
        }
        sound.push(f64::from(patch.gain) * out[OP_A]);
    }
    sound
}

/// How far a sound is from its simulation in the `len` samples from one on, in decibels under it: over
/// what is below 3 kHz, with the phases. Higher partials come later by the way back from twice the rate,
/// the higher the more, and their heights are tested above.
fn apart(sound: &[f32], simulated: &[f64], from: usize, len: usize) -> f64 {
    let bin = |samples: &mut dyn Iterator<Item = f64>, count: usize, bin: usize| {
        let turn = TAU * bin as f64 / count as f64;
        let mut sum = [0.0; 2];
        for (n, sample) in samples.enumerate() {
            let window = 0.5 - 0.5 * (TAU * n as f64 / count as f64).cos();
            let (sine, cosine) = (turn * n as f64).sin_cos();
            sum[0] += sample * window * cosine / count as f64;
            sum[1] += sample * window * sine / count as f64;
        }
        sum
    };
    let (mut left, mut all) = (0.0, 0.0);
    let highest = (3_000.0 / f64::from(SR) * len as f64) as usize;
    for k in (2..highest).step_by(3) {
        let own = bin(
            &mut sound[from..from + len].iter().map(|s| f64::from(*s)),
            len,
            k,
        );
        let steps = &simulated[from * STEPS..(from + len) * STEPS];
        let expected = bin(&mut steps.iter().copied(), len * STEPS, k);
        left += (own[0] - expected[0]).powi(2) + (own[1] - expected[1]).powi(2);
        all += expected[0].powi(2) + expected[1].powi(2);
    }
    10.0 * (left / all).log10()
}

/// Plays a patch from the start of a note, and compares it there with its simulation.
fn apart_from_simulation(patch: &Patch, drawn: Drawn) -> f64 {
    let mut engine = engine(patch, drawn, SR);
    engine.note_on(60, 1.0);
    let sound = render(&mut engine, 2048 + 512);
    let level = f64::from(patch.ops[OP_B].level);
    let simulated = simulation(patch, drawn, sound.len(), |_| level);
    apart(&sound, &simulated, 512, 2048)
}

/// Who restarts whom decides what the carrier follows: the same run of a modulator that the same leader
/// restarts, or else its wave as it is heard.
#[test]
fn it_is_exact_whoever_leads() {
    let mut base = ramp(3.25);
    base.ops[OP_A].wave.shape = Shape::Sine;
    base.ops[OP_D].ratio = 1.37;
    let with = |change: &dyn Fn(&mut Patch)| {
        let mut patch = base;
        change(&mut patch);
        patch
    };
    let cases = [
        ("both", base),
        ("only the carrier", with(&|p| p.ops[OP_B].sync = None)),
        ("only the modulator", with(&|p| p.ops[OP_A].sync = None)),
        ("two leaders", with(&|p| p.ops[OP_B].sync = Some(OP_D))),
        (
            "the modulator leads",
            with(&|p| {
                p.ops[OP_B].sync = None;
                p.ops[OP_A].sync = Some(OP_B);
            }),
        ),
        (
            "a sine begins halfway up",
            with(&|p| {
                p.ops[OP_B].wave.shape = Shape::Sine;
                p.ops[OP_B].ratio = 1.6;
                p.ops[OP_B].phase = 20.0;
            }),
        ),
        (
            "a chain",
            with(&|p| {
                p.algorithm = 1;
                p.ops[OP_C] = OpPatch {
                    level: 0.1,
                    ratio: 0.8,
                    ..p.ops[OP_B]
                };
                for op in &mut p.ops[..OP_D] {
                    op.sync = Some(OP_D);
                }
            }),
        ),
        (
            "a chain of two leaders",
            with(&|p| {
                p.algorithm = 1;
                p.ops[OP_C].level = 0.08;
                p.ops[OP_C].fm = FmKind::Up;
                p.ops[OP_C].sync = Some(OP_D);
            }),
        ),
        (
            "two into one",
            with(&|p| {
                p.ops[OP_D].level = 0.1;
                p.ops[OP_D].fm = FmKind::Up;
            }),
        ),
    ];
    for (name, patch) in cases {
        let apart = apart_from_simulation(&patch, SINE);
        println!("{name}: {apart:.1} dB");
        assert!(apart < -50.0, "{name}: {apart}");
    }
}

/// The ramp gets steeper all the time.
#[test]
fn the_envelope_and_the_wheel_sweep_it_along_the_formula() {
    let rate = f64::from(SR);
    let mut patch = ramp(4.0);
    patch.ops[OP_B].env.attack_s = 0.2;
    let mut swept = engine(&patch, DRAWN, SR);
    swept.note_on(60, 1.0);
    let sound = render(&mut swept, 9000);
    let level = |time: f64| 0.25 * ((time + 0.5 / rate) / 0.2).min(1.0);
    let simulated = simulation(&patch, DRAWN, sound.len(), level);
    for from in [512, 3000, 6900] {
        let apart = apart(&sound, &simulated, from, 2048);
        println!("envelope from {from}: {apart:.1} dB");
        assert!(apart < -50.0, "envelope from {from}: {apart}");
    }

    // The wheel, which has been moved under the note, has led all that is restarted to the same.
    let mut patch = ramp(1.0);
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::LevelB,
        amount: 0.25,
    };
    let patch = at_bin(&patch, 179, SR);
    let mut wheel = engine(&patch, DRAWN, SR);
    wheel.note_on(60, 1.0);
    render(&mut wheel, 4096);
    for (position, k) in [(0.25, 2.0), (1.0, 5.0), (0.0, 1.0)] {
        wheel.mod_wheel(position);
        render(&mut wheel, 4096);
        let bins = windowed_spectrum(&render(&mut wheel, LEN));
        let expected = exact_partials(40, |u| formula(DRAWN, k, u));
        let loudest = expected.iter().copied().fold(0.0, f64::max);
        for (expected, n) in expected.iter().zip(1..) {
            if db(expected / loudest) > -40.0 {
                let off = db(height(&bins, n * 179) / expected);
                assert!(off.abs() < 0.3, "wheel at {position}, partial {n}: {off}");
            }
        }
    }
}

/// A drawn wave goes as high as its partials add up to, and the tables follow the speed there is.
#[test]
fn a_loud_drawn_modulator_folds_nothing() {
    let bin = 101;
    for sync in [None, Some(OP_C)] {
        let mut patch = at_bin(&ramp(3.0), bin, SR);
        patch.ops[OP_A].sync = sync;
        patch.ops[OP_B].sync = sync;
        patch.ops[OP_A].wave.shape = Shape::Saw;
        patch.ops[OP_B].wave.shape = Shape::Drawn;
        let mut engine = engine(&patch, DRAWN, SR);
        // It adds up to 4 at its highest.
        let loud: Vec<f32> = [1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0].to_vec();
        let turned: Vec<f32> = [90.0, 0.0, 90.0, 0.0, 90.0, 0.0, 90.0].to_vec();
        engine.drawn_waves().set_partials(OP_B, &loud, &turned);
        engine.note_on(60, 1.0);
        render(&mut engine, LEN);
        // B alone is at half the bins of C.
        let sound = render(&mut engine, 2 * LEN);
        let off = loudest_off(&sound, bin, SR);
        println!("{sync:?}: {off:.1} dB");
        assert!(off < -60.0, "{sync:?}: {off}");
    }
}

#[test]
fn each_copy_of_unison_goes_with_its_own_copy_of_the_leader() {
    let bin = 151;
    let mut patch = at_bin(&ramp(3.25), bin, SR);
    patch.global.unison.detune = 0.0;
    let alone = windowed_spectrum(&held(&patch, DRAWN, SR, LEN));
    for voices in [2, 4, 8] {
        // In step by their pitches, but each at its own place: what is heard is as clean as one.
        patch.global.unison.voices = voices;
        let sound = held(&patch, DRAWN, SR, LEN);
        assert_ne!(sound, held(&at_bin(&ramp(3.25), bin, SR), DRAWN, SR, LEN));
        let off = loudest_off(&sound, bin, SR);
        assert!(off < -80.0, "{voices}: {off}");
        // None of the copies can add more to a partial than the note alone has.
        let bins = windowed_spectrum(&sound);
        for n in 1..60 {
            let most = f64::from(voices) * height(&alone, n * bin) + 1e-4;
            assert!(height(&bins, n * bin) < most, "{voices}, partial {n}");
        }
    }
}

#[test]
fn feedback_stays_clean() {
    let bin = 151;
    for (a, b) in [(0.1, 0.0), (0.0, 0.2), (0.3, 0.2)] {
        let mut patch = at_bin(&ramp(3.25), bin, SR);
        patch.ops[OP_A].wave.shape = Shape::Sine;
        patch.ops[OP_B].wave.shape = Shape::Sine;
        patch.ops[OP_A].feedback = a;
        patch.ops[OP_B].feedback = b;
        let off = loudest_off(&held(&patch, SINE, SR, LEN), bin, SR);
        println!("{a}, {b}: {off:.1} dB");
        assert!(off < -70.0, "{a}, {b}: {off}");
    }
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    let patch = ramp(5.0);
    let mut whole = engine(&patch, DRAWN, SR);
    whole.note_on(57, 1.0);
    let whole = render(&mut whole, 4800);
    for size in [1, 7, 64, 1000] {
        let mut engine = engine(&patch, DRAWN, SR);
        engine.note_on(57, 1.0);
        let mut sound = vec![0.0; 4800];
        for block in sound.chunks_mut(size) {
            engine.render(block);
        }
        assert!(furthest(&sound, &whole) < 1e-4, "{size}");
    }
}

/// Whatever is changed at once under a note, nothing is steeper than the sounds before and after it.
#[test]
fn a_parameter_that_jumps_does_not_click() {
    // At these ratios a sine goes on through its restart, but it jumps at the depths between them. So the
    // steepest of those on the way is what the sound has by itself.
    let mut base = ramp(2.0);
    base.ops[OP_A].wave.shape = Shape::Sine;
    let with = |change: &dyn Fn(&mut Patch)| {
        let mut patch = base;
        change(&mut patch);
        patch
    };
    let steepest = |patch: &Patch| {
        let on_the_way = (0..=20).map(|part| {
            let mut patch = *patch;
            patch.ops[OP_B].level *= part as f32 / 20.0;
            largest_step(&held(&patch, SINE, SR, 4800))
        });
        on_the_way.fold(0.0, f32::max)
    };
    for (name, other) in [
        ("the kind", with(&|p| p.ops[OP_B].fm = FmKind::Phase)),
        ("the modulator off", with(&|p| p.ops[OP_B].on = false)),
        (
            "no leader",
            with(&|p| (p.ops[OP_A].sync, p.ops[OP_B].sync) = (None, None)),
        ),
        ("one leader", with(&|p| p.ops[OP_B].sync = None)),
        (
            "another wave",
            with(&|p| p.ops[OP_B].wave.shape = Shape::Sine),
        ),
    ] {
        for (before, after) in [(base, other), (other, base)] {
            let limit = 1.1 * steepest(&before).max(steepest(&after));
            for wait in 4800..4816 {
                let mut engine = engine(&before, SINE, SR);
                engine.note_on(60, 1.0);
                let mut sound = render(&mut engine, wait);
                engine.set_patch(&after);
                sound.extend(render(&mut engine, 2400));
                let step = largest_step(&sound);
                assert!(step <= limit, "{name} after {wait}: {step}, not {limit}");
            }
        }
    }
}
