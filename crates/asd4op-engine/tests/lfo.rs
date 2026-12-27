//! The LFO: its rate, by itself and with the song, its shapes, and what it moves.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    Engine, FilterPatch, Lfo, LfoRate, LfoShape, Matrix, MatrixSource, Moment, Offsets, Patch,
    Route, Rules, Target, Transport, Unison, key_to_hz,
};
use std::cell::Cell;
use std::f32::consts::FRAC_1_SQRT_2;
use std::f64::consts::TAU;

const SR: f32 = 48_000.0;
/// One cycle of the tone in [`tone`]. Its first sample is the crest.
const CYCLE: usize = 48;
const CYCLES_PER_SECOND: f64 = 1000.0;

fn open() -> EnvParams {
    EnvParams {
        attack_s: 0.0,
        decay_s: 0.0,
        sustain: 1.0,
        release_s: 0.05,
    }
}

/// Operator A alone, on a frequency whose crests fall on samples, half as loud as it gets. So
/// [`crests`] is the volume at any time.
fn tone(lfo: Lfo) -> Patch {
    let mut patch = Patch {
        gain: 0.5,
        // So that an amount to the volume is added to it.
        rules: Rules::FIRST,
        lfo,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = open();
    }
    let a = &mut patch.ops[0];
    a.level = 1.0;
    a.fixed = true;
    a.fixed_hz = 1000.0;
    a.phase = 90.0;
    patch
}

/// The same with an ordinary low note, whose own steps are small.
fn low_note(lfo: Lfo) -> Patch {
    let mut patch = tone(lfo);
    patch.ops[0].fixed = false;
    patch
}
const LOW_KEY: u8 = 24;

/// Moves the volume between 0.1 and 0.9.
fn on_volume(shape: LfoShape, rate: LfoRate) -> Lfo {
    Lfo {
        shape,
        rate,
        amount: 0.4,
        target: Target::Volume,
        ..Lfo::default()
    }
}

fn free(hz: f32) -> LfoRate {
    LfoRate::Free { hz }
}

const EVERY_BEAT: LfoRate = LfoRate::Synced { beats: 1.0 };

fn engine(patch: &Patch) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, length: usize) -> Vec<f32> {
    let mut out = vec![0.0; length];
    engine.render(&mut out);
    out
}

fn note(patch: &Patch, length: usize) -> Vec<f32> {
    let mut engine = engine(patch);
    engine.note_on(69, 1.0);
    render(&mut engine, length)
}

fn crests(sound: &[f32]) -> Vec<f64> {
    let crests = sound.iter().step_by(CYCLE);
    crests.map(|crest| f64::from(*crest)).collect()
}

fn largest_step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

/// The rate of a movement around 0.5, from its first to its last upward crossing.
fn rate(crests: &[f64]) -> f64 {
    let crossings: Vec<f64> = (1..crests.len())
        .filter(|&n| crests[n - 1] <= 0.5 && crests[n] > 0.5)
        .map(|n| n as f64 - (crests[n] - 0.5) / (crests[n] - crests[n - 1]))
        .collect();
    let way = crossings[crossings.len() - 1] - crossings[0];
    (crossings.len() - 1) as f64 * CYCLES_PER_SECOND / way
}

#[track_caller]
fn assert_close(actual: f64, expected: f64, tolerance: f64, place: impl std::fmt::Debug) {
    let off = (actual - expected).abs();
    assert!(
        off <= tolerance,
        "{actual}, not {expected}, at {place:?} (off by {off})"
    );
}

#[test]
fn a_sine_on_the_volume_moves_it_at_the_set_rate() {
    for hz in [0.1, 0.5, 1.0, 3.3, 20.0] {
        let lfo = on_volume(LfoShape::Sine, free(hz));
        let seconds = if hz < 1.0 { 25.0 } else { 4.0 };
        let crests = crests(&note(&tone(lfo), (seconds * SR) as usize));
        let measured = rate(&crests);
        let share = measured / f64::from(hz);
        assert!((share - 1.0).abs() < 0.01, "{measured} Hz, not {hz}");
        let highest = crests.iter().fold(0.0f64, |m, c| m.max(*c));
        let lowest = crests.iter().fold(1.0f64, |m, c| m.min(*c));
        assert_close(highest, 0.9, 0.005, hz);
        assert_close(lowest, 0.1, 0.005, hz);
    }
}

