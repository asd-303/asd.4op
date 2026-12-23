//! Ways of playing: how many voices notes get, and how the pitch goes from one note to the next.

/// How notes are given voices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceMode {
    /// Each note a voice of its own.
    #[default]
    Poly,
    /// One voice; each new note starts its envelopes again.
    Mono,
    /// One voice; a note played while another is held only changes the pitch, and the
    /// envelopes run on.
    Legato,
}

impl VoiceMode {
    pub const ALL: [VoiceMode; 3] = [VoiceMode::Poly, VoiceMode::Mono, VoiceMode::Legato];

    /// The mode a number stands for. Hosts may send fractional or out-of-range values.
    pub fn from_step(step: f64) -> Self {
        Self::ALL[step.round().clamp(0.0, 2.0) as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            VoiceMode::Poly => "poly",
            VoiceMode::Mono => "mono",
            VoiceMode::Legato => "legato",
        }
    }
}

/// How notes are played.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playing {
    pub mode: VoiceMode,
    /// How long the pitch takes from one note to the next, whatever the interval. 0 jumps.
    pub glide_s: f32,
    /// Glide between every two notes, not only between notes that overlap.
    pub glide_always: bool,
}

impl Playing {
    /// Whether a new note glides, `overlapping` whether another key was held when it began.
    pub(crate) fn glides(&self, overlapping: bool) -> bool {
        self.glide_s > 0.0 && (overlapping || self.glide_always)
    }

    /// The samples a glide takes.
    pub(crate) fn glide_samples(&self, sample_rate: f32) -> u32 {
        (self.glide_s * sample_rate).round() as u32
    }
}

/// The keys that are held, in the order they were pressed, with how hard. A solo voice goes
/// back to the newest of them when the key it plays goes up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeldKeys {
    keys: [(u8, f32); Self::ROOM],
    count: usize,
}

impl Default for HeldKeys {
    fn default() -> Self {
        Self {
            keys: [(0, 0.0); Self::ROOM],
            count: 0,
        }
    }
}

impl HeldKeys {
    /// Every MIDI key at once.
    const ROOM: usize = 128;

    pub(crate) fn press(&mut self, key: u8, velocity: f32) {
        self.release(key);
        if self.count == Self::ROOM {
            // More keys than there are: forget the oldest.
            self.keys.copy_within(1.., 0);
            self.count -= 1;
        }
        self.keys[self.count] = (key, velocity);
        self.count += 1;
    }

    pub(crate) fn release(&mut self, key: u8) {
        if let Some(place) = self.held().iter().position(|(held, _)| *held == key) {
            self.keys.copy_within(place + 1..self.count, place);
            self.count -= 1;
        }
    }

    /// The newest held key and how hard it was pressed.
    pub(crate) fn newest(&self) -> Option<(u8, f32)> {
        self.held().last().copied()
    }

    /// Whether a key other than this one is held.
    pub(crate) fn any_but(&self, key: u8) -> bool {
        self.held().iter().any(|(held, _)| *held != key)
    }

    pub(crate) fn clear(&mut self) {
        self.count = 0;
    }

    fn held(&self) -> &[(u8, f32)] {
        &self.keys[..self.count]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_held_key_comes_back_when_newer_ones_go_up() {
        let mut keys = HeldKeys::default();
        assert_eq!(keys.newest(), None);
        keys.press(60, 0.5);
        keys.press(64, 0.6);
        keys.press(67, 0.7);
        keys.release(64);
        assert_eq!(keys.newest(), Some((67, 0.7)));
        keys.release(67);
        assert_eq!(keys.newest(), Some((60, 0.5)));
        // Pressed again without going up in between: it is the newest once.
        keys.press(72, 1.0);
        keys.press(60, 0.9);
        keys.release(60);
        assert_eq!(keys.newest(), Some((72, 1.0)));
        keys.release(72);
        assert_eq!(keys.newest(), None);
    }

    #[test]
    fn more_keys_than_there_are_forget_the_oldest() {
        let mut keys = HeldKeys::default();
        for key in 0..=255 {
            keys.press(key, 1.0);
        }
        assert_eq!(keys.newest(), Some((255, 1.0)));
        for key in (128..=255).rev() {
            keys.release(key);
        }
        assert_eq!(keys.newest(), None);
    }
}
