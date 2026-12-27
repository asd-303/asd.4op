//! A modulator of the kind "up" raises the frequency of what it modulates: by 16 times its level, its
//! envelope and (1 + wave) / 2. So one amount moves the depth and the mean pitch together.

mod spectrum;

use asd4op_engine::env::EnvParams;
use asd4op_engine::params::{
    Kind, LAST_FM_KIND, OP_BASE, OP_FM, OP_LEVEL_BY_KEY, choices, format_value, param, parse_value,
    patch as patch_of,
};
use asd4op_engine::{
    Engine, FmKind, Levels, MatrixSource, NUM_ALGORITHMS, NUM_OPS, OP_A, OP_B, OP_C, OP_D, OpPatch,
    Patch, Playing, Route, Rules, Shape, Source, Target, algorithm, key_to_hz,
};
use spectrum::{REACH, is_off_partials, windowed_spectrum};
use std::f64::consts::{PI, TAU};

const RATES: [f32; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
const SR: f32 = 48_000.0;
const DEPTH: f64 = 16.0;

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

/// B raises the frequency of A, by up to `k` times. C and D are silent.
fn raised(shape: Shape, k: f64) -> Patch {
    let mut patch = Patch::default();
    for op in &mut patch.ops {
        op.env = HELD;
        op.level = 0.0;
        op.ratio = 1.0;
    }
    patch.gain = 0.5;
    patch.ops[OP_A].level = 1.0;
    patch.ops[OP_B].level = (k / DEPTH) as f32;
    patch.ops[OP_B].fm = FmKind::Up;
    patch.ops[OP_B].wave.shape = shape;
    patch
}

fn fix(op: &mut OpPatch, hz: f64) {
    op.fixed = true;
    op.fixed_hz = hz as f32;
    op.fixed_multi = 1.0;
}

fn engine(patch: &Patch, rate: f32) -> Engine {
    let mut engine = Engine::new(rate);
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

fn note(patch: &Patch, rate: f32, key: u8, len: usize) -> Vec<f32> {
    let mut engine = engine(patch, rate);
    engine.note_on(key, 1.0);
    render(&mut engine, len)
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, s| most.max(s.abs()))
}

fn furthest(x: &[f32], y: &[f32]) -> f32 {
    let apart = x.iter().zip(y).map(|(x, y)| (x - y).abs());
    apart.fold(0.0, f32::max)
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

/// Something of each operator that goes on with the time since the note began, in seconds.
type InTime<'a> = &'a dyn Fn(usize, f64) -> f64;

/// The formula, worked out in steps so small that they do not matter: what a patch plays without
/// feedback, for the frequency of each operator in Hz and its level times its envelope.
fn formula(patch: &Patch, rate: f32, len: usize, hz: InTime, level: InTime) -> Vec<f32> {
    let steps = (1.6e6 / f64::from(rate)).ceil() as usize;
    let step = 1.0 / (f64::from(rate) * steps as f64);
    let wave = |x: usize, cycles: f64| match patch.ops[x].wave.shape {
        Shape::Sine => (TAU * cycles).sin(),
        Shape::Triangle => (TAU * cycles).sin().asin() * 2.0 / PI,
        other => panic!("no formula for {other:?}"),
    };
    let wires = algorithm(patch.algorithm);
    let is_in = |operators: u8, x: usize| operators & 1 << x != 0;
    let mut phase = patch.ops.map(|op| f64::from(op.phase) / 360.0);
    let mut speeds = [None; NUM_OPS];
    let mut sound = Vec::new();
    for n in 0..len * steps {
        let time = n as f64 * step;
        let mut out = [0.0; NUM_OPS];
        for x in (0..NUM_OPS).rev() {
            let (mut raise, mut radians) = (0.0, 0.0);
            for from in (x + 1..NUM_OPS).filter(|from| is_in(wires.mods[x], *from)) {
                match patch.ops[from].fm {
                    FmKind::Phase => radians += 10.0 * level(from, time) * out[from],
                    FmKind::Up => raise += DEPTH * level(from, time) * (1.0 + out[from]) / 2.0,
                }
            }
            let speed = hz(x, time) * (1.0 + raise);
            phase[x] += 0.5 * step * speeds[x].map_or(0.0, |before: f64| before + speed);
            speeds[x] = Some(speed);
            out[x] = wave(x, phase[x] + radians / TAU);
        }
        if n % steps == 0 {
            let heard = (0..NUM_OPS).filter(|x| is_in(wires.carriers, *x));
            let sum: f64 = heard.map(|x| level(x, time) * out[x]).sum();
            sound.push((f64::from(patch.gain) * sum) as f32);
        }
    }
    sound
}

/// What is left when the formula is taken away from a sound, in decibels under it. The first samples are
/// not in it: the note begins at once, which has partials without end.
fn left_of(sound: &[f32], formula: &[f32]) -> f64 {
    let power = |sound: &mut dyn Iterator<Item = f32>| -> f64 {
        sound.map(|s| f64::from(s) * f64::from(s)).sum()
    };
    const FROM: usize = 200;
    let mut left = sound.iter().zip(formula).skip(FROM).map(|(a, b)| a - b);
    let mut all = formula.iter().skip(FROM).copied();
    10.0 * (power(&mut left) / power(&mut all)).log10()
}

/// The frequencies and the levels as the patch has them, for a key.
fn still(
    patch: &Patch,
    key: u8,
) -> (
    impl Fn(usize, f64) -> f64 + use<>,
    impl Fn(usize, f64) -> f64 + use<>,
) {
    let (hz, level) = (
        patch.ops.map(|op| op.hz(key_to_hz(key))),
        patch.ops.map(|op| f64::from(op.level)),
    );
    (move |x, _| hz[x], move |x, _| level[x])
}

/// How often a sound rises through 0.
fn cycles(sound: &[f32]) -> f64 {
    let up = sound
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0);
    up.count() as f64
}

/// So many cycles does the sine of A go through in a second.
fn cycles_in_a_second(patch: &Patch) -> f64 {
    cycles(&note(patch, SR, 60, SR as usize))
}

/// The loudest below 20 kHz that belongs to no partial of a frequency, given as its bin, in decibels
/// under the loudest partial.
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

/// The frequency never goes below 0, so each cycle rises through 0 once. Of a square or a saw the
/// partials that are left overshoot, which at the full depth would turn it round for a moment.
#[test]
fn the_mean_pitch_rises_by_half_the_depth() {
    for shape in [Shape::Sine, Shape::Triangle, Shape::Square, Shape::Saw] {
        for k in [0.0, 0.5, 1.0, 3.25, 8.0, 16.0] {
            if k > 8.0 && matches!(shape, Shape::Square | Shape::Saw) {
                continue;
            }
            let mut patch = raised(shape, k);
            fix(&mut patch.ops[OP_A], 200.0);
            fix(&mut patch.ops[OP_B], 50.0);
            let expected = 200.0 * (1.0 + k / 2.0);
            let cycles = cycles_in_a_second(&patch);
            // One may be cut at an end.
            let name = shape.name();
            assert!((cycles - expected).abs() <= 2.0, "{name}, {k}: {cycles}");
        }
    }
}

#[test]
fn the_sound_is_that_of_the_formula() {
    for (n, rate) in RATES.into_iter().enumerate() {
        for (key, k) in [
            (32, 16.0),
            (44, 1.0),
            (44, 6.0),
            (56, 3.25),
            (68, 1.0),
            (80, 3.25),
        ] {
            for (shape, ratio) in [
                (Shape::Sine, 1.0),
                (Shape::Triangle, 0.5),
                (Shape::Sine, 2.37),
            ] {
                let mut patch = raised(shape, k);
                patch.ops[OP_B].ratio = ratio;
                patch.ops[OP_A].phase = 40.0 * n as f32;
                patch.ops[OP_B].phase = 270.0;
                let len = (0.2 * rate) as usize;
                let (hz, level) = still(&patch, key);
                let expected = formula(&patch, rate, len, &hz, &level);
                let left = left_of(&note(&patch, rate, key, len), &expected);
                let name = format!("{shape:?} at {ratio}, key {key}, k {k}, {rate}");
                // The way back from twice the rate brings the highest partials a little later.
                let limit = match key {
                    80 if rate < 50_000.0 => -40.0,
                    80 => -55.0,
                    _ => -70.0,
                };
                assert!(left < limit, "{name}: {left:.1} dB");
            }
        }
    }
}

/// The height of each partial, not only the sum of them.
#[test]
fn the_partials_are_those_of_the_formula() {
    const LEN: usize = 1 << 14;
    for k in [1.0, 3.25, 6.0] {
        // So many bins that the mean pitch is on one too.
        let hz = 128.0 * f64::from(SR) / LEN as f64;
        let mut patch = raised(Shape::Triangle, k);
        fix(&mut patch.ops[OP_A], hz);
        fix(&mut patch.ops[OP_B], hz);
        let (own, level) = still(&patch, 60);
        let expected = formula(&patch, SR, 2 * LEN, &own, &level);
        let sound = note(&patch, SR, 60, 2 * LEN);
        let [sound, expected] = [&sound, &expected].map(|s| windowed_spectrum(&s[LEN..]));
        let loudest = expected.iter().copied().fold(0.0, f64::max);
        let mut compared = 0;
        for (bin, height) in expected.iter().enumerate().skip(REACH + 1) {
            let around = &expected[bin - 1..=(bin + 1).min(expected.len() - 1)];
            if db(height / loudest) < -60.0 || around.iter().any(|other| other > height) {
                continue;
            }
            let apart = db(sound[bin] / height);
            assert!(apart.abs() < 0.1, "k {k}, bin {bin}: {apart} dB");
            compared += 1;
        }
        assert!(compared >= 5, "{compared}");
    }
}

/// In every algorithm, with operators of both kinds: chains, several into one, and one into several.
#[test]
fn modulators_of_both_kinds_go_together() {
    for number in 1..=NUM_ALGORITHMS {
        for kinds in 0..8 {
            let mut patch = raised(Shape::Sine, 0.0);
            patch.algorithm = number as u8;
            for (x, (op, ratio)) in patch.ops.iter_mut().zip([1.0, 2.0, 0.5, 1.5]).enumerate() {
                op.ratio = ratio;
                op.level = [0.8, 0.12, 0.07, 0.1][x];
                let is_up = x > 0 && kinds & 1 << (x - 1) != 0;
                op.fm = if is_up { FmKind::Up } else { FmKind::Phase };
            }
            let (hz, level) = still(&patch, 45);
            let expected = formula(&patch, SR, 9600, &hz, &level);
            let left = left_of(&note(&patch, SR, 45, 9600), &expected);
            assert!(
                left < -50.0,
                "algorithm {number}, kinds {kinds:03b}: {left}"
            );
        }
    }
}

#[test]
fn the_envelope_and_the_wheel_move_depth_and_pitch_together() {
    // A straight attack to the full level.
    let mut patch = raised(Shape::Triangle, 6.0);
    patch.ops[OP_B].env.attack_s = 0.15;
    let (hz, level) = still(&patch, 44);
    // An envelope has the level of the end of each sample, which is played in two halves: a whole sample
    // early at the first and half of one at the second.
    let attack = |x: usize, time: f64| match x {
        OP_B => level(x, time) * ((time + 0.75 / f64::from(SR)) / 0.15).min(1.0),
        _ => level(x, time),
    };
    let expected = formula(&patch, SR, 14_400, &hz, &attack);
    let left = left_of(&note(&patch, SR, 44, 14_400), &expected);
    assert!(left < -55.0, "envelope: {left}");

    // The wheel, moved before the note, adds to the level.
    let mut patch = raised(Shape::Triangle, 1.0);
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::LevelB,
        amount: 0.25,
    };
    let mut engine = engine(&patch, SR);
    engine.mod_wheel(0.5);
    engine.note_on(44, 1.0);
    let sound = render(&mut engine, 9600);
    patch.ops[OP_B].level += 0.125;
    let (hz, level) = still(&patch, 44);
    let left = left_of(&sound, &formula(&patch, SR, 9600, &hz, &level));
    assert!(left < -50.0, "wheel: {left}");

    // Moved under the note, it leads the pitch to where the formula has it.
    fix(&mut patch.ops[OP_A], 200.0);
    fix(&mut patch.ops[OP_B], 50.0);
    let mut engine = self::engine(&patch, SR);
    engine.note_on(44, 1.0);
    render(&mut engine, 4800);
    for (wheel, k) in [(1.0, 7.0), (0.2, 3.8), (0.0, 3.0)] {
        engine.mod_wheel(wheel);
        render(&mut engine, 4800);
        let cycles = cycles(&render(&mut engine, SR as usize));
        assert!((cycles - 200.0 * (1.0 + k / 2.0)).abs() <= 2.0, "{cycles}");
    }

    // FM depth moves this kind too.
    let mut patch = raised(Shape::Triangle, 4.0);
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::FmDepth,
        amount: -1.0,
    };
    let mut engine = self::engine(&patch, SR);
    engine.mod_wheel(0.5);
    engine.note_on(44, 1.0);
    let sound = render(&mut engine, 9600);
    patch.ops[OP_B].level *= 0.5;
    let (hz, level) = still(&patch, 44);
    let left = left_of(&sound, &formula(&patch, SR, 9600, &hz, &level));
    assert!(left < -50.0, "fm depth: {left}");
}