#[test]
fn the_numbers_of_shapes_in_projects_never_change() {
    let shapes = [
        (0, LfoShape::Sine, "sine"),
        (1, LfoShape::Triangle, "triangle"),
        (2, LfoShape::Square, "square"),
        (3, LfoShape::Saw, "saw"),
    ];
    assert_eq!(shapes.len(), LfoShape::ALL.len());
    for (number, shape, name) in shapes {
        assert_eq!(LfoShape::from_number(number), shape);
        assert_eq!((shape.number(), shape.name()), (number, name));
    }
}

#[test]
fn shapes_are_what_they_are_called() {
    for (shape, eighths) in [
        (
            LfoShape::Sine,
            [
                0.0,
                FRAC_1_SQRT_2,
                1.0,
                FRAC_1_SQRT_2,
                0.0,
                -FRAC_1_SQRT_2,
                -1.0,
                -FRAC_1_SQRT_2,
            ],
        ),
        (
            LfoShape::Triangle,
            [-1.0, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0, -0.5],
        ),
        (
            LfoShape::Square,
            [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0],
        ),
        (
            LfoShape::Saw,
            [1.0, 0.75, 0.5, 0.25, 0.0, -0.25, -0.5, -0.75],
        ),
    ] {
        for (eighth, expected) in eighths.into_iter().enumerate() {
            for cycle in [-3.0, 0.0, 1000.0] {
                let value = shape.at(cycle + eighth as f64 / 8.0);
                assert!(
                    (value - expected).abs() < 1e-3,
                    "{shape:?} {eighth}: {value}"
                );
            }
        }
    }
}

#[test]
fn the_volume_follows_every_shape_from_the_start_of_the_note() {
    for shape in LfoShape::ALL {
        for degrees in [0.0, 45.0, 90.0, 270.0] {
            // Below 0 it is upside down.
            for amount in [0.4, -0.4] {
                let lfo = Lfo {
                    phase: degrees,
                    amount,
                    ..on_volume(shape, free(2.0))
                };
                let crests = crests(&note(&tone(lfo), 48_000));
                let start = f64::from(degrees) / 360.0;
                let cycles = |crest: usize| start + 2.0 * crest as f64 / CYCLES_PER_SECOND;
                for (n, crest) in crests.iter().enumerate() {
                    let expected = |n| 0.5 + f64::from(amount * shape.at(cycles(n)));
                    // A jump takes about 2 ms, so 3 crests later the sound has arrived.
                    let jumped = (n.saturating_sub(3)..n)
                        .any(|before| (expected(before) - expected(n)).abs() > 0.1);
                    if !jumped {
                        assert_close(*crest, expected(n), 0.01, (shape, degrees, amount, n));
                    }
                }
            }
        }
    }
}

#[test]
fn every_note_has_an_lfo_of_its_own() {
    let mut engine = engine(&tone(on_volume(LfoShape::Sine, free(1.0))));
    engine.note_on(60, 1.0);
    render(&mut engine, 12_000);
    engine.note_off(60);
    render(&mut engine, 9600);
    assert_eq!(engine.active_voices(), 0);
    engine.note_on(60, 1.0);
    let second = render(&mut engine, 12_000);
    assert_eq!(
        second,
        note(&tone(on_volume(LfoShape::Sine, free(1.0))), 12_000)
    );
}

/// A host that plays a song in blocks and says where it is, while the engine plays one note.
struct Host {
    engine: Engine,
    beats: f64,
    tempo: f64,
    /// Every crest with the position of the song at it.
    heard: Vec<(f64, f64)>,
}

impl Host {
    const BLOCK: usize = 10 * CYCLE;

    fn new(patch: &Patch, beats: f64, tempo: f64) -> Self {
        Self {
            engine: engine(patch),
            beats,
            tempo,
            heard: Vec::new(),
        }
    }

    fn play(&mut self, blocks: usize) {
        for _ in 0..blocks {
            self.engine.set_transport(&Transport {
                tempo: Some(self.tempo),
                tempo_step: 0.0,
                beats: Some(self.beats),
            });
            self.run(1);
        }
    }

    /// Goes on without a word to the engine.
    fn run(&mut self, blocks: usize) {
        for _ in 0..blocks {
            let sound = render(&mut self.engine, Self::BLOCK);
            let beats_per_crest = self.tempo / 60.0 / CYCLES_PER_SECOND;
            for crest in crests(&sound) {
                self.heard.push((self.beats, crest));
                self.beats += beats_per_crest;
            }
        }
    }

