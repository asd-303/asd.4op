//! When the stages of envelopes end, by the newest rules: never late, never early, and always, however
//! far they go and however an envelope goes on.

use super::*;
use crate::pitch_envelope::PitchLevel;

/// Operators go on sample by sample, the filter and a pitch envelope that is not staged some samples at a
/// time, and one that is staged in pieces of samples.
#[derive(Clone, Copy, Debug)]
enum GoOn {
    Next,
    Advance(usize),
    Trace(usize),
}

const ALL: [GoOn; 5] = [
    GoOn::Next,
    GoOn::Advance(1),
    GoOn::Advance(16),
    GoOn::Trace(16),
    GoOn::Trace(5),
];
const RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

impl GoOn {
    fn samples(self) -> usize {
        match self {
            GoOn::Next => 1,
            GoOn::Advance(samples) | GoOn::Trace(samples) => samples,
        }
    }

    /// As voices have it: a stage that is traced may take less than a sample.
    fn shortest(self) -> f32 {
        if let GoOn::Trace(_) = self { 0.0 } else { 1.0 }
    }

    fn go<L: Level>(self, env: &mut Env<L>, r: &EnvRates<L>) {
        match self {
            GoOn::Next => {
                env.next(r);
            }
            GoOn::Advance(samples) => env.advance(r, samples),
            GoOn::Trace(samples) => env.trace(r, samples, |at, time, _| {
                assert!(at >= 0.0 && time >= 0.0 && at + time <= samples as f64);
            }),
        }
    }

    /// How many samples it takes, to the end of the piece in which that is, until something is so.
    fn until<L: Level>(
        self,
        env: &mut Env<L>,
        r: &EnvRates<L>,
        most: usize,
        is_so: impl Fn(&Env<L>) -> bool,
    ) -> Option<usize> {
        let mut gone = 0;
        while !is_so(env) {
            if gone > most {
                return None;
            }
            self.go(env, r);
            gone += self.samples();
        }
        Some(gone)
    }
}

/// Of the attack between two levels, in samples: as many as it should take, and as many as it does.
fn attack<L: Level>(
    [from, to]: [L; 2],
    (seconds, curve): (f32, f32),
    sample_rate: f32,
    how: GoOn,
) -> (f64, Option<usize>) {
    let times = EnvParams {
        attack_s: seconds,
        decay_s: 1.0,
        ..EnvParams::default()
    };
    let shape = EnvShape {
        attack_curve: curve,
        ..EnvShape::default()
    };
    let levels = [from, to, from, from];
    let shortest = how.shortest();
    let rates = EnvRates::between(levels, &times, &shape, sample_rate, 1.0, shortest);
    let rates = rates.by(Rules::NEWEST);
    let mut set = f64::from(seconds * sample_rate);
    if curve == 1.0 {
        let left = f64::from(from.distance(to) / SILENCE);
        set *= (left.ln() / 1000f64.ln()).max(0.0);
    }
    let mut env = Env::default();
    env.gate_on(&rates);
    let most = 2 * set as usize + 100;
    let took = how.until(&mut env, &rates, most, |env| env.stage != Stage::Attack);
    (set, took)
}

#[test]
fn every_stage_takes_its_time_however_far_it_goes() {
    let beside = |semitones: f32| {
        let levels = [96.0, 96.0 - semitones];
        levels.map(PitchLevel::beside_the_note)
    };
    let mut wrong = Vec::new();
    let mut check = |(set, took): (f64, Option<usize>), how: GoOn, what: String| {
        // Rounded up to a whole sample, or one more, and to the end of the piece. A long one also a
        // ten-thousandth of its time.
        let late = took.map_or(f64::INFINITY, |took| took as f64 - set);
        let least = -1.0 - 1e-4 * set;
        let most = 1.0 + how.samples() as f64 + 1e-4 * set;
        if !(least..=most).contains(&late) {
            wrong.push(format!("{what}, {how:?}: {took:?} samples, not {set:.1}"));
        }
    };
    for sample_rate in [44_100.0, 192_000.0] {
        for curve in [-1.0, -0.4, -0.01, 0.0, 0.01, 0.6, 0.99, 1.0] {
            for seconds in [0.0, 1e-6, 1e-4, 0.003, 0.07, 1.1] {
                for how in ALL {
                    let of = (seconds, curve);
                    for way in [1e-7, 1e-5, 2e-4, 0.03, 0.4] {
                        for levels in [[0.6, 0.6 + way], [0.6, 0.6 - way]] {
                            let what = format!("{levels:?}, {seconds} s, {curve}, {sample_rate}");
                            check(attack(levels, of, sample_rate, how), how, what);
                        }
                    }
                    for semitones in [1e-4, 0.02, 7.0, 192.0] {
                        let what = format!("{semitones} st, {seconds} s, {curve}, {sample_rate}");
                        let took = attack(beside(semitones), of, sample_rate, how);
                        check(took, how, what);
                    }
                }
            }
        }
    }
    let count = wrong.len();
    wrong.truncate(40);
    assert!(count == 0, "{count} wrong:\n{}", wrong.join("\n"));
}

