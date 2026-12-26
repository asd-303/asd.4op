//! The engine in the audio worklet. It hears of the sound and of what is played from the page.
//!
//! All memory is taken in [`Player::new`], before the first sound. After that nothing here allocates.

use crate::messages::{self, LENGTH};
use asd4op_engine::params::{PARAMS, position};
use asd4op_engine::{DrawnWaves, Engine, NUM_OPS, Patch, Rules, Transport};
use std::sync::Arc;

/// The most frames of a block. Browsers ask for 128.
pub const MOST_FRAMES: usize = 1024;

pub struct Player {
    engine: Engine,
    patch: Patch,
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
        self.engine.set_patch(&self.patch);
    }

    /// An operator has a new drawn wave, whose tables are in [`Self::tables`].
    pub fn take_tables(&mut self, operator: usize) {
        self.engine.drawn_waves().set_tables(operator, &self.tables);
    }

    pub fn play(&mut self, numbers: [f32; LENGTH]) {
        messages::play(numbers, &mut self.engine);
    }

    /// Makes the next frames, which are then in [`Self::left`] and [`Self::right`]. Does for each block
    /// what the plugin does in a host that has no song.
    pub fn render(&mut self, frames: usize) {
        let frames = frames.min(MOST_FRAMES);
        self.engine.set_patch(&self.patch);
        self.engine.set_transport(&Transport::default());
        self.engine
            .render_stereo(&mut self.left[..frames], &mut self.right[..frames]);
    }
}