    /// The volume was at every moment where a sine in phase with the beat is, and did not jump.
    #[track_caller]
    fn assert_in_phase(&self) {
        for (beats, crest) in &self.heard {
            assert_close(*crest, 0.5 + 0.4 * (TAU * beats).sin(), 0.005, beats);
        }
        self.assert_no_jump();
    }

    #[track_caller]
    fn assert_no_jump(&self) {
        let steepest = 0.4 * TAU * 200.0 / 60.0 / CYCLES_PER_SECOND;
        for pair in self.heard.windows(2) {
            let step = (pair[1].1 - pair[0].1).abs();
            assert!(step < steepest, "{step} at beat {}", pair[1].0);
        }
    }
}

#[test]
fn a_synced_lfo_makes_a_cycle_a_beat_in_phase_with_the_song() {
    let patch = tone(on_volume(LfoShape::Sine, EVERY_BEAT));
    let mut host = Host::new(&patch, -1.3, 145.0);
    host.engine.note_on(60, 1.0);
    host.play(6000); // one minute
    host.assert_in_phase();
    let up = |pair: &&[(f64, f64)]| pair[0].1 <= 0.5 && pair[1].1 > 0.5;
    assert_eq!(host.heard.windows(2).filter(up).count(), 145);
}

#[test]
fn a_note_joins_the_beat_wherever_it_starts() {
    let patch = tone(on_volume(LfoShape::Sine, EVERY_BEAT));
    let mut host = Host::new(&patch, 7.0, 145.0);
    host.play(33);
    host.heard.clear();
    host.engine.note_on(60, 1.0);
    host.play(100);
    host.assert_in_phase();
}

#[test]
fn a_change_of_tempo_is_followed_at_once_without_a_jump() {
    let patch = tone(on_volume(LfoShape::Sine, EVERY_BEAT));
    let mut host = Host::new(&patch, 0.0, 145.0);
    host.engine.note_on(60, 1.0);
    for tempo in [145.0, 60.0, 200.0, 90.5] {
        host.tempo = tempo;
        host.play(137);
    }
    host.assert_in_phase();
}

#[test]
fn a_tempo_that_changes_all_the_time_is_followed_between_blocks() {
    let patch = tone(on_volume(LfoShape::Sine, EVERY_BEAT));
    let mut engine = engine(&patch);
    engine.note_on(60, 1.0);
    // From 60 to 180 in two seconds, told only once.
    engine.set_transport(&Transport {
        tempo: Some(60.0),
        tempo_step: 120.0 / 96_000.0,
        beats: Some(0.0),
    });
    let mut sound = Vec::new();
    for _ in 0..200 {
        sound.extend(render(&mut engine, 480));
    }
    for (n, crest) in crests(&sound).into_iter().enumerate() {
        let seconds = n as f64 / CYCLES_PER_SECOND;
        let beats = seconds + 0.5 * seconds * seconds;
        assert_close(crest, 0.5 + 0.4 * (TAU * beats).sin(), 0.005, seconds);
    }
}

#[test]
fn a_song_that_stops_leaves_the_lfo_running_at_its_tempo() {
    let patch = tone(on_volume(LfoShape::Sine, EVERY_BEAT));
    let mut host = Host::new(&patch, 0.0, 145.0);
    host.engine.note_on(60, 1.0);
    host.play(50);
    host.engine.set_transport(&Transport {
        beats: None,
        ..Transport::default()
    });
    host.run(100);
    // The tempo can still change while the song is stopped.
    host.tempo = 80.0;
    host.engine.set_transport(&Transport {
        tempo: Some(80.0),
        ..Transport::default()
    });
    host.run(100);
    host.assert_in_phase();
}

#[test]
fn without_a_song_the_tempo_is_120() {
    let sound = note(&tone(on_volume(LfoShape::Sine, EVERY_BEAT)), 96_000);
    assert_close(rate(&crests(&sound)), 2.0, 0.005, "2 s");
}

#[test]
fn the_phase_moves_a_synced_lfo_against_the_beat() {
    let lfo = Lfo {
        phase: 90.0,
        ..on_volume(LfoShape::Sine, LfoRate::Synced { beats: 4.0 })
    };
    let mut host = Host::new(&tone(lfo), 1.0, 145.0);
    host.engine.note_on(60, 1.0);
    host.play(100);
    for (beats, crest) in &host.heard {
        let expected = 0.5 + 0.4 * (TAU * (beats / 4.0 + 0.25)).sin();
        assert_close(*crest, expected, 0.005, beats);
    }
}

