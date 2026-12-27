//! What a note takes over from the one before it: its velocity counts from its first sample on, what still
//! sounds does not click, and a note that nobody has heard yet is not heard at all.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{Engine, FilterPatch, Patch, Rules, VoiceMode};

const MODES: [VoiceMode; 3] = [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato];
const RATES: [f32; 2] = [44_100.0, 96_000.0];
const HARD: f32 = 1.0;
const SOFT: f32 = 0.3;

fn env(attack_s: f32, decay_s: f32, sustain: f32) -> EnvParams {
    EnvParams {
        attack_s,
        decay_s,
        sustain,
        release_s: 0.05,
    }
}

/// Operator A alone.
fn sine(mode: VoiceMode, env: EnvParams) -> Patch {
    let mut patch = Patch {
        gain: 0.5,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = env;
    }
    patch.ops[0].level = 1.0;
    patch.playing.mode = mode;
    patch
}

/// A short hit, over long before the next one comes but not yet silent.
fn hit(mode: VoiceMode) -> Patch {
    sine(mode, env(0.0, 0.15, 0.0))
}

/// What makes a sound another one.
type Set = fn(&mut Patch);

/// The ways that the velocity makes a note softer: by the volume, before or after a saturation, and by the
/// level.
fn softer_by() -> [(&'static str, Set); 3] {
    [
        ("volume", |_| {}),
        ("volume after saturation", |patch| {
            patch.filter.saturation = 0.35;
        }),
        ("level", |patch| {
            patch.global.volume_by_velocity = 0.0;
            patch.ops[0].level_by_velocity = 0.4;
        }),
    ]
}

/// A filter that rings loudly with what it was fed, of every kind there is.
fn ringing() -> [(&'static str, FilterPatch); 3] {
    let filter = FilterPatch {
        on: true,
        hz: 330.0,
        resonance: 1.0,
        ..FilterPatch::default()
    };
    [
        ("plain", filter),
        (
            "saturated",
            FilterPatch {
                saturation: 0.3,
                ..filter
            },
        ),
        (
            "ladder",
            FilterPatch {
                ladder: 4,
                ..filter
            },
        ),
    ]
}

fn engine(patch: &Patch, rate: f32) -> Engine {
    let mut engine = Engine::new(rate);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut sound = vec![0.0; samples];
    for block in sound.chunks_mut(100) {
        engine.render(block);
    }
    sound
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, s| most.max(s.abs()))
}

fn db(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

fn sharpest(sound: &[f32]) -> f32 {
    let bends = sound.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs());
    bends.fold(0.0, f32::max)
}

/// How high the first 3 ms of a note are, after one of another velocity, or from silence.
fn front(patch: &Patch, rate: f32, before: Option<f32>, velocity: f32) -> f32 {
    const KEY: u8 = 96;
    let mut engine = engine(patch, rate);
    if let Some(before) = before {
        engine.note_on(KEY, before);
    }
    render(&mut engine, (0.125 * rate) as usize);
    // Touching notes in the solo modes, and the same key once more in poly.
    if patch.playing.mode != VoiceMode::Poly {
        engine.note_off(KEY);
    }
    engine.note_on(KEY, velocity);
    peak(&render(&mut engine, (0.003 * rate) as usize))
}

#[test]
fn a_note_is_as_loud_from_its_first_sample_as_it_is_played() {
    for mode in MODES {
        for rate in RATES {
            for copies in [1, 3] {
                for (what, set) in softer_by() {
                    let mut patch = hit(mode);
                    patch.global.unison.voices = copies;
                    patch.global.unison.fixed_start = true;
                    set(&mut patch);
                    // Beside a note after one of its own velocity, with what is left of that.
                    for (before, velocity) in [(HARD, SOFT), (SOFT, HARD)] {
                        let expected = front(&patch, rate, Some(velocity), velocity);
                        let by = db(front(&patch, rate, Some(before), velocity) / expected);
                        let what = format!("{mode:?}, {rate}, {copies}, {what}, {before}: {by}");
                        assert!(by.abs() < 1.0, "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_soft_hit_after_a_hard_one_is_as_from_silence() {
    for (what, set) in softer_by() {
        let mut patch = hit(VoiceMode::Mono);
        set(&mut patch);
        let by = |rules: Rules| {
            let mut patch = patch;
            patch.rules = rules;
            let expected = front(&patch, 44_100.0, None, SOFT);
            db(front(&patch, 44_100.0, Some(HARD), SOFT) / expected)
        };
        assert!(by(Rules::NEWEST).abs() < 1.0, "{what}");
        // Sounds from before keep what they had.
        if what != "volume" {
            assert!(by(Rules::FIRST) > 6.0, "{what}");
        }
    }
}

/// How a sounding voice gets to another velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// The key once more, which was let go just before in legato: there a held one would go on.
    Again,
    /// Back to an older key that is still held.
    Back,
}

/// A note at one velocity that sounds steadily, and from the second value on, which is in samples, at
/// another one.
fn join(
    patch: &Patch,
    rate: f32,
    way: Way,
    wait: usize,
    velocities: [f32; 2],
) -> (Vec<f32>, usize) {
    let [before, after] = velocities;
    let mut engine = engine(patch, rate);
    if way == Way::Back {
        engine.note_on(45, after);
        render(&mut engine, 1000);
        engine.note_on(47, before);
    } else {
        engine.note_on(45, before);
    }
    let at = (0.3 * rate) as usize + wait;
    let mut sound = render(&mut engine, at);
    match way {
        Way::Back => engine.note_off(47),
        Way::Again => {
            if patch.playing.mode == VoiceMode::Legato {
                engine.note_off(45);
            }
            engine.note_on(45, after);
        }
    }
    sound.extend(render(&mut engine, (0.1 * rate) as usize));
    (sound, at)
}

fn assert_no_click(patch: &Patch, rate: f32, way: Way, what: &str) {
    // Anywhere in the wave.
    for wait in (0..5).map(|n| n * (rate / 700.0) as usize) {
        for velocities in [[HARD, SOFT], [SOFT, HARD]] {
            let (sound, at) = join(patch, rate, way, wait, velocities);
            let ms = (0.001 * rate) as usize;
            let steady = sharpest(&sound[at - 100 * ms..at - ms]);
            let steady = steady.max(sharpest(&sound[at + 50 * ms..]));
            let join = &sound[at - ms..at + 20 * ms];
            // The volume goes from one to the other in 5 ms.
            let most = 1.3 * steady + 1.2 * peak(join) / (0.005 * rate);
            let sharp = sharpest(join);
            let what = format!("{what}, {way:?}, {rate}, {velocities:?}: {sharp}, not {most}");
            assert!(sharp < most, "{what}");
            // It would find a volume that jumps.
            assert!((HARD - SOFT) * peak(&sound) > 2.0 * most, "{what}");
        }
    }
}

/// A sound with a slow attack that is held: a note that starts its envelopes again adds nothing at once that
/// could hide a click.
#[test]
fn what_still_sounds_does_not_click() {
    for mode in MODES {
        let held = sine(mode, env(0.05, 0.0, 1.0));
        let ways = match mode {
            VoiceMode::Mono => &[Way::Again, Way::Back][..],
            _ => &[Way::Again],
        };
        for rate in RATES {
            for way in ways {
                for (what, set) in softer_by() {
                    for copies in [1, 3] {
                        let mut patch = held;
                        patch.global.unison.voices = copies;
                        patch.global.unison.fixed_start = true;
                        set(&mut patch);
                        assert_no_click(&patch, rate, *way, &format!("{mode:?}, {what}"));
                    }
                }
                for (what, filter) in ringing() {
                    let mut patch = Patch { filter, ..held };
                    patch.ops[0].level = 0.3;
                    assert_no_click(&patch, rate, *way, &format!("{mode:?}, {what}"));
                }
            }
        }
    }
}

/// The filter rings on when the operators are long silent, and there the new note has its start.
#[test]
fn a_filter_that_rings_does_not_click_under_a_new_hit() {
    for (what, filter) in ringing() {
        for velocities in [[HARD, SOFT], [SOFT, HARD]] {
            let mut patch = Patch {
                filter,
                ..sine(VoiceMode::Mono, env(0.0, 0.0, 1.0))
            };
            // Nothing of the new note is heard, only what rings.
            patch.ops[0].fixed = true;
            patch.ops[0].fixed_hz = 1.0;
            let (sound, at) = join(&patch, 44_100.0, Way::Again, 13, velocities);
            let most = 1.3
                * sharpest(&sound[at - 4000..at - 10]).max(sharpest(&sound[at + 1000..]))
                // A hit has its volume a millisecond later at the latest.
                + 1.2 * peak(&sound[at - 100..]) / (0.001 * 44_100.0);
            let sharp = sharpest(&sound[at - 10..at + 1000]);
            assert!(sharp < most, "{what}, {velocities:?}: {sharp}, not {most}");
        }
    }
}

/// So many keys at the same sample, and then what is heard.
fn chord(patch: &Patch, keys: &[u8]) -> Vec<f32> {
    let mut engine = engine(patch, 44_100.0);
    for key in keys {
        engine.note_on(*key, HARD);
    }
    render(&mut engine, 4410)
}

#[test]
fn a_note_that_gives_way_before_its_first_sample_is_not_heard() {
    for voices in [1, 2, 4] {
        let mut patch = hit(VoiceMode::Poly);
        patch.global.voices = voices;
        let keys = [36, 40, 43, 45, 48, 52];
        let left = &keys[keys.len() - usize::from(voices)..];
        let apart = |patch: &Patch| {
            let (all, left) = (chord(patch, &keys), chord(patch, left));
            let apart = all.iter().zip(&left).map(|(a, b)| (a - b).abs());
            apart.fold(0.0, f32::max)
        };
        // But for the order in which the voices are added up.
        assert!(apart(&patch) < 1e-6, "{voices}");
        // Sounds from before keep them.
        patch.rules = Rules::FIRST;
        assert!(apart(&patch) > 0.1, "{voices}");
    }
}

#[test]
fn a_note_that_was_heard_fades_out_when_it_gives_way() {
    let mut patch = sine(VoiceMode::Poly, env(0.02, 0.0, 1.0));
    patch.global.voices = 1;
    // One sample is enough.
    for heard in [1, 2205] {
        let mut engine = engine(&patch, 44_100.0);
        engine.note_on(45, HARD);
        let before = render(&mut engine, heard);
        engine.note_on(52, HARD);
        assert_eq!(engine.active_voices(), 2, "{heard}");
        let after = render(&mut engine, 441);
        assert_eq!(engine.active_voices(), 1, "{heard}");
        let step = (after[0] - before[heard - 1]).abs();
        assert!(step < 0.02, "{heard}: {step}");
    }
}

/// Without another velocity there is nothing to fade, and one voice stays one.
#[test]
fn the_same_velocity_needs_no_second_voice() {
    let patch = hit(VoiceMode::Mono);
    for (velocity, voices) in [(HARD, 1), (SOFT, 2)] {
        let mut engine = engine(&patch, 44_100.0);
        engine.note_on(45, HARD);
        render(&mut engine, 1000);
        engine.note_on(52, velocity);
        assert_eq!(engine.active_voices(), voices);
        // And not for long.
        render(&mut engine, 300);
        assert_eq!(engine.active_voices(), 1);
    }
}

/// What goes on from a softer note is held back in step with the new one, wherever the pitch goes.
#[test]
fn a_hard_note_over_a_soft_one_never_gets_louder_than_it_is() {
    for (what, filter) in ringing() {
        for on in [false, true] {
            let mut patch = sine(VoiceMode::Mono, env(0.0, 0.0, 1.0));
            patch.filter = FilterPatch { on, ..filter };
            // High enough to let both keys through alike.
            (patch.filter.hz, patch.filter.resonance) = (8_000.0, 0.0);
            for wait in 0..20 {
                let mut engine = engine(&patch, 44_100.0);
                engine.note_on(36, SOFT);
                render(&mut engine, 4410 + 31 * wait);
                engine.note_on(67, HARD);
                let first = peak(&render(&mut engine, 441));
                // The same with a hard note before it.
                let mut engine = self::engine(&patch, 44_100.0);
                engine.note_on(36, HARD);
                render(&mut engine, 4410 + 31 * wait);
                engine.note_on(67, HARD);
                let expected = peak(&render(&mut engine, 4410));
                let what = format!("{what}, {on}, {wait}: {first}, not {expected}");
                assert!(first < 1.02 * expected, "{what}");
            }
        }
    }
}

/// A key that is played over a held one in legato starts nothing, and changes only the pitch.
#[test]
fn a_tied_note_in_legato_keeps_the_velocity_of_the_first() {
    let patch = sine(VoiceMode::Legato, env(0.01, 0.1, 0.5));
    let play = |second: f32| {
        let mut engine = engine(&patch, 44_100.0);
        engine.note_on(45, HARD);
        render(&mut engine, 4410);
        engine.note_on(52, second);
        let sound = render(&mut engine, 4410);
        engine.note_off(52);
        [sound, render(&mut engine, 4410)].concat()
    };
    assert_eq!(play(SOFT), play(HARD));
}
