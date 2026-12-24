//! The modulation matrix: what the player does moves targets, by amounts the user sets.

use crate::{Offsets, Target};

/// How many targets each source can move.
pub const ROUTES: usize = 2;

/// How long the changes of a controller and of the matrix itself take to arrive. MIDI has few
/// steps, and each of them would be heard as a small click.
const GLIDE_S: f32 = 0.005;

/// What the player does that can move a target. In the order of the parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixSource {
    /// How hard the key was pressed, 0..=1.
    Velocity,
    /// How far the key is from middle C. Five octaves up is 1, five down -1.
    Key,
    /// The pressure on the held key or on the whole keyboard, whichever is more. 0..=1.
    Aftertouch,
    /// The pitch bend wheel, -1..=1.
    Bend,
    /// The modulation wheel, 0..=1.
    ModWheel,
}

impl MatrixSource {
    pub const COUNT: usize = 5;
    pub const ALL: [MatrixSource; Self::COUNT] = [
        MatrixSource::Velocity,
        MatrixSource::Key,
        MatrixSource::Aftertouch,
        MatrixSource::Bend,
        MatrixSource::ModWheel,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MatrixSource::Velocity => "velocity",
            MatrixSource::Key => "key",
            MatrixSource::Aftertouch => "aftertouch",
            MatrixSource::Bend => "bend",
            MatrixSource::ModWheel => "mod wheel",
        }
    }

    /// Whether it goes from -1 to 1, not only from 0.
    pub fn goes_both_ways(self) -> bool {
        match self {
            MatrixSource::Key | MatrixSource::Bend => true,
            MatrixSource::Velocity | MatrixSource::Aftertouch | MatrixSource::ModWheel => false,
        }
    }
}

/// Where a source leads, and how far a source at 1 moves the target there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Route {
    pub target: Target,
    /// -1..=1. 1 is the target's full scale.
    pub amount: f32,
}

/// The routes of every source, in the order of [`MatrixSource::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Matrix(pub [[Route; ROUTES]; MatrixSource::COUNT]);

const MIDDLE_C: f32 = 60.0;

/// How far a key is from middle C.
pub(crate) fn key_position(key: u8) -> f32 {
    const FULL_SCALE: f32 = 60.0;
    (f32::from(key) - MIDDLE_C) / FULL_SCALE
}

/// The same in octaves.
pub(crate) fn octaves_from_middle_c(key: u8) -> f32 {
    (f32::from(key) - MIDDLE_C) / 12.0
}

/// `value` within the limits. Not a number counts as 0.
pub(crate) fn limited(value: f32, lowest: f32, highest: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(lowest, highest)
    }
}

/// A value that runs along a straight line to where it is sent.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Glide {
    from: f32,
    to: f32,
    /// The samples of the whole way, and those that are left of it.
    length: u32,
    left: u32,
}

impl Glide {
    /// Resting at a value.
    pub(crate) fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            length: 0,
            left: 0,
        }
    }

    pub(crate) fn send(&mut self, to: f32, sample_rate: f32) {
        if to != self.to {
            let length = (GLIDE_S * sample_rate) as u32;
            *self = Self {
                from: self.after(0),
                to,
                length,
                left: length,
            };
        }
    }

    /// Runs from one value to another in so many samples; in none it is there at once.
    pub(crate) fn run(&mut self, from: f32, to: f32, length: u32) {
        *self = Self {
            from,
            to,
            length,
            left: length,
        };
    }

    /// The value so many samples from now.
    pub(crate) fn after(&self, samples: u32) -> f32 {
        let left = self.left.saturating_sub(samples);
        if left == 0 {
            return self.to;
        }
        self.to + (self.from - self.to) * (left as f32 / self.length as f32)
    }

    pub(crate) fn advance(&mut self, samples: u32) {
        self.left = self.left.saturating_sub(samples);
    }

    pub(crate) fn is_moving(&self) -> bool {
        self.left > 0
    }

    pub(crate) fn settle(&mut self) {
        self.left = 0;
    }
}

/// How far each source moves every target when it is at 1.
type Reach = [Offsets; MatrixSource::COUNT];

fn reach(matrix: &Matrix) -> Reach {
    matrix.0.map(|routes| {
        let mut offsets = Offsets::default();
        for route in routes {
            offsets.add(route.target, limited(route.amount, -1.0, 1.0));
        }
        offsets
    })
}

fn add(offsets: &mut Offsets, reach: &Reach, values: &[f32; MatrixSource::COUNT], share: f32) {
    for (reach, value) in reach.iter().zip(values) {
        if *value != 0.0 {
            offsets.add_share(reach, value * share);
        }
    }
}

/// What the voices share: the controllers that are not of one key, and the matrix as it sounds.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Controllers {
    pub(crate) aftertouch: Glide,
    pub(crate) bend: Glide,
    pub(crate) mod_wheel: Glide,
    /// A change of the matrix fades from the old one to the new one. So a source lets go of
    /// one target while it takes hold of another.
    old: Reach,
    new: Reach,
    fade: Glide,
}

impl Controllers {
    pub(crate) fn set_matrix(&mut self, matrix: &Matrix, sample_rate: f32) {
        let new = reach(matrix);
        if new == self.new {
            return;
        }
        if self.fade.is_moving() {
            let share = self.fade.after(0);
            for (old, new) in self.old.iter_mut().zip(&self.new) {
                let mut now = Offsets::default();
                now.add_share(old, 1.0 - share);
                now.add_share(new, share);
                *old = now;
            }
        } else {
            self.old = self.new;
        }
        self.new = new;
        self.fade = Glide::default();
        self.fade.send(1.0, sample_rate);
    }

    /// Adds what the sources, at these values, ask for so many samples from now.
    pub(crate) fn add_to(
        &self,
        offsets: &mut Offsets,
        values: &[f32; MatrixSource::COUNT],
        samples: u32,
    ) {
        let share = if self.fade.is_moving() {
            self.fade.after(samples)
        } else {
            1.0
        };
        add(offsets, &self.new, values, share);
        if share < 1.0 {
            add(offsets, &self.old, values, 1.0 - share);
        }
    }

    fn glides(&mut self) -> [&mut Glide; 4] {
        [
            &mut self.aftertouch,
            &mut self.bend,
            &mut self.mod_wheel,
            &mut self.fade,
        ]
    }

    pub(crate) fn are_moving(&self) -> bool {
        let glides = [self.aftertouch, self.bend, self.mod_wheel, self.fade];
        glides.iter().any(Glide::is_moving)
    }

    pub(crate) fn advance(&mut self, samples: u32) {
        for glide in self.glides() {
            glide.advance(samples);
        }
    }

    /// Lets everything arrive at once, for when nothing sounds.
    pub(crate) fn settle(&mut self) {
        for glide in self.glides() {
            glide.settle();
        }
    }
}
