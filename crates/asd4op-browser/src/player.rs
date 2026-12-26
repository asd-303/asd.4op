//! The engine in the audio worklet. It hears of the sound and of what is played from the page.
//!
//! All memory is taken in [`Player::new`], before the first sound. After that nothing here allocates.

use crate::messages::{self, LENGTH};
use crate::overload::Overload;
use asd4op_engine::params::{PARAMS, position};
use asd4op_engine::{DrawnWaves, Engine, NUM_OPS, Patch, Rules, Transport};
use std::sync::Arc;

/// The most frames of a block. Browsers ask for 128.
pub const MOST_FRAMES: usize = 1024;

pub struct Player {
    engine: Engine,
    patch: Patch,
    sample_rate: f32,
    overload: Overload,
    transport: Transport,
    /// What the last block had: frames, and voices that sounded.
    frames: usize,
    voices: usize,
    /// The value of each parameter, in the order of the table. Written by the worklet.
    pub values: Vec<f32>,
    /// The tables of a drawn wave. Written by the worklet.
    pub tables: Vec<f32>,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Player {
    /// Plays a new sound until it hears of another.
    pub fn new(sample_rate: f32) -> Self {
        let drawn = Arc::new(DrawnWaves::default());
        let mut tables = Vec::new();
        for operator in 0..NUM_OPS {
            // Makes the memory for the tables that will come.
            drawn.set_levels(operator, &drawn.levels(operator));
            drawn.copy_tables(operator, &mut tables);
        }
        let mut player = Self {
            engine: Engine::with_drawn_waves(sample_rate, drawn),
            patch: Patch::default(),
            sample_rate,
            overload: Overload::default(),
            transport: Transport::default(),
            frames: 0,
            voices: 0,
            values: PARAMS.iter().map(|def| def.in_new_sound() as f32).collect(),
            tables,
            left: vec![0.0; MOST_FRAMES],
            right: vec![0.0; MOST_FRAMES],
        };
        player.take_values(Rules::NEWEST.number());
        player
    }

    /// The sound has new values, which are in [`Self::values`], and these rules.
    pub fn take_values(&mut self, rules: u32) {
        let values = &self.values;
        let value = |id| position(PARAMS, id).map_or(f64::NAN, |place| f64::from(values[place]));
        self.patch = Rules::from_number(rules).patch(value);
        self.overload.forget();
        self.follow_patch();
    }

    /// An operator has a new drawn wave, whose tables are in [`Self::tables`].
    pub fn take_tables(&mut self, operator: usize) {
        self.engine.drawn_waves().set_tables(operator, &self.tables);
    }

    pub fn play(&mut self, numbers: [f32; LENGTH]) {
        messages::play(numbers, &mut self.engine);
    }

    pub fn voices(&self) -> usize {
        self.voices
    }

    /// In beats per minute.
    pub fn set_tempo(&mut self, tempo: f64) {
        self.transport.tempo = Some(tempo).filter(|tempo| tempo.is_finite());
    }

    /// The last block took so many milliseconds. If the device is too slow for the notes, there will be
    /// fewer.
    pub fn took(&mut self, ms: f64) {
        let sound = self.frames as f64 / f64::from(self.sample_rate);
        self.overload.took(ms / 1000.0, sound, self.voices);
    }

    /// Makes the next frames, which are then in [`Self::left`] and [`Self::right`]. Does for each block
    /// what the plugin does in a host that has no song.
    pub fn render(&mut self, frames: usize) {
        let frames = frames.min(MOST_FRAMES);
        self.follow_patch();
        self.voices = self.engine.active_voices();
        self.frames = frames;
        self.engine.set_transport(&self.transport);
        self.engine
            .render_stereo(&mut self.left[..frames], &mut self.right[..frames]);
    }

    /// Gives the engine the sound, with no more voices than there is time for.
    fn follow_patch(&mut self) {
        let mut patch = self.patch;
        if let Some(most) = self.overload.most_notes()
            && most < patch.global.voices.into()
        {
            patch.global.voices = most as u8;
            if self.overload.is_late() {
                self.engine.limit_notes(most);
            }
        }
        self.engine.set_patch(&patch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays eight notes on a device that takes so many milliseconds for each voice in a block. Returns
    /// how many voices sound after some time.
    fn voices_left(ms: f64) -> usize {
        let mut player = Player::new(48_000.0);
        for key in 0..8 {
            player.engine.note_on(48 + key, 0.8);
        }
        for _ in 0..200 {
            player.render(128);
            player.took(ms * player.voices as f64);
        }
        player.voices
    }

    #[test]
    fn a_device_that_is_too_slow_plays_fewer_notes() {
        assert_eq!(voices_left(0.1), 8);
        // A block is 2.67 ms, of which the notes may take 1.73.
        assert_eq!(voices_left(0.8), 2);
        assert_eq!(voices_left(9.0), 1);
    }

    #[test]
    fn new_notes_do_not_exceed_what_there_is_time_for() {
        let mut player = Player::new(48_000.0);
        for block in 0..400 {
            if block % 20 == 0 {
                player.engine.note_on(40 + (block / 20) as u8, 0.8);
            }
            player.render(128);
            player.took(0.5 * player.voices as f64);
            // Three have time, and one more may be fading out.
            assert!(block < 100 || player.voices <= 4, "{}", player.voices);
        }
    }
}