thread_local! {
    static HELD: Cell<(Target, f32)> = const { Cell::new((Target::None, 0.0)) };
}

/// Moves one target by a fixed offset. What offsets do to the sound is tested in
/// `modulation.rs`.
fn hold(_: &Moment, offsets: &mut Offsets) {
    let (target, offset) = HELD.get();
    offsets.add(target, offset);
}

/// Everything sounds here, so no target can move unheard.
fn everything() -> Patch {
    let mut patch = Patch {
        algorithm: 4,
        gain: 0.5,
        filter: FilterPatch {
            on: true,
            hz: 3000.0,
            resonance: 0.4,
            ..FilterPatch::default()
        },
        ..Patch::default()
    };
    for (op, ratio) in patch.ops.iter_mut().zip([1.0, 2.0, 3.0, 5.0]) {
        op.ratio = ratio;
        op.level = 0.5;
        op.feedback = 0.4;
        op.env = open();
    }
    patch.global.unison = Unison {
        voices: 2,
        detune: 20.0,
        width: 0.5,
        ..Unison::default()
    };
    patch
}

/// The LFO's own, which only other sources can move.
const OWN: [Target; 2] = [Target::LfoRate, Target::LfoAmount];

#[test]
fn it_moves_every_target_that_works_by_its_amount() {
    let mut still_patch = everything();
    for op in &mut still_patch.ops {
        // High enough to go down too.
        op.ratio += 4.0;
    }
    let still = note(&still_patch, 4800);
    for target in Target::working().filter(|t| *t != Target::None && !OWN.contains(t)) {
        for amount in [0.1, 0.4, 1.0, -0.1, -0.4, -1.0] {
            // The upper and the lower half of a square that is slower than the note is long.
            for (degrees, side) in [(0.0, 1.0), (180.0, -1.0)] {
                let mut patch = still_patch;
                patch.lfo = Lfo {
                    shape: LfoShape::Square,
                    rate: free(0.02),
                    phase: degrees,
                    amount,
                    target,
                    ..Lfo::default()
                };
                let moved = note(&patch, 4800);
                let mut held = engine(&still_patch);
                HELD.set((target, side * amount));
                held.set_source(Some(hold));
                held.note_on(69, 1.0);
                assert!(
                    moved == render(&mut held, 4800),
                    "{target:?} {amount} {side}"
                );
                assert!(moved != still, "{target:?} {amount} {side} is not heard");
            }
        }
    }
}

#[test]
fn other_sources_move_its_rate_and_its_amount() {
    let play = |target, offset| {
        let mut engine = engine(&tone(on_volume(LfoShape::Sine, free(1.0))));
        HELD.set((target, offset));
        engine.set_source(Some(hold));
        engine.note_on(69, 1.0);
        crests(&render(&mut engine, 144_000))
    };
    // 100 % is five octaves.
    assert_close(rate(&play(Target::LfoRate, 0.2)), 2.0, 0.01, "an octave up");
    assert_close(
        rate(&play(Target::LfoRate, -0.1)),
        std::f64::consts::FRAC_1_SQRT_2,
        0.01,
        "half down",
    );
    let highest = |crests: Vec<f64>| crests.into_iter().fold(0.0, f64::max);
    let louder = highest(play(Target::LfoAmount, 0.025));
    assert_close(louder, 0.95, 0.005, "more");
    let quieter = highest(play(Target::LfoAmount, -0.1));
    assert_close(quieter, 0.7, 0.005, "less");
    let none = highest(play(Target::LfoAmount, -0.2));
    assert_close(none, 0.5, 0.001, "nothing left");
}

/// The volume while the bend wheel, wherever it is held, moves a target by up to `amount`.
fn bent(lfo: Lfo, target: Target, amount: f32, bend: f32) -> Vec<f64> {
    let mut patch = tone(lfo);
    let mut matrix = Matrix::default();
    matrix.0[MatrixSource::Bend as usize][0] = Route { target, amount };
    patch.matrix = matrix;
    let mut engine = engine(&patch);
    engine.bend(bend);
    engine.note_on(69, 1.0);
    crests(&render(&mut engine, 144_000))
}

