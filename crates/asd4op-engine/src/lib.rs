#![forbid(unsafe_code)]
//! asd.4op's sound engine.
//!
//! Four operators, A to D, wired by one of asd.4op's routing algorithms (phase modulation,
//! "FM"). Each operator has its own feedback, and each voice its own filter. The engine knows
//! nothing about plugin formats; the CLAP crate drives it.

pub mod algorithm;
mod band_edge;
mod bending;
mod detour;
mod drawn;
mod drive;
pub mod env;
mod filter;
mod fm;
mod global;
mod half_band;
pub mod heard;
mod ladder;
mod ladder_response;
mod laws;
mod lfo;
mod matrix;
mod modulation;
mod note_volume;
pub mod operator;
pub mod params;
mod phase_rate;
mod pitch_envelope;
mod playing;
mod random;
pub mod reach;
mod rules;
mod saturation;
mod shaper;
mod sine;
mod soft_top;
mod song;
mod steps;
mod sync;
mod target;
mod tone;
mod unison;
mod voice;
pub mod wave;

use algorithm::Routing;
pub use algorithm::{ALGORITHMS, Algorithm, DEFAULT_ALGORITHM, NUM_ALGORITHMS, algorithm};
pub use drawn::DrawnWaves;
use env::EnvParams;
pub use env::{EnvShape, Looping};
pub use filter::{FILTER_HZ_MAX, FILTER_HZ_MIN, FilterPatch, FilterType};
pub use fm::FmKind;
pub use global::{DEFAULT_VOICES, Global, MAX_VOICES};
pub use lfo::{Lfo, LfoRate, LfoShape, LfoWave};
use matrix::{Controllers, Glide, limited};
pub use matrix::{Matrix, MatrixSource, ROUTES, Route};
pub use modulation::{Moment, Offsets, Source};
pub use operator::OpPatch;
pub use pitch_envelope::PitchEnvelope;
use playing::HeldKeys;
pub use playing::{Playing, VoiceMode};
pub use random::Random;
pub use rules::Rules;
pub use saturation::SaturationCurve;
use shaper::Shaping;
pub use shaper::{SHAPER_DELAY, Shaper, ShaperCurve};
use soft_top::Curve;
use song::Song;
pub use song::Transport;
use std::sync::Arc;
pub use steps::{MAX_STEPS, Steps};
pub use target::Target;
use tone::Tilt;
use unison::starts;
pub use unison::{MAX_UNISON, Unison};
use voice::{Block, Voice};
pub use wave::{Levels, Phases, Series, Shape, Wave};

/// Room for every note that may sound, and for notes that fade out because newer ones took
/// their place.
const SLOTS: usize = MAX_VOICES + 16;
pub const NUM_OPS: usize = 4;
pub const OP_A: usize = 0;
pub const OP_B: usize = 1;
pub const OP_C: usize = 2;
pub const OP_D: usize = 3;

/// Modulation index, in radians, at modulator level 1.0.
pub const MAX_MOD_INDEX: f32 = 10.0;

/// A routing change (algorithm, operator on/off, feedback) morphs over at most this time instead of
/// jumping: half of it to fade out the edges that go away, half to fade in the new ones.
pub const ROUTING_RAMP_S: f32 = 0.01;

/// New levels of a drawn wave fade in over this time, so the change does not click.
pub const DRAWN_FADE_S: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub ops: [OpPatch; NUM_OPS],
    /// 1-based algorithm number, see [`ALGORITHMS`].
    pub algorithm: u8,
    /// Linear output gain.
    pub gain: f32,
    pub pitch_envelope: PitchEnvelope,
    pub matrix: Matrix,
    pub lfo: Lfo,
    pub filter: FilterPatch,
    pub playing: Playing,
    pub global: Global,
    /// Which way the same values sound. Not a setting: a sound keeps those it was made with.
    pub rules: Rules,
    /// Multiplies the times of every envelope.
    pub envelope_time: f32,
}

impl Default for Patch {
    /// The prototype's sound: B modulates A, C and D are on but at level 0.
    fn default() -> Self {
        let op = OpPatch::default();
        Self {
            ops: [
                OpPatch { level: 1.0, ..op },
                OpPatch {
                    ratio: 2.0,
                    level: 0.35,
                    env: EnvParams {
                        attack_s: 0.002,
                        decay_s: 0.8,
                        sustain: 0.2,
                        release_s: 0.3,
                    },
                    ..op
                },
                op,
                op,
            ],
            algorithm: DEFAULT_ALGORITHM,
            gain: 0.25,
            pitch_envelope: PitchEnvelope::default(),
            matrix: Matrix::default(),
            lfo: Lfo::default(),
            filter: FilterPatch::default(),
            playing: Playing::default(),
            global: Global::default(),
            rules: Rules::default(),
            envelope_time: 1.0,
        }
    }
}