/// As an LFO does it, or the wheel while it is turned.
#[test]
fn a_source_that_moves_the_level_leads_along_the_formula() {
    let patch = raised(Shape::Triangle, 3.0);
    let source: Source = |moment, offsets| {
        offsets.add(Target::LevelB, moment.clock as f32 / SR);
    };
    let mut engine = engine(&patch, SR);
    engine.set_source(Some(source));
    engine.note_on(44, 1.0);
    let sound = render(&mut engine, 9600);
    let (hz, level) = still(&patch, 44);
    // A note runs ahead by what the way back from twice the rate takes, and its sources with it.
    let rising = |x: usize, time: f64| level(x, time) + if x == OP_B { time } else { 0.0 };
    let left = left_of(&sound, &formula(&patch, SR, 9600, &hz, &rising));
    assert!(left < -30.0, "{left}");
}

#[test]
fn a_bend_and_a_glide_take_the_whole_sound_along() {
    let mut patch = raised(Shape::Sine, 3.0);
    patch.ops[OP_B].ratio = 2.0;
    patch.matrix.0[MatrixSource::Bend as usize][0] = Route {
        target: Target::Pitch,
        amount: 0.25,
    };
    let mut bent = engine(&patch, SR);
    bent.bend(1.0);
    bent.note_on(44, 1.0);
    let sound = render(&mut bent, 9600);
    let (hz, level) = still(&patch, 44);
    let up = |x: usize, time: f64| hz(x, time) * 0.25f64.exp2();
    let left = left_of(&sound, &formula(&patch, SR, 9600, &up, &level));
    assert!(left < -50.0, "bend: {left}");

    patch.playing = Playing {
        glide_s: 0.15,
        glide_always: true,
        ..Playing::default()
    };
    for op in &mut patch.ops {
        op.env.release_s = 0.001;
    }
    let mut gliding = engine(&patch, SR);
    gliding.note_on(56, 1.0);
    render(&mut gliding, 480);
    gliding.note_off(56);
    render(&mut gliding, 4800);
    assert_eq!(gliding.active_voices(), 0);
    gliding.note_on(44, 1.0);
    let sound = render(&mut gliding, 9600);
    let down = |x: usize, time: f64| hz(x, time) * (1.0 - (time / 0.15).min(1.0)).exp2();
    let left = left_of(&sound, &formula(&patch, SR, 9600, &down, &level));
    // With and without FM a glide is a few samples late, which adds up in the phase.
    assert!(left < -20.0, "glide: {left}");
}