#[test]
fn the_matrix_moves_its_rate_up_and_down() {
    let lfo = on_volume(LfoShape::Sine, free(2.0));
    // 100 % is five octaves.
    for (amount, bend, hz) in [
        (0.2, 1.0, 4.0),
        (0.2, -1.0, 1.0),
        (-0.2, 1.0, 1.0),
        (0.4, 0.5, 4.0),
        (1.0, 1.0, 20.0),
        (0.2, 0.0, 2.0),
    ] {
        let measured = rate(&bent(lfo, Target::LfoRate, amount, bend));
        assert_close(measured, hz, 0.01 * hz, (amount, bend));
    }
}

#[test]
fn the_matrix_moves_its_amount_up_and_down() {
    let lfo = on_volume(LfoShape::Sine, free(2.0));
    for (amount, bend, reached) in [
        (0.05, 1.0, 0.5),
        (0.05, -1.0, 0.3),
        (-0.15, 1.0, 0.1),
        (-0.2, 1.0, 0.0),
        (0.1, 0.0, 0.4),
    ] {
        let volumes = bent(lfo, Target::LfoAmount, amount, bend);
        let highest = volumes.iter().fold(0.0f64, |m, v| m.max(*v));
        let lowest = volumes.iter().fold(1.0f64, |m, v| m.min(*v));
        assert_close(highest, 0.5 + reached, 0.005, (amount, bend));
        assert_close(lowest, 0.5 - reached, 0.005, (amount, bend));
    }
}

#[test]
fn the_matrix_moves_its_amount_from_one_end_to_the_other() {
    let saw = |amount| Lfo {
        amount,
        ..on_volume(LfoShape::Saw, free(3.0))
    };
    for (from, by, to) in [(1.0, -1.0, -1.0), (-1.0, 1.0, 1.0), (0.0, -0.5, -1.0)] {
        let mut moved = tone(saw(from));
        moved.matrix.0[MatrixSource::Velocity as usize][0] = Route {
            target: Target::LfoAmount,
            amount: by,
        };
        let expected = note(&tone(saw(to)), 48_000);
        assert!(note(&moved, 48_000) == expected, "{from} by {by}");
    }
}

#[test]
fn it_and_the_matrix_add_up_on_a_common_target() {
    let lfo = on_volume(LfoShape::Sine, free(2.0));
    for (amount, bend) in [(0.1, 1.0), (0.1, -1.0), (0.3, 1.0)] {
        let volumes = bent(lfo, Target::Volume, amount, bend);
        for (n, volume) in volumes.into_iter().enumerate() {
            let wave = 0.4 * (TAU * 2.0 * n as f64 / CYCLES_PER_SECOND).sin();
            // Only the sum is limited.
            let expected = (0.5 + f64::from(amount * bend) + wave).clamp(0.0, 1.0);
            assert_close(volume, expected, 0.01, (amount, bend, n));
        }
    }
}

#[test]
fn a_source_can_raise_the_amount_from_nothing() {
    let lfo = Lfo {
        amount: 0.0,
        ..on_volume(LfoShape::Sine, free(4.0))
    };
    let mut engine = engine(&tone(lfo));
    HELD.set((Target::LfoAmount, 0.2));
    engine.set_source(Some(hold));
    engine.note_on(69, 1.0);
    let sound = crests(&render(&mut engine, 48_000));
    assert_close(rate(&sound), 4.0, 0.04, "1 s");
}

#[test]
fn an_amount_that_leaves_zero_under_a_note_is_followed_through_a_long_block() {
    for amount in [0.4, -0.4] {
        let saw = on_volume(LfoShape::Saw, free(2.0));
        let mut engine = engine(&tone(Lfo { amount: 0.0, ..saw }));
        engine.note_on(69, 1.0);
        render(&mut engine, 4800);
        engine.set_patch(&tone(Lfo { amount, ..saw }));
        let volumes = crests(&render(&mut engine, 14_400));
        for (n, volume) in volumes.into_iter().enumerate().skip(3) {
            let cycles = 2.0 * (0.1 + n as f64 / CYCLES_PER_SECOND);
            let expected = 0.5 + f64::from(amount * LfoShape::Saw.at(cycles));
            assert_close(volume, expected, 0.01, (amount, n));
        }
    }
}

#[test]
fn it_does_not_move_itself() {
    for target in OWN {
        let mut patch = everything();
        patch.lfo.target = target;
        patch.lfo.amount = 1.0;
        assert_eq!(note(&patch, 4800), note(&everything(), 4800), "{target:?}");
    }
}