/// What [`Engine::render`] writes. Anything but [`Tap::Mix`] is for tests and analysis.
///
/// Hidden from the documentation because it is not part of the instrument's interface. It
/// stays `pub` only because the engine's integration tests (`tests/`) are separate crates
/// and can only reach public items.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tap {
    /// The instrument's output.
    #[default]
    Mix,
    /// One operator's own output (after envelope, level and on/off), summed over voices.
    Op(usize),
    /// The summed phase modulation, in radians, arriving at one operator.
    Mod(usize),
}

pub struct Engine {
    sample_rate: f32,
    /// Always [`SLOTS`] of them. Not in the engine itself, or it would take much of a thread's stack
    /// wherever it is made or moved.
    voices: Box<[Voice]>,
    next_age: u64,
    patch: Patch,
    /// Goes up with every change of the patch, so voices know to work out their envelopes again.
    serial: u64,
    filter: filter::Shared,
    /// The routing the voices hear now, and the routing it is moving to.
    routing: Routing,
    target: Routing,
    /// Samples rendered since creation; free-running operators take their phase from it.
    clock: u64,
    controllers: Controllers,
    /// The way between the rules for the volume, see [`Block::by_share`].
    by_share: Glide,
    unison: unison::Settings,
    song: Song,
    source: Option<Source>,
    held: HeldKeys,
    /// The key of the note played last, which the next one may glide from.
    last_key: Option<u8>,
    /// Where random pan and the starts of unison's copies come from. The same numbers every
    /// time, so a song renders the same twice.
    random: u32,
    /// The shaper and the tone of the left channel and of the right.
    shaping: [Shaping; 2],
    tilt: [Tilt; 2],
    /// See [`Block::soft_top`].
    soft_top: [Curve; 2],
    /// Whether a note sounded at the end of the last block.
    sounded: bool,
    tap: Tap,
    drawn: Arc<DrawnWaves>,
    /// Samples left of each operator's fade from its drawn wave before.
    fading: [u32; NUM_OPS],
}

/// [`Block::by_share`] for rules.
fn share_of(rules: Rules) -> f32 {
    if rules.volume_moves_by_a_share() {
        1.0
    } else {
        0.0
    }
}

/// Where the random numbers start.
const RANDOM_SEED: u32 = 0x9e37_79b9;

/// Whether every sample is a number, and not infinite.
fn are_numbers(sound: &[f32]) -> bool {
    // Without a way out in the middle, so that many go at once.
    sound.iter().fold(true, |all, s| all & s.is_finite())
}

/// For the host, and for all that comes after.
#[cold]
fn silence_no_numbers(sound: &mut [f32]) {
    for sample in sound.iter_mut().filter(|sample| !sample.is_finite()) {
        *sample = 0.0;
    }
}

/// Ends the voices that would go on with what is no number. None should ever come up, but one that does
/// stays in what filters and feedback hold, and with it every note of a voice that goes on from note to
/// note is lost.
#[cold]
fn end_broken_voices(voices: &mut [Voice], block: &Block) {
    for v in voices.iter_mut().filter(|v| !v.is_idle(block.audible)) {
        let mut next = [0.0; modulation::SPAN];
        let mut going_on = *v;
        going_on.render(&mut next, None, block);
        if !are_numbers(&next) {
            *v = Voice::default();
        }
    }
}

pub fn key_to_hz(key: u8) -> f32 {
    pitch_hz(f32::from(key))
}

/// The frequency of a key that may lie between two keys.
pub(crate) fn pitch_hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}

impl Engine {
    /// An engine with drawn waves of its own, see [`Self::drawn_waves`].
    pub fn new(sample_rate: f32) -> Self {
        Self::with_drawn_waves(sample_rate, Arc::default())
    }

    /// An engine that plays drawn waves which others set. Makes the tables of the classic
    /// waves the first time, so it belongs on another thread than the audio thread.
    pub fn with_drawn_waves(sample_rate: f32, drawn: Arc<DrawnWaves>) -> Self {
        wave::prepare();
        DrawnWaves::prepare();
        sync::prepare();
        let patch = Patch::default();
        let routing = Routing::of(&patch);
        Self {
            sample_rate,
            voices: vec![Voice::default(); SLOTS].into_boxed_slice(),
            next_age: 0,
            serial: 0,
            filter: filter::Shared::new(&patch),
            unison: unison::Settings::new(&patch.global.unison),
            patch,
            routing,
            target: routing,
            clock: 0,
            controllers: Controllers::default(),
            by_share: Glide::at(share_of(patch.rules)),
            song: Song::default(),
            source: None,
            held: HeldKeys::default(),
            last_key: None,
            random: RANDOM_SEED,
            shaping: [Shaping::default(); 2],
            tilt: [Tilt::default(); 2],
            soft_top: [1.0, 2.0].map(|times| Curve::new(sample_rate, times)),
            sounded: false,
            tap: Tap::Mix,
            drawn,
            fading: [0; NUM_OPS],
        }
    }