/// The formula multiplies whatever frequency a carrier has.
#[test]
fn a_fixed_frequency_is_raised_for_every_key_alike() {
    let mut patch = raised(Shape::Sine, 4.0);
    fix(&mut patch.ops[OP_A], 150.0);
    fix(&mut patch.ops[OP_B], 70.0);
    let (hz, level) = still(&patch, 60);
    let expected = formula(&patch, SR, 9600, &hz, &level);
    for key in [30, 60, 90] {
        let left = left_of(&note(&patch, SR, key, 9600), &expected);
        assert!(left < -50.0, "{key}: {left}");
    }
}

/// Feedback bends the wave of a carrier, whose pitch stays as it is, and that of a modulator, which
/// then is as much above as below 0 but for the two samples that feedback is late. From about a third on,
/// where it makes a jump, that is no longer so: a modulator's mean is then below 0, and with it the pitch
/// is lower.
#[test]
fn feedback_stays_phase_modulation_and_leaves_the_mean_pitch() {
    for (a, b) in [(0.0, 0.25), (0.3, 0.0), (0.3, 0.25)] {
        let mut patch = raised(Shape::Sine, 6.0);
        fix(&mut patch.ops[OP_A], 200.0);
        fix(&mut patch.ops[OP_B], 50.0);
        patch.ops[OP_A].feedback = a;
        patch.ops[OP_B].feedback = b;
        let cycles = cycles_in_a_second(&patch);
        assert!((cycles - 800.0).abs() <= 8.0, "{a}, {b}: {cycles}");
    }
}