#[test]
fn it_fades_in_with_each_note() {
    let lfo = Lfo {
        fade_in_s: 0.5,
        ..on_volume(LfoShape::Square, free(0.02))
    };
    let mut engine = engine(&tone(lfo));
    for _ in 0..2 {
        engine.note_on(60, 1.0);
        let crests = crests(&render(&mut engine, 48_000));
        for (n, crest) in crests.into_iter().enumerate() {
            let seconds = n as f64 / CYCLES_PER_SECOND;
            let expected = 0.5 + 0.4 * (seconds / 0.5).min(1.0);
            assert_close(crest, expected, 0.002, seconds);
        }
        engine.note_off(60);
        render(&mut engine, 9600);
        assert_eq!(engine.active_voices(), 0);
    }
}

/// The most a low note may step from sample to sample while the LFO, at 100 %, goes from one end to
/// the other in 2 ms.
fn largest_step_without_a_click() -> f32 {
    let wave = std::f32::consts::TAU * key_to_hz(LOW_KEY) / SR;
    wave + 2.0 / (0.002 * SR) + 1e-3
}

#[test]
fn jumps_of_a_shape_do_not_click() {
    use LfoShape::{Saw, Square};
    for (shape, amount) in [(Square, 1.0), (Square, -1.0), (Saw, 1.0), (Saw, -1.0)] {
        let mut patch = low_note(Lfo {
            amount,
            ..on_volume(shape, free(7.3))
        });
        patch.ops[0].phase = 0.0;
        let mut engine = engine(&patch);
        engine.note_on(LOW_KEY, 1.0);
        let sound = render(&mut engine, 96_000);
        let step = largest_step(&sound);
        assert!(
            step <= largest_step_without_a_click(),
            "{shape:?} {amount}: {step}"
        );
        // It does go from one end to the other.
        let loud = |x: &[f32]| x.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let parts: Vec<f32> = sound.chunks(480).map(loud).collect();
        assert!(parts.iter().any(|part| *part > 0.95), "{shape:?} {amount}");
        assert!(parts.contains(&0.0) || shape == Saw);
    }
}

#[test]
fn nothing_that_is_changed_under_a_note_clicks() {
    let square = Lfo {
        amount: 1.0,
        ..on_volume(LfoShape::Square, free(1.0))
    };
    let below = |lfo: Lfo| Lfo {
        phase: 180.0,
        ..lfo
    };
    let upside_down = |lfo: Lfo| Lfo {
        amount: -lfo.amount,
        ..lfo
    };
    let changes = [
        (
            "on",
            Lfo {
                on: false,
                ..square
            },
            square,
        ),
        (
            "off",
            below(square),
            Lfo {
                on: false,
                ..below(square)
            },
        ),
        (
            "amount",
            Lfo {
                amount: 0.0,
                ..square
            },
            square,
        ),
        ("upside down", square, upside_down(square)),
        ("upright", upside_down(below(square)), below(square)),
        (
            "a saw upside down",
            Lfo {
                shape: LfoShape::Saw,
                ..square
            },
            upside_down(Lfo {
                shape: LfoShape::Saw,
                ..square
            }),
        ),
        ("phase", square, below(square)),
        (
            "shape",
            square,
            Lfo {
                shape: LfoShape::Triangle,
                ..square
            },
        ),
        (
            "target",
            below(square),
            Lfo {
                target: Target::PitchB,
                ..square
            },
        ),
        (
            "no target",
            below(square),
            Lfo {
                target: Target::None,
                ..square
            },
        ),
        (
            "sync",
            Lfo {
                rate: LfoRate::Synced { beats: 0.3 },
                ..square
            },
            square,
        ),
    ];
    for (name, before, after) in changes {
        let mut largest = 0.0f32;
        let mut changed = false;
        for wait in (4800..6400).step_by(50) {
            let mut engine = engine(&low_note(before));
            engine.note_on(LOW_KEY, 1.0);
            let mut sound = render(&mut engine, wait);
            let mut unchanged = sound.clone();
            let mut other = engine_after(&low_note(before), wait);
            engine.set_patch(&low_note(after));
            for _ in 0..20 {
                sound.extend(render(&mut engine, 77));
                unchanged.extend(render(&mut other, 77));
            }
            changed |= sound != unchanged;
            largest = largest.max(largest_step(&sound));
        }
        assert!(changed, "{name} makes no difference");
        assert!(
            largest <= largest_step_without_a_click(),
            "{name}: {largest}"
        );
    }
}

