//! Makes sounds that use what no saved one does yet. They need not be nice, only heard.

use super::plugin::Plugin;
use super::sounds::{HEARD_FROM, Need, Played, Sound};
use super::table::parts;
use asd4op_clap::params::{ALGORITHM, GAIN, Kind, PARAMS, ParamDef, Params, choices};
use asd4op_engine::wave::{MAX_PARTIALS, sine_levels};
use asd4op_engine::{NUM_OPS, Rules, Target};

/// So many are tried for each that is made, and so often. All of it takes some minutes, but only when
/// something is missing.
const TRIES: u64 = 96;
const ROUNDS: u64 = 60;
/// Louder or quieter ones are no use: they clip, or little is heard of a change.
const PEAKS: std::ops::Range<f32> = 0.1..1.0;
/// As much as one may change when all its values change by the last bit. Systems differ by about as
/// much in their sines, and the sound has to be the same on all.
const MOST_UNSTEADY: f32 = 1e-3;

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    /// 0..1, in steps that a text or an `f32` has no trouble with.
    fn share(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) >> 54) as f64 / 1024.0
    }

    fn between(&mut self, lowest: f64, highest: f64) -> f64 {
        lowest + (highest - lowest) * self.share()
    }

    fn one_of<T: Copy>(&mut self, values: &[T]) -> T {
        values[(self.share() * values.len() as f64) as usize]
    }

    fn chance(&mut self, share: f64) -> bool {
        self.share() < share
    }
}

/// A value for a parameter with which something is heard in a third of a second.
fn value(dice: &mut Dice, def: &ParamDef) -> f64 {
    let is = |part: &str| def.name.contains(part);
    let (min, max) = (def.min, def.max);
    let part = |dice: &mut Dice, from: f64, to: f64| {
        dice.between(min + (max - min) * from, min + (max - min) * to)
    };
    match def.kind {
        Kind::Db => dice.between(-16.0, -8.0),
        Kind::Coarse => dice.between(0.0, 7.0).round(),
        Kind::Switch if is(" On") && def.default == 1.0 => f64::from(u8::from(dice.chance(0.85))),
        Kind::Switch => f64::from(u8::from(dice.chance(0.5))),
        // Feedback makes much of small differences.
        Kind::Percent if is("Feedback") => dice.between(0.05, 0.3),
        Kind::Percent if is("Level") || is("Peak") => dice.between(0.5, 0.9),
        Kind::Percent if is("End") || is("Initial") => dice.between(0.1, 0.4),
        Kind::Percent => part(dice, 0.2, 0.8),
        Kind::Time | Kind::GlideTime => dice.between(0.1, 0.4),
        Kind::Hz => dice.between(0.5, 0.9),
        Kind::Cutoff => dice.between(0.4, 0.8),
        Kind::LfoRate => dice.between(0.7, 1.0),
        Kind::EnvelopeTime => dice.between(0.5, 0.75),
        Kind::Beats => dice.between(0.0, 0.4),
        // The shorter ones.
        Kind::NoteLength => dice.between(12.0, max).round(),
        Kind::Semitones | Kind::Transpose => dice.between(-12.0, 12.0).round(),
        // Fewer than there are notes. More copies take long to play.
        Kind::Voices if is("Voices") => dice.between(1.0, 3.0).round(),
        // So that the last steps are reached, if the phase begins near them.
        Kind::Voices if is("Step Count") => dice.between(14.0, max).round(),
        Kind::Degrees => part(dice, 0.1, 1.0),
        // In place of the shape and the steps, which have to be heard too.
        Kind::Random if dice.chance(0.6) => 0.0,
        // What is drawn has the most to hear.
        Kind::Shape if dice.chance(0.3) => max,
        Kind::Target => {
            let targets = Target::working().map(|target| target.number().into());
            dice.one_of(&targets.collect::<Vec<f64>>())
        }
        // One without a choice does nothing, and so may have any number.
        Kind::Sync | Kind::Fm | Kind::Random | Kind::Ladder | Kind::SaturationCurve => {
            match choices(def.id).unwrap() {
                [_] => dice.between(1.0, max).round(),
                choices => dice.one_of(choices),
            }
        }
        kind if kind.is_stepped() => dice.between(min - 0.5, max + 0.5).round().clamp(min, max),
        _ => part(dice, 0.1, 0.9),
    }
}