/// Of the loudest partials of a sound, so many, from the lowest, in bins.
fn loudest_bins(sound: &[f32], count: usize) -> Vec<usize> {
    let mut bins = windowed_spectrum(sound);
    let mut loudest: Vec<usize> = (0..count)
        .map(|_| {
            let all = bins.iter().enumerate();
            let (bin, _) = all.max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
            bins[bin.saturating_sub(REACH)..=bin + REACH].fill(0.0);
            bin
        })
        .collect();
    loudest.sort_unstable();
    loudest
}

#[test]
fn each_copy_of_unison_is_raised_from_its_own_pitch() {
    const LEN: usize = 1 << 18;
    for voices in [2, 4, 8] {
        let mut patch = raised(Shape::Sine, 0.5);
        patch.ops[OP_B].ratio = 3.0;
        patch.global.unison.voices = voices;
        patch.global.unison.detune = 100.0;
        let own = loudest_bins(&note(&patch, SR, 69, LEN), voices.into());
        patch.ops[OP_B].on = false;
        let alone = loudest_bins(&note(&patch, SR, 69, LEN), voices.into());
        for (own, alone) in own.into_iter().zip(alone) {
            let expected = 1.25 * alone as f64;
            assert!(
                (own as f64 - expected).abs() <= 1.5,
                "{voices}: {own}, not {expected}"
            );
        }
    }
}