    /// The next random number, -1..=1.
    fn next_random(&mut self) -> f32 {
        // xorshift: a few steps of no cost, and every number but 0 comes round.
        let mut x = self.random;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.random = x;
        (f64::from(x) / f64::from(u32::MAX) * 2.0 - 1.0) as f32
    }

    /// The levels of the operators' drawn waves. Setting them there is heard from the next
    /// [`Self::render`] on.
    pub fn drawn_waves(&self) -> &Arc<DrawnWaves> {
        &self.drawn
    }

    pub fn set_patch(&mut self, patch: &Patch) {
        if *patch != self.patch {
            self.patch = *patch;
            self.serial += 1;
            self.filter = filter::Shared::new(patch);
            self.target = Routing::of(patch);
            self.controllers.set_matrix(&patch.matrix, self.sample_rate);
            self.by_share.send(share_of(patch.rules), self.sample_rate);
            self.unison.send(&patch.global.unison, self.sample_rate);
        }
        if self.active_voices() == 0 {
            // Nothing sounding: no morph needed, the next note starts on the new routing.
            self.routing = self.target;
            self.controllers.settle();
            self.by_share.settle();
            self.unison.settle();
        }
    }

    /// What the host says about the song from the next sample on. A synced LFO follows it.
    pub fn set_transport(&mut self, transport: &Transport) {
        self.song.follow(transport);
    }

    /// Choose what [`Engine::render`] writes; see [`Tap`] for why this is hidden.
    #[doc(hidden)]
    pub fn set_tap(&mut self, tap: Tap) {
        self.tap = tap;
    }

    /// Lets a function move the targets of every voice; `None` takes it away. Hidden for the
    /// same reason as [`Tap`]: it lets the tests move targets in ways no knob can.
    #[doc(hidden)]
    pub fn set_source(&mut self, source: Option<Source>) {
        self.source = source;
    }

    /// Operators that are, or are becoming, carriers. A voice lasts as long as one of them.
    fn audible(&self) -> u8 {
        (0..NUM_OPS)
            .filter(|&x| self.routing.carrier[x] > 0.0 || self.target.carrier[x] > 0.0)
            .fold(0, |m, x| m | (1 << x))
    }

    pub fn active_voices(&self) -> usize {
        let audible = self.audible();
        self.voices.iter().filter(|v| !v.is_idle(audible)).count()
    }