fn engine_after(patch: &Patch, samples: usize) -> Engine {
    let mut engine = engine(patch);
    engine.note_on(LOW_KEY, 1.0);
    render(&mut engine, samples);
    engine
}

#[test]
fn a_new_target_is_taken_hold_of() {
    let mut patch = tone(on_volume(LfoShape::Square, free(0.02)));
    patch.lfo.target = Target::PitchB;
    let mut engine = engine(&patch);
    engine.note_on(60, 1.0);
    render(&mut engine, 480);
    patch.lfo.target = Target::Volume;
    engine.set_patch(&patch);
    let sound = crests(&render(&mut engine, 960));
    assert_close(sound[0], 0.5, 0.001, "at first");
    assert_close(sound[19], 0.9, 0.001, "20 ms later");
}

#[test]
fn a_song_that_jumps_does_not_click() {
    let mut patch = low_note(on_volume(LfoShape::Sine, EVERY_BEAT));
    patch.lfo.amount = 1.0;
    let mut engine = engine(&patch);
    engine.note_on(LOW_KEY, 1.0);
    let mut sound = Vec::new();
    for block in 0..40 {
        // Between the crest and the trough of the LFO, every time.
        engine.set_transport(&Transport {
            tempo: Some(120.0),
            tempo_step: 0.0,
            beats: Some(if block % 2 == 0 { 0.25 } else { 0.75 }),
        });
        sound.extend(render(&mut engine, 500));
    }
    let step = largest_step(&sound);
    assert!(step <= largest_step_without_a_click(), "{step}");
}

#[test]
fn a_key_pressed_again_starts_the_lfo_again_without_a_click() {
    let mut patch = low_note(on_volume(LfoShape::Saw, free(1.0)));
    patch.lfo.amount = 1.0;
    let mut engine = engine(&patch);
    engine.note_on(LOW_KEY, 1.0);
    let mut sound = render(&mut engine, 40_000);
    engine.note_on(LOW_KEY, 1.0);
    let again = render(&mut engine, 4800);
    let peak = again[480..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.95, "{peak}");
    sound.extend(again);
    let step = largest_step(&sound);
    assert!(step <= largest_step_without_a_click(), "{step}");
}

#[test]
fn an_lfo_that_moves_nothing_changes_no_sample() {
    let expected = note(&everything(), 9600);
    let moving = Lfo {
        amount: 1.0,
        fade_in_s: 0.1,
        ..Lfo::default()
    };
    for lfo in [
        Lfo {
            on: false,
            ..moving
        },
        Lfo {
            amount: 0.0,
            ..moving
        },
        Lfo {
            target: Target::None,
            ..moving
        },
    ] {
        let mut patch = everything();
        patch.lfo = lfo;
        assert!(note(&patch, 9600) == expected, "{lfo:?}");
    }
}

#[test]
fn the_size_of_blocks_does_not_change_it() {
    for rate in [free(3.0), EVERY_BEAT] {
        let patch = tone(on_volume(LfoShape::Sine, rate));
        let whole = crests(&note(&patch, 48_000));
        for size in [1, 16, 100, 1000] {
            let mut engine = engine(&patch);
            engine.note_on(69, 1.0);
            let sound: Vec<f32> = (0..48_000 / size)
                .flat_map(|_| render(&mut engine, size))
                .collect();
            for (n, (a, b)) in crests(&sound).into_iter().zip(&whole).enumerate() {
                assert_close(a, *b, 0.001, (size, n));
            }
        }
    }
}

#[test]
fn no_song_can_break_the_sound() {
    let odd = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1e300,
        0.0,
        1e300,
    ];
    for rate in [8_000.0, 48_000.0, 192_000.0] {
        for value in odd {
            for step in odd {
                let mut patch = everything();
                patch.lfo = Lfo {
                    amount: 1.0,
                    rate: LfoRate::Synced { beats: 0.125 },
                    ..Lfo::default()
                };
                let mut engine = Engine::new(rate);
                engine.set_patch(&patch);
                engine.note_on(60, 1.0);
                engine.set_transport(&Transport {
                    tempo: Some(value),
                    tempo_step: step,
                    beats: Some(value),
                });
                let sound = render(&mut engine, 4096);
                assert!(sound.iter().all(|s| s.is_finite()), "{value} {step}");
            }
        }
    }
}