/// The table of a saw has only the partials that have room where its frequency is raised furthest. It is
/// so for the sounds of asd.4op 0.1.0 too, which may get this kind.
#[test]
fn a_saw_that_is_raised_folds_nothing() {
    const LEN: usize = 1 << 15;
    for rules in [Rules::FIRST, Rules::NEWEST] {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for (k, bin) in [(2.0, 151), (6.0, 151), (6.0, 401), (16.0, 75)] {
                let mut patch = raised(Shape::Sine, k);
                patch.rules = rules;
                let hz = bin as f64 * f64::from(rate) / LEN as f64;
                patch.ops[OP_A].wave.shape = Shape::Saw;
                fix(&mut patch.ops[OP_A], hz);
                fix(&mut patch.ops[OP_B], hz);
                let sound = note(&patch, rate, 60, 2 * LEN);
                let off = loudest_off(&sound[LEN..], bin, rate);
                // The more partials come and go in a cycle, the less clean it is.
                let limit = if bin == 401 { -60.0 } else { -80.0 };
                assert!(off < limit, "k {k}, bin {bin} at {rate}: {off}");
            }
        }
    }
}

/// It costs nothing and changes nothing where no operator uses it.
#[test]
fn a_kind_that_nothing_is_heard_of_leaves_every_sample() {
    let mut patch = raised(Shape::Saw, 5.0);
    patch.ops[OP_B].fm = FmKind::Phase;
    patch.ops[OP_C].level = 0.3;
    patch.ops[OP_A].wave.shape = Shape::Saw;
    let before = note(&patch, SR, 50, 9600);
    // A modulates nothing.
    patch.ops[OP_A].fm = FmKind::Up;
    assert_eq!(note(&patch, SR, 50, 9600), before);
    // Neither does an operator that is off.
    patch.ops[OP_C].on = false;
    let without = note(&patch, SR, 50, 9600);
    assert_ne!(without, before);
    patch.ops[OP_C].fm = FmKind::Up;
    assert_eq!(note(&patch, SR, 50, 9600), without);
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    let mut patch = raised(Shape::Triangle, 5.0);
    patch.ops[OP_C].level = 0.1;
    let whole = note(&patch, SR, 57, 4800);
    for size in [1, 7, 64, 1000] {
        let mut engine = engine(&patch, SR);
        engine.note_on(57, 1.0);
        let mut sound = vec![0.0; 4800];
        for block in sound.chunks_mut(size) {
            engine.render(block);
        }
        assert!(furthest(&sound, &whole) < 1e-4, "{size}");
    }
}