/// A level that follows a sustain of 0 gets that small before a key is pressed again.
#[test]
fn a_way_of_the_smallest_numbers_ends() {
    for way in [1e-45, 1e-42, 1e-38, 1e-30, 1e-20] {
        for curve in [-1.0, -0.4, 0.0, 0.6, 1.0] {
            for seconds in [0.0, 1e-6, 0.003] {
                for how in ALL {
                    for levels in [[way, 0.0], [0.0, way]] {
                        let (_, took) = attack(levels, (seconds, curve), 48_000.0, how);
                        assert!(took.is_some(), "{levels:?}, {curve}, {seconds} s, {how:?}");
                    }
                }
            }
        }
    }
}

/// With times by the key, and all times together, a stage can take far longer than its knob says.
#[test]
fn a_stage_of_hours_goes_on() {
    for curve in [-1.0, 0.0, 0.5] {
        for how in ALL {
            let share = |levels: [f32; 2]| {
                let times = EnvParams {
                    attack_s: 1e4,
                    ..EnvParams::default()
                };
                let shape = EnvShape {
                    attack_curve: curve,
                    ..EnvShape::default()
                };
                let levels = [levels[0], levels[1], 0.0, 0.0];
                let shortest = how.shortest();
                let rates = EnvRates::between(levels, &times, &shape, 192_000.0, 1.0, shortest);
                let rates = rates.by(Rules::NEWEST);
                let mut env = Env::default();
                env.gate_on(&rates);
                let samples = 200_000;
                for _ in 0..samples / how.samples() {
                    how.go(&mut env, &rates);
                }
                let time = (samples / how.samples() * how.samples()) as f64 / 1.92e9;
                let nepers = f64::from(curve) * 1000f64.ln();
                let set = if curve == 0.0 {
                    time
                } else {
                    (-nepers * time).exp_m1() / (-nepers).exp_m1()
                };
                let gone = f64::from(env.gone) + f64::from(env.kept_back);
                gone / f64::from(levels[1] - levels[0]) / set
            };
            for levels in [[0.0, 1.0], [0.6, 0.6001], [1.0, 0.999]] {
                let share = share(levels);
                assert!(
                    (share - 1.0).abs() < 1e-3,
                    "{levels:?}, {curve}, {how:?}: {share}"
                );
            }
        }
    }
}

/// The key held for so long, then let go: whether the envelope is over in 20 s.
fn ends(p: &EnvParams, shape: &EnvShape, sample_rate: f32, held: f32, how: GoOn) -> bool {
    let rates = EnvRates::shaped(p, shape, sample_rate, 1.0).by(Rules::NEWEST);
    let mut env = Env::default();
    env.gate_on(&rates);
    for _ in 0..(held * sample_rate) as usize / how.samples() {
        how.go(&mut env, &rates);
    }
    env.gate_off(&rates);
    let most = (20.0 * sample_rate) as usize;
    let is_over = |env: &Env| env.is_finished();
    how.until(&mut env, &rates, most, is_over).is_some()
}

const DECAYS: [f32; 7] = [0.1, 0.3, 0.6, 1.0, 1.5, 2.5, 3.0];