    /// `velocity` is 0..=1.
    pub fn note_on(&mut self, key: u8, velocity: f32) {
        // A note into silence starts on the newest drawn waves, not with a fade from older ones.
        self.take_drawn();
        let velocity = velocity.clamp(0.0, 1.0);
        let playing = self.patch.playing;
        let overlapping = self.held.any_but(key);
        self.held.press(key, velocity);
        let last_key = self.last_key.replace(key);

        let audible = self.audible();
        let playing_key = |v: &Voice| v.is_gated(audible) && v.key == key;
        let mut idx = match playing.mode {
            VoiceMode::Poly => match self.voices.iter().position(playing_key) {
                Some(idx) => idx,
                None => {
                    self.make_room(audible);
                    self.free_index(audible)
                }
            },
            VoiceMode::Mono | VoiceMode::Legato => self.solo_index(audible),
        };
        let random = self.next_random();
        let transpose = self.patch.global.transpose();
        let copies = self.patch.global.unison.copies();

        let v = &mut self.voices[idx];
        // Re-pressing a sounding key keeps the running phase: a reset would click. So does the
        // one voice of a solo mode, which goes on from note to note. A voice that fades out
        // has been given up, and starts again.
        let sounding = !v.is_over(audible) && !v.is_fading();
        let same_voice = sounding && (playing.mode != VoiceMode::Poly || v.key == key);
        let legato = playing.mode == VoiceMode::Legato && overlapping && v.is_gated(audible);
        // A voice that goes on glides from where it is, a new one from the note played last.
        let from = match last_key {
            _ if same_voice => v.pitch.after(0),
            Some(last_key) => f32::from(last_key),
            None => f32::from(key),
        };
        // A note that starts again with another number of copies, or by other rules, gets a voice of its
        // own.
        let rules = self.patch.rules;
        let goes_on = same_voice && (legato || v.unison() == copies && v.rules == rules);
        if same_voice && !goes_on {
            v.give_way(self.sample_rate);
            idx = self.free_index(audible);
        }
        let v = &mut self.voices[idx];
        let before = (goes_on && !legato).then_some(*v);
        if !goes_on {
            *v = Voice::default();
            v.rules = rules;
            // Notes that start together have noises of their own, which do not add up.
            let seed = (self.next_age as u32).wrapping_mul(0x9E37_79B9);
            v.noise = std::array::from_fn(|x| seed ^ (x as u32) << 28);
            let hz = pitch_hz(f32::from(key) + transpose);
            for (phase, op) in v.phase.iter_mut().zip(&self.patch.ops) {
                // Of the first copy, which is the whole note if it has no others.
                phase[0] = op.start_phase(hz, self.clock, self.sample_rate);
            }
            if copies > 1 {
                self.start_unison(idx, copies, hz);
            }
        }
        let v = &mut self.voices[idx];
        // Each note its own place, even one that goes on from the note before.
        v.random = random;
        let to = f32::from(key);
        if playing.glides(overlapping) {
            v.pitch
                .run(from, to, playing.glide_samples(self.sample_rate));
        } else {
            v.pitch.run(to, to, 0);
        }
        v.key = key;
        v.age = self.next_age;
        self.next_age += 1;
        if legato {
            v.follow_note(self.sample_rate);
        } else {
            // The key was up in between.
            v.pressure.send(0.0, self.sample_rate);
            v.strike(
                velocity,
                &self.patch,
                (self.sample_rate, self.serial),
                audible,
            );
        }
        if let Some(before) = before {
            self.leave_rest(idx, &before);
        }
    }

    /// After a note has started its envelopes again in a voice that was `before`, lets what is left of that
    /// fade out in another voice, see [`Voice::rest_beside`].
    fn leave_rest(&mut self, idx: usize, before: &Voice) {
        if self.tap != Tap::Mix {
            // The volume is not heard there.
            return;
        }
        let (v, audible) = (&self.voices[idx], self.audible());
        if let Some(rest) = v.rest_beside(before, &self.patch, self.sample_rate, audible) {
            let free = self.free_index(audible);
            self.voices[free] = rest;
        }
    }

    /// Gives a new note whose key is at `hz` its copies, each at a random point of the wave, or at a
    /// fixed one. In step, they would start as one loud voice in the middle, and only then drift apart.
    fn start_unison(&mut self, idx: usize, copies: usize, hz: f32) {
        // Two cycles of the slowest operator that is heard, so that a copy may be anywhere in
        // its wave, and with operators at half a ratio anywhere in theirs.
        let heard = self.patch.ops.iter().zip(self.target.carrier);
        let slowest = heard
            .filter(|(_, carrier)| *carrier > 0.0)
            .map(|(op, _)| op.hz(hz))
            .fold(f64::from(hz), f64::min);
        let fixed = self.patch.global.unison.fixed_start.then(|| starts(copies));
        // In seconds. The same for all operators of a copy, so that how they stand to each other, and
        // with it the colour, is that of a note that started a little earlier.
        let mut seconds = [0.0; MAX_UNISON];
        for (copy, seconds) in seconds[..copies].iter_mut().enumerate() {
            // Drawn in any case, so that the random pan of the notes after it stays as it is.
            let random = f64::from(self.next_random()) + 1.0;
            *seconds = fixed.map_or(random, |cycles| cycles[copy]) / slowest;
        }
        let v = &mut self.voices[idx];
        v.start_unison(copies);
        for (phase, op) in v.phase.iter_mut().zip(&self.patch.ops) {
            let alone = phase[0];
            for (phase, seconds) in phase.iter_mut().zip(seconds) {
                *phase = (alone + op.hz(hz) * seconds).fract();
            }
        }
    }