/// Neither another kind under a note, nor a copy from Spread, nor an operator switched off.
#[test]
fn a_change_under_a_note_does_not_click() {
    let up = raised(Shape::Sine, 2.0);
    let mut phase = up;
    phase.ops[OP_B].fm = FmKind::Phase;
    let mut off = up;
    off.ops[OP_B].on = false;
    let mut spread = up;
    spread.global.spread = 0.5;
    let steepest = |patch: &Patch| largest_step(&note(patch, SR, 45, 9600));
    for (name, before, after) in [
        ("to phase", up, phase),
        ("to up", phase, up),
        ("off", up, off),
        ("on", off, up),
        ("spread", up, spread),
    ] {
        let limit = 1.5 * steepest(&before).max(steepest(&after));
        for wait in 4800..4830 {
            let mut engine = engine(&before, SR);
            engine.note_on(45, 1.0);
            let mut sound = render(&mut engine, wait);
            engine.set_patch(&after);
            sound.extend(render(&mut engine, 2400));
            let step = largest_step(&sound);
            assert!(step <= limit, "{name} after {wait}: {step}, not {limit}");
        }
    }
}

/// With sync the sound has the pitch of the leader, and no jump that sync does not make already.
#[test]
fn a_restarted_operator_can_be_raised() {
    let mut patch = raised(Shape::Sine, 3.25);
    patch.ops[OP_A].ratio = 1.4;
    patch.ops[OP_A].sync = Some(OP_C);
    const LEN: usize = 1 << 15;
    let bin = 151;
    let hz = f64::from(bin as u32) * f64::from(SR) / LEN as f64;
    fix(&mut patch.ops[OP_A], 1.4 * hz);
    fix(&mut patch.ops[OP_B], hz);
    fix(&mut patch.ops[OP_C], hz);
    let sound = note(&patch, SR, 60, 2 * LEN);
    let mut without = patch;
    without.ops[OP_B].on = false;
    assert!(furthest(&sound, &note(&without, SR, 60, 2 * LEN)) > 0.5);
    let off = loudest_off(&sound[LEN..], bin, SR);
    assert!(off < -60.0, "{off}");
    // A jump through the whole height, as the low-pass of a restart rounds it.
    assert!(largest_step(&sound) < 1.0, "{}", largest_step(&sound));
}