fn random_sound(dice: &mut Dice) -> Sound {
    let mut sound = Sound {
        values: PARAMS
            .iter()
            .map(|def| f64::from(value(dice, def) as f32))
            .collect(),
        drawn: [sine_levels(); NUM_OPS],
        phases: [[0.0; MAX_PARTIALS]; NUM_OPS],
        rules: Rules::from_number((dice.share() * (Rules::NEWEST.number() + 1) as f64) as u32),
    };
    // Few partials, which keeps the files small, but some above the lower counts of them.
    for levels in &mut sound.drawn {
        for level in &mut levels[..8] {
            *level = dice.share() as f32;
        }
        levels[dice.one_of(&[20, 21, 40, 41])] = 1.0;
    }
    for phases in &mut sound.phases {
        for phase in &mut phases[..8] {
            *phase = dice.between(0.0, 360.0) as f32;
        }
    }
    sound
}

/// Whether it plays about the same where the sines have another last bit.
fn is_steady(played: &Played) -> bool {
    let mut other = played.sound.clone();
    for (value, def) in other.values.iter_mut().zip(PARAMS) {
        if !def.kind.is_stepped() {
            *value = f64::from((*value as f32).next_up()).min(def.max);
        }
    }
    let pairs = played.performance().iter().zip(other.performance());
    pairs.fold(0.0f32, |most, (a, b)| most.max((a - b).abs())) <= MOST_UNSTEADY
}

fn peak(played: &Played) -> f32 {
    let samples = played.performance().iter();
    samples.fold(0.0, |most, sample| most.max(sample.abs()))
}

/// A sound that may use some of these, or `None` if it is not fit to be kept.
fn attempt(dice: &mut Dice, needs: &[Need]) -> Option<Played> {
    let mut sound = random_sound(dice);
    // What is rare is put in, not waited for.
    for need in needs {
        if let Need::Value(ids, value) = need
            && (ids[0] == ALGORITHM || dice.chance(0.3))
        {
            sound.set(dice.one_of(ids), *value);
        }
    }
    // The gain that brings it to about half of full height, if its knob goes so far.
    let half = 0.5 / peak(&Played::new(sound.clone())).max(1e-6);
    let gain = sound.value(GAIN) + 20.0 * f64::from(half).log10();
    sound.set(GAIN, gain.round().clamp(-40.0, 0.0));
    let played = Played::new(sound);
    (PEAKS.contains(&peak(&played)) && is_steady(&played)).then_some(played)
}

/// Sounds that together use all of these, or as many as could be found.
pub fn sounds_with(mut needs: Vec<Need>) -> Vec<Sound> {
    // Something may be heard a little less on another system, and has to be heard there too.
    let uses = |played: &Played, need: &Need| played.uses(need, 2.0 * HEARD_FROM);
    let mut sounds = Vec::new();
    for round in 0..ROUNDS {
        if needs.is_empty() {
            break;
        }
        let attempts: Vec<Option<(usize, Played)>> = std::thread::scope(|scope| {
            let needs = &needs;
            let attempts = (0..TRIES).map(|n| {
                scope.spawn(move || {
                    let played = attempt(&mut Dice(round * TRIES + n), needs)?;
                    let used = needs.iter().filter(|need| uses(&played, need)).count();
                    (used > 0).then_some((used, played))
                })
            });
            let threads: Vec<_> = attempts.collect();
            let ended = threads.into_iter().map(|thread| thread.join().unwrap());
            ended.collect()
        });
        let best = attempts.into_iter().flatten().max_by_key(|(used, _)| *used);
        if let Some((_, played)) = best {
            needs.retain(|need| !uses(&played, need));
            sounds.push(played.sound);
        }
    }
    sounds
}

/// The file of a sound, as the plugin saves a preset.
pub fn file_of(sound: &Sound) -> Vec<u8> {
    // Loading is the only way to give a sound other rules, so they go there as the last part.
    let new = Params::default();
    for (def, value) in PARAMS.iter().zip(&sound.values) {
        new.set(def.id, *value);
    }
    for (x, (levels, phases)) in sound.drawn.iter().zip(&sound.phases).enumerate() {
        new.drawn_waves().set_partials(x, levels, phases);
    }
    let mut file = new.save();
    let number = file.len() - 4;
    assert_eq!(parts(&file).last().unwrap().0, "RULE");
    file[number..].copy_from_slice(&sound.rules.number().to_le_bytes());
    let params = Params::default();
    params.load(&file).unwrap();
    params.save()
}

/// A project with a sound and all else that one has: what the screen shows, and the name of a preset.
pub fn project_of(sound: &[u8]) -> Vec<u8> {
    let name = b"a name";
    let view = b"VIEW\x03\0\0\0\x02\0\x01";
    let project = [
        sound,
        view,
        b"PRES",
        &(name.len() as u32).to_le_bytes(),
        name,
    ]
    .concat();
    let mut plugin = Plugin::new();
    plugin.load(&project);
    plugin.save()
}