    /// The one voice of a solo mode: the newest that sounds, or else a free one. Any other
    /// voice that still sounds, from before the mode changed, is let go, and a filter that rings out
    /// makes room.
    fn solo_index(&mut self, audible: u8) -> usize {
        let sounding = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.is_over(audible) && !v.is_fading());
        let idx = sounding
            .max_by_key(|(_, v)| v.age)
            .map(|(i, _)| i)
            .or_else(|| self.voices.iter().position(|v| v.is_idle(audible)))
            .unwrap_or(0);
        self.let_go_of_all_but(idx);
        let sample_rate = self.sample_rate;
        for v in self.voices.iter_mut().filter(|v| v.is_ringing(audible)) {
            v.fade_out(sample_rate);
        }
        idx
    }

    /// Lets the oldest notes fade out until a new one fits under the number of voices. A note
    /// cut off at once would click.
    fn make_room(&mut self, audible: u8) {
        self.fade_down_to(self.patch.global.voice_limit() - 1, audible);
    }

    /// Lets the oldest notes fade out until so many are left, for whoever cannot play as many as the
    /// sound has voices.
    pub fn limit_notes(&mut self, most: usize) {
        self.fade_down_to(most, self.audible());
    }

    fn fade_down_to(&mut self, most: usize, audible: u8) {
        let taken = |voices: &[Voice]| {
            let taken = voices.iter().filter(|v| v.takes_a_place(audible));
            taken.count()
        };
        while taken(&self.voices) > most {
            let Some(idx) = self.steal_index(audible) else {
                break;
            };
            self.voices[idx].give_way(self.sample_rate);
        }
    }

    /// Prefer the oldest voice in which only the filter rings out, then the oldest releasing one, then
    /// the oldest; never one that fades out already.
    fn steal_index(&self, audible: u8) -> Option<usize> {
        let taken = self.voices.iter().enumerate();
        taken
            .filter(|(_, v)| v.takes_a_place(audible))
            .min_by_key(|(_, v)| (!v.is_ringing(audible), v.is_gated(audible), v.age))
            .map(|(i, _)| i)
    }

    /// A free voice for a new note, or else the one whose note has been over for longest and that only the
    /// filter still sounds on in, or else the one that has faded out furthest.
    fn free_index(&self, audible: u8) -> usize {
        let fading = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.is_fading());
        let furthest = fading.min_by(|(_, a), (_, b)| a.fade_left().total_cmp(&b.fade_left()));
        let notes = self.voices.iter().enumerate();
        let over = notes.filter(|(_, v)| v.is_over(audible));
        let oldest = over.min_by_key(|(_, v)| v.age);
        self.voices
            .iter()
            .position(|v| v.is_idle(audible))
            .or(oldest.map(|(i, _)| i))
            .or(furthest.map(|(i, _)| i))
            .unwrap_or(0)
    }

    pub fn note_off(&mut self, key: u8) {
        let was_newest = self.held.newest().is_some_and(|(newest, _)| newest == key);
        self.held.release(key);
        let audible = self.audible();
        let plays_key = |v: &Voice| v.is_gated(audible) && v.key == key;
        // A solo voice goes back to the newest key that is still held.
        let solo = self.patch.playing.mode != VoiceMode::Poly;
        let back_to = match (solo && was_newest, self.held.newest()) {
            (true, Some(held)) => self
                .voices
                .iter()
                .position(plays_key)
                .map(|idx| (idx, held)),
            _ => None,
        };
        match back_to {
            Some((idx, held)) => self.go_back(idx, held),
            None => {
                for v in self.voices.iter_mut().filter(|v| plays_key(v)) {
                    v.gate_off();
                }
            }
        }
    }

    /// The voice of a solo mode goes back to a key that is still held, with how hard it was
    /// pressed.
    fn go_back(&mut self, idx: usize, (key, velocity): (u8, f32)) {
        let playing = self.patch.playing;
        let glide = if playing.glides(true) {
            playing.glide_samples(self.sample_rate)
        } else {
            0
        };
        // A voice that still plays that key from before the mode changed.
        self.let_go_of_all_but(idx);
        let audible = self.audible();
        let v = &mut self.voices[idx];
        let before = *v;
        v.pitch.run(v.pitch.after(0), f32::from(key), glide);
        v.key = key;
        if playing.mode == VoiceMode::Mono {
            v.strike(
                velocity,
                &self.patch,
                (self.sample_rate, self.serial),
                audible,
            );
            self.leave_rest(idx, &before);
        } else {
            v.follow_note(self.sample_rate);
        }
        self.last_key = Some(key);
    }

    fn let_go_of_all_but(&mut self, idx: usize) {
        for (other, v) in self.voices.iter_mut().enumerate() {
            if other != idx {
                v.gate_off();
            }
        }
    }

    /// Aftertouch of the whole keyboard, 0..=1.
    pub fn aftertouch(&mut self, pressure: f32) {
        let pressure = limited(pressure, 0.0, 1.0);
        self.controllers.aftertouch.send(pressure, self.sample_rate);
        self.settle_if_silent();
    }

    /// Aftertouch of one held key, 0..=1.
    pub fn key_aftertouch(&mut self, key: u8, pressure: f32) {
        let pressure = limited(pressure, 0.0, 1.0);
        let audible = self.audible();
        for v in &mut self.voices {
            if v.key == key && v.is_gated(audible) {
                v.pressure.send(pressure, self.sample_rate);
            }
        }
    }

    /// The pitch bend wheel, -1..=1. It is one of the matrix's sources, and moves nothing else.
    pub fn bend(&mut self, position: f32) {
        let position = limited(position, -1.0, 1.0);
        self.controllers.bend.send(position, self.sample_rate);
        self.settle_if_silent();
    }

    /// The modulation wheel, 0..=1.
    pub fn mod_wheel(&mut self, position: f32) {
        let position = limited(position, 0.0, 1.0);
        self.controllers.mod_wheel.send(position, self.sample_rate);
        self.settle_if_silent();
    }

    /// Puts wheels and pressure back to where nobody touches them.
    pub fn reset_controllers(&mut self) {
        self.aftertouch(0.0);
        self.bend(0.0);
        self.mod_wheel(0.0);
        for v in &mut self.voices {
            v.pressure.send(0.0, self.sample_rate);
        }
    }

    /// While nothing sounds the engine may not be asked to render, so nothing can glide.
    fn settle_if_silent(&mut self) {
        if self.active_voices() == 0 {
            self.controllers.settle();
            self.by_share.settle();
        }
    }

    pub fn release_all(&mut self) {
        self.held.clear();
        for v in &mut self.voices {
            v.gate_off();
        }
    }

    pub fn reset(&mut self) {
        self.voices.fill(Voice::default());
        self.held.clear();
        self.last_key = None;
        self.random = RANDOM_SEED;
        for shaping in &mut self.shaping {
            shaping.clear();
        }
        self.tilt = [Tilt::default(); 2];
        self.sounded = false;
        self.routing = self.target;
        self.controllers.settle();
        self.by_share.settle();
        self.unison.settle();
    }

    fn fade_len(&self) -> u32 {
        (DRAWN_FADE_S * self.sample_rate).max(1.0) as u32
    }

    /// Plays the newest drawn waves. While something sounds, each fades in from the one before.
    fn take_drawn(&mut self) {
        let fade = if self.active_voices() > 0 {
            self.fade_len()
        } else {
            0
        };
        for (x, fading) in self.fading.iter_mut().enumerate() {
            // One fade at a time: the tables faded from are held until it ends.
            if *fading == 0 && self.drawn.take_newest(x) {
                *fading = fade;
            }
        }
    }

    /// Lets the sounding notes go over to these leaders. Without a free voice for what a note was it
    /// waits for another block, until those of other notes have faded out.
    fn follow_leaders(&mut self, leaders: &[Option<usize>; NUM_OPS]) {
        let audible = self.audible();
        for idx in 0..SLOTS {
            let v = &self.voices[idx];
            if v.is_idle(audible) || v.is_fading() || v.has_leaders(leaders) {
                continue;
            }
            let free = self.voices.iter().position(|v| v.is_idle(audible));
            let v = &mut self.voices[idx];
            let before = v.follow_leaders(leaders, self.sample_rate, free.is_some());
            if let (Some(before), Some(free)) = (before, free) {
                self.voices[free] = before;
            }
        }
    }

    /// Overwrite `left` and `right` with the next samples. They must be as long as each other.
    pub fn render_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        let len = left.len().min(right.len());
        self.render_into(&mut left[..len], Some(&mut right[..len]));
    }

    /// Overwrite `out` with the next samples of both channels, added up as one: each note as
    /// loud as it is on the two sides together, halved. With every note in the middle, those
    /// are the samples of either side.
    pub fn render(&mut self, out: &mut [f32]) {
        self.render_into(out, None);
    }

    fn render_into(&mut self, out: &mut [f32], mut right: Option<&mut [f32]>) {
        let len = out.len();
        out.fill(0.0);
        if let Some(right) = right.as_deref_mut() {
            right.fill(0.0);
        }
        let ramp_step = 1.0 / (0.5 * ROUTING_RAMP_S * self.sample_rate).max(1.0);
        self.take_drawn();
        let fade_len = self.fade_len();
        let leaders = self.patch.leaders();
        self.follow_leaders(&leaders);
        let block = Block {
            leaders,
            drawn: &self.drawn,
            fading: self.fading,
            fade_len,
            patch: &self.patch,
            staged: self.patch.pitch_envelope.is_staged(),
            serial: self.serial,
            filter: &self.filter,
            soft_top: &self.soft_top,
            unison: &self.unison,
            sample_rate: self.sample_rate,
            clock: self.clock,
            controllers: &self.controllers,
            by_share: self.by_share,
            song: &self.song,
            source: self.source,
            routing: self.routing,
            target: &self.target,
            ramp_step,
            audible: self.audible(),
            tap: self.tap,
        };
        for v in self.voices.iter_mut().filter(|v| !v.is_idle(block.audible)) {
            v.render(out, right.as_deref_mut(), &block);
        }
        if !are_numbers(out) || right.as_deref().is_some_and(|right| !are_numbers(right)) {
            end_broken_voices(&mut self.voices, &block);
            silence_no_numbers(out);
            silence_no_numbers(right.as_deref_mut().unwrap_or_default());
        }
        if self.tap == Tap::Mix {
            let (global, sample_rate) = (&self.patch.global, self.sample_rate);
            let after_silence = !self.sounded;
            let channels = [Some(out), right].into_iter().flatten();
            for ((channel, shaping), tilt) in channels.zip(&mut self.shaping).zip(&mut self.tilt) {
                shaping.run(channel, &global.shaper, sample_rate, after_silence);
                tilt.run(channel, global.tone, sample_rate, after_silence);
                if !are_numbers(channel) {
                    shaping.clear();
                    *tilt = Tilt::default();
                    silence_no_numbers(channel);
                }
            }
        }

        self.clock += len as u64;
        for fading in &mut self.fading {
            *fading = fading.saturating_sub(len as u32);
        }
        self.controllers.advance(len as u32);
        self.by_share.advance(len as u32);
        self.unison.advance(len as u32);
        self.song.advance(len as u64, self.sample_rate);
        self.sounded = self.active_voices() > 0;
        if self.sounded {
            // Each voice stepped its own copy; move the shared routing the same way.
            let target = self.target;
            for _ in 0..len {
                if self.routing == target {
                    break;
                }
                self.routing.step(&target, ramp_step);
            }
        } else {
            self.routing = self.target;
            self.controllers.settle();
            self.by_share.settle();
            self.unison.settle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn render(e: &mut Engine, n: usize) -> Vec<f32> {
        let mut buf = vec![0.0; n];
        e.render(&mut buf);
        buf
    }

    fn pure_sine() -> Patch {
        let mut p = Patch::default();
        p.ops[OP_B].level = 0.0;
        p.ops[OP_A].env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.1,
            sustain: 1.0,
            release_s: 0.05,
        };
        p.gain = 1.0;
        p
    }

    fn zero_crossings(x: &[f32]) -> usize {
        x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn silent_without_notes() {
        let mut e = Engine::new(SR);
        assert_eq!(peak(&render(&mut e, 1024)), 0.0);
    }

    #[test]
    fn a4_without_modulation_is_440_hz() {
        let mut e = Engine::new(SR);
        e.set_patch(&pure_sine());
        e.note_on(69, 1.0);
        let x = render(&mut e, SR as usize);
        let hz = zero_crossings(&x);
        assert!((439..=441).contains(&hz), "measured {hz} Hz");
        assert!(peak(&x) <= 1.0 + 1e-4);
    }

    #[test]
    fn ratio_scales_pitch() {
        let mut p = pure_sine();
        p.ops[OP_A].ratio = 2.0;
        let mut e = Engine::new(SR);
        e.set_patch(&p);
        e.note_on(69, 1.0);
        let hz = zero_crossings(&render(&mut e, SR as usize));
        assert!((879..=881).contains(&hz), "measured {hz} Hz");
    }

    #[test]
    fn modulation_changes_the_sound() {
        let mut plain = Engine::new(SR);
        plain.set_patch(&pure_sine());
        plain.note_on(60, 1.0);
        let mut fm_patch = pure_sine();
        fm_patch.ops[OP_B].level = 0.5;
        fm_patch.ops[OP_B].env = fm_patch.ops[OP_A].env;
        let mut fm = Engine::new(SR);
        fm.set_patch(&fm_patch);
        fm.note_on(60, 1.0);
        let (x, y) = (render(&mut plain, 4800), render(&mut fm, 4800));
        // Same pitch period, but more zero crossings from the added partials.
        assert!(zero_crossings(&y) > zero_crossings(&x));
    }

    #[test]
    fn note_off_releases_to_silence() {
        let mut e = Engine::new(SR);
        e.set_patch(&pure_sine());
        e.note_on(60, 1.0);
        render(&mut e, 4800);
        e.note_off(60);
        render(&mut e, 9600); // release 50 ms
        assert_eq!(e.active_voices(), 0);
        assert_eq!(peak(&render(&mut e, 256)), 0.0);
    }

    #[test]
    fn velocity_scales_level() {
        let mut loud = Engine::new(SR);
        let mut soft = Engine::new(SR);
        loud.set_patch(&pure_sine());
        soft.set_patch(&pure_sine());
        loud.note_on(60, 1.0);
        soft.note_on(60, 0.5);
        let (l, s) = (
            peak(&render(&mut loud, 4800)),
            peak(&render(&mut soft, 4800)),
        );
        assert!((s / l - 0.5).abs() < 0.01);
    }

    #[test]
    fn retrigger_same_key_reuses_voice() {
        let mut e = Engine::new(SR);
        e.note_on(60, 1.0);
        e.note_on(60, 1.0);
        assert_eq!(e.active_voices(), 1);
    }

    #[test]
    fn more_notes_than_voices_steals() {
        let mut e = Engine::new(SR);
        for k in 40..(40 + DEFAULT_VOICES as u8 + 4) {
            e.note_on(k, 1.0);
            render(&mut e, 16);
        }
        // Once the notes that gave way have faded out.
        render(&mut e, 480);
        assert_eq!(e.active_voices(), DEFAULT_VOICES);
        // The newest note must be sounding.
        let newest = 40 + DEFAULT_VOICES as u8 + 3;
        let audible = e.audible();
        assert!(
            e.voices
                .iter()
                .any(|v| v.key == newest && v.is_gated(audible))
        );
    }

    /// Whatever it comes from, what is no number is not heard, takes only its own note along, and is gone
    /// for the next one.
    #[test]
    fn what_is_no_number_stays_nowhere() {
        type Spoil = fn(&mut Engine, f32);
        let spoils: [(&str, Spoil); 5] = [
            ("phase", |e, bad| {
                e.voices[0].phase[OP_A][0] = f64::from(bad)
            }),
            ("feedback", |e, bad| e.voices[0].spoil_feedback(bad)),
            ("filter", |e, bad| e.voices[0].spoil_filter(bad)),
            ("shaper", |e, bad| {
                e.shaping[0].run(&mut [bad; 8], &e.patch.global.shaper, SR, false)
            }),
            ("tone", |e, bad| e.tilt[1].run(&mut [bad], 0.0, SR, false)),
        ];
        let kinds: [fn(&mut Patch); 5] = [
            |_| {},
            |p| p.filter.on = true,
            |p| (p.filter.on, p.filter.ladder) = (true, 4),
            |p| p.filter.saturation = 0.5,
            |p| (p.filter.on, p.filter.drive) = (true, 0.5),
        ];
        for rules in [Rules::FIRST, Rules::NEWEST] {
            for (kind, set) in kinds.into_iter().enumerate() {
                for (what, spoil) in spoils {
                    for bad in [f32::NAN, f32::INFINITY] {
                        let what = format!("{what}, {bad}, {rules:?}, {kind}");
                        let mut p = pure_sine();
                        p.rules = rules;
                        p.ops[OP_A].feedback = 0.3;
                        p.global.shaper.on = true;
                        p.global.tone = 0.5;
                        set(&mut p);
                        let mut e = Engine::new(SR);
                        e.set_patch(&p);
                        e.note_on(60, 1.0);
                        e.note_on(67, 1.0);
                        let play = |e: &mut Engine, blocks: usize| {
                            let mut loudest = 0.0f32;
                            for _ in 0..blocks {
                                let (mut left, mut right) = ([0.0; 64], [0.0; 64]);
                                e.render_stereo(&mut left, &mut right);
                                for sound in [left, right] {
                                    assert!(sound.iter().all(|s| s.is_finite()), "{what}");
                                    loudest = loudest.max(peak(&sound));
                                }
                            }
                            loudest
                        };
                        play(&mut e, 20);
                        spoil(&mut e, bad);
                        play(&mut e, 20);
                        assert!(play(&mut e, 20) > 0.1, "{what}: the other note");
                        e.release_all();
                        play(&mut e, 200);
                        assert_eq!(e.active_voices(), 0, "{what}");
                        for key in [60, 67] {
                            e.note_on(key, 1.0);
                            assert!(play(&mut e, 20) > 0.1, "{what}: a later note");
                        }
                    }
                }
            }
        }
    }

    // AC19: every algorithm, all operators on, all levels and feedbacks at 1.
    #[test]
    fn full_chord_with_heavy_feedback_stays_finite() {
        for number in 1..=NUM_ALGORITHMS as u8 {
            let mut p = Patch {
                algorithm: number,
                ..Patch::default()
            };
            for op in &mut p.ops {
                op.on = true;
                op.level = 1.0;
                op.feedback = 1.0;
            }
            let mut e = Engine::new(SR);
            e.set_patch(&p);
            for k in 48..64 {
                e.note_on(k, 1.0);
            }
            let x = render(&mut e, 48_000);
            assert!(x.iter().all(|s| s.is_finite()), "algorithm {number}");
        }
    }
}