#[test]
fn nothing_goes_out_of_bounds_at_the_extremes() {
    let full: Levels = [1.0; asd4op_engine::wave::MAX_PARTIALS];
    let shapes = [Shape::Sine, Shape::Square, Shape::Noise, Shape::Drawn];
    for rate in [44_100.0, 192_000.0] {
        for shape in shapes {
            for (hz, own) in [(0.1, 20_000.0), (20_000.0, 0.1), (20_000.0, 20_000.0)] {
                for sync in [None, Some(OP_B), Some(OP_D)] {
                    for voices in [1, 8] {
                        let mut patch = raised(shape, DEPTH);
                        // All into A, and once more in a chain.
                        patch.algorithm = if voices == 1 { 1 } else { 4 };
                        for op in &mut patch.ops {
                            op.level = 1.0;
                            op.feedback = 1.0;
                            op.fm = FmKind::Up;
                            op.wave.shape = shape;
                            fix(op, own);
                        }
                        fix(&mut patch.ops[OP_A], hz);
                        patch.ops[OP_A].sync = sync;
                        patch.ops[OP_B].sync = Some(OP_C);
                        patch.global.unison.voices = voices;
                        let mut engine = engine(&patch, rate);
                        for x in 0..NUM_OPS {
                            engine.drawn_waves().set_levels(x, &full);
                        }
                        engine.set_source(Some(|_, offsets| offsets.add(Target::FmDepth, 1.0)));
                        engine.note_on(127, 1.0);
                        let sound = render(&mut engine, 2400);
                        let name = format!("{shape:?} {hz} {own} {sync:?} {voices} {rate}");
                        assert!(sound.iter().all(|s| s.is_finite()), "{name}");
                        // 64 partials in one drawn wave, or eight copies of a note.
                        assert!(peak(&sound) < 64.0, "{name}: {}", peak(&sound));
                    }
                }
            }
        }
    }
}

#[test]
fn the_parameters_never_change() {
    let with = |id: usize, value: f64| {
        patch_of(|other| {
            if other == id {
                value
            } else {
                param(other).default
            }
        })
    };
    assert_eq!(LAST_FM_KIND, 7.0);
    for (x, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
        let id = OP_FM[x];
        let def = param(id);
        assert_eq!(id, 70 + x);
        assert_eq!(def.name, format!("{letter} FM"));
        assert_eq!(def.module, format!("Operator {letter}"));
        // An old sound, which lacks it, has the kind there was.
        assert_eq!((def.min, def.max, def.default), (0.0, 7.0, 0.0));
        assert_eq!((def.kind, def.in_new_sound()), (Kind::Fm, 0.0));
        assert!(def.kind.is_stepped());
        assert_eq!(with(id, 0.0).ops[x].fm, FmKind::Phase);
        assert_eq!(with(id, 1.0).ops[x].fm, FmKind::Up);
        // A kind of a later version.
        for number in 2..=7 {
            assert_eq!(with(id, number.into()), with(id, 0.0));
        }
        // No algorithm has A modulate another one.
        let all: &[f64] = if x == OP_A { &[0.0] } else { &[0.0, 1.0] };
        assert_eq!(choices(id), Some(all));
    }
    for (number, name) in [
        (0.0, "phase"),
        (1.0, "up"),
        (2.0, "phase (2)"),
        (7.0, "phase (7)"),
    ] {
        assert_eq!(format_value(Kind::Fm, number), name);
        assert_eq!(parse_value(Kind::Fm, name), Some(number));
    }
    assert_eq!(parse_value(Kind::Fm, " Up "), Some(1.0));
    assert_eq!(parse_value(Kind::Fm, "down"), None);
    assert_eq!(choices(OP_BASE[0]), None);
}

/// A level that follows the notes is the amount of this kind too.
#[test]
fn velocity_and_key_move_the_amount() {
    let mut patch = raised(Shape::Sine, 4.0);
    // An octave down there is a quarter of it, 12 dB less.
    patch.ops[OP_B].level_by_key = 1.0;
    assert_eq!(param(OP_LEVEL_BY_KEY[OP_B]).name, "B Level by Key");
    fix(&mut patch.ops[OP_A], 200.0);
    fix(&mut patch.ops[OP_B], 50.0);
    let sound = note(&patch, SR, 48, SR as usize);
    let up = sound
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0);
    let quarter = 10f64.powf(-12.0 / 20.0);
    let expected = 200.0 * (1.0 + 2.0 * quarter);
    assert!((up.count() as f64 - expected).abs() <= 2.0);
}