#[test]
fn a_one_shot_ends_and_a_free_loop_starts_again() {
    for sample_rate in RATES {
        for sustain in [0.2, 0.6, 0.9] {
            for decay_s in DECAYS {
                for how in [GoOn::Next, GoOn::Advance(16), GoOn::Trace(16)] {
                    let what = format!("{sample_rate}, {sustain}, {decay_s} s, {how:?}");
                    let times = EnvParams {
                        decay_s,
                        sustain,
                        ..EnvParams::default()
                    };
                    let of = |looping| EnvShape {
                        looping,
                        ..EnvShape::default()
                    };
                    let one_shot = of(Looping::OneShot);
                    assert!(ends(&times, &one_shot, sample_rate, 0.0, how), "{what}");

                    let rates = EnvRates::shaped(&times, &of(Looping::Free), sample_rate, 1.0);
                    let rates = rates.by(Rules::NEWEST);
                    let mut env = Env::default();
                    env.gate_on(&rates);
                    let most = (1.5 * decay_s * sample_rate) as usize + 1000;
                    let decays = |env: &Env| env.stage == Stage::Decay;
                    how.until(&mut env, &rates, most, decays);
                    // It goes up again. An attack may be over within a few samples.
                    let mut last = env.level();
                    let goes_up = (0..most / how.samples()).any(|_| {
                        how.go(&mut env, &rates);
                        env.level() > std::mem::replace(&mut last, env.level())
                    });
                    assert!(goes_up, "{what}: stops");
                }
            }
        }
    }
}

#[test]
fn a_note_let_go_at_any_moment_ends_also_where_the_release_leads_nowhere() {
    let shape = |release_curve: f32, end: f32| EnvShape {
        end,
        release_curve,
        ..EnvShape::default()
    };
    for sustain in [0.5, 0.8, 1.0] {
        for curve in [-1.0, 0.0, 0.5, 1.0] {
            for held in (0..60).map(|n| n as f32 * 0.02) {
                for how in [GoOn::Next, GoOn::Advance(16)] {
                    let times = EnvParams {
                        sustain,
                        ..EnvParams::default()
                    };
                    let ends = ends(&times, &shape(curve, sustain), 48_000.0, held, how);
                    assert!(ends, "{sustain}, {curve}, {held} s, {how:?}");
                }
            }
        }
    }
}

/// The attack from almost at the peak, as of a key pressed again.
#[test]
fn a_late_attack_from_next_to_the_peak_arrives() {
    for sample_rate in RATES {
        for gap in 1..200 {
            let times = EnvParams {
                attack_s: 0.02,
                decay_s: 0.8,
                ..EnvParams::default()
            };
            let shape = EnvShape {
                attack_curve: -1.0,
                decay_curve: -1.0,
                ..EnvShape::default()
            };
            let rates = EnvRates::shaped(&times, &shape, sample_rate, 1.0).by(Rules::NEWEST);
            let mut env = Env::default();
            env.gate_on(&rates);
            let most = (0.03 * sample_rate) as usize;
            let decays = |env: &Env| env.stage == Stage::Decay;
            assert!(GoOn::Next.until(&mut env, &rates, most, decays).is_some());
            for _ in 0..gap {
                env.next(&rates);
            }
            env.gate_on(&rates);
            let took = GoOn::Next.until(&mut env, &rates, most, decays);
            assert!(took.is_some(), "{sample_rate}, {gap} samples");
        }
    }
}

/// A sound may get other rules at any time.
#[test]
fn other_rules_in_the_middle_of_a_stage_make_no_jump() {
    let times = EnvParams {
        attack_s: 0.1,
        decay_s: 0.1,
        sustain: 0.5,
        release_s: 0.1,
    };
    for curve in [-1.0, -0.3, 0.0, 0.7, 1.0] {
        let shape = EnvShape {
            initial: 0.3,
            attack_curve: curve,
            decay_curve: curve,
            ..EnvShape::default()
        };
        let rates = EnvRates::shaped(&times, &shape, 48_000.0, 1.0);
        let [first, newest] = [Rules::FIRST, Rules::NEWEST].map(|rules| rates.by(rules));
        for how in ALL {
            let [mut plain, mut changing] = [Env::default(); 2];
            plain.gate_on(&first);
            changing.gate_on(&first);
            for n in 0..12_000 / how.samples() {
                how.go(&mut plain, &first);
                let is_new = n * how.samples() / 700 % 2 == 1;
                how.go(&mut changing, if is_new { &newest } else { &first });
                let apart = (plain.level() - changing.level()).abs();
                assert!(apart < 2e-3, "{curve}, {how:?}, {n}: {apart}");
            }
        }
    }
}
