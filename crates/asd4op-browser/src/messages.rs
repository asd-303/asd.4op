//! What is played, on its way from the page to the audio worklet: three numbers for each thing.

use asd4op_instrument::screen_keyboard::Playable;

/// Numbers of one thing that is played: which it is, a key, and a velocity, pressure or position.
pub const LENGTH: usize = 3;

const NOTE_ON: u8 = 0;
const NOTE_OFF: u8 = 1;
const BEND: u8 = 2;
const MOD_WHEEL: u8 = 3;
const AFTERTOUCH: u8 = 4;
const KEY_AFTERTOUCH: u8 = 5;
const RESET_CONTROLLERS: u8 = 6;
const RELEASE_ALL: u8 = 7;
const RESET: u8 = 8;

/// Writes down what is played.
#[derive(Default)]
pub struct Outbox(Vec<f32>);

impl Outbox {
    pub fn numbers(&self) -> &[f32] {
        &self.0
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn push(&mut self, what: u8, key: u8, value: f32) {
        self.0.extend([what.into(), key.into(), value]);
    }
}

impl Playable for Outbox {
    fn note_on(&mut self, key: u8, velocity: f32) {
        self.push(NOTE_ON, key, velocity);
    }

    fn note_off(&mut self, key: u8) {
        self.push(NOTE_OFF, key, 0.0);
    }

    fn bend(&mut self, position: f32) {
        self.push(BEND, 0, position);
    }

    fn mod_wheel(&mut self, position: f32) {
        self.push(MOD_WHEEL, 0, position);
    }

    fn aftertouch(&mut self, pressure: f32) {
        self.push(AFTERTOUCH, 0, pressure);
    }

    fn key_aftertouch(&mut self, key: u8, pressure: f32) {
        self.push(KEY_AFTERTOUCH, key, pressure);
    }

    fn reset_controllers(&mut self) {
        self.push(RESET_CONTROLLERS, 0, 0.0);
    }

    fn release_all(&mut self) {
        self.push(RELEASE_ALL, 0, 0.0);
    }

    fn reset(&mut self) {
        self.push(RESET, 0, 0.0);
    }
}

/// Plays one thing that an [`Outbox`] wrote down.
pub fn play([what, key, value]: [f32; LENGTH], engine: &mut impl Playable) {
    let key = key as u8;
    match what as u8 {
        NOTE_ON => engine.note_on(key, value),
        NOTE_OFF => engine.note_off(key),
        BEND => engine.bend(value),
        MOD_WHEEL => engine.mod_wheel(value),
        AFTERTOUCH => engine.aftertouch(value),
        KEY_AFTERTOUCH => engine.key_aftertouch(key, value),
        RESET_CONTROLLERS => engine.reset_controllers(),
        RELEASE_ALL => engine.release_all(),
        RESET => engine.reset(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_down_is_played() {
        let mut written = Outbox::default();
        written.note_on(60, 0.5);
        written.note_off(127);
        written.bend(-1.0);
        written.mod_wheel(0.25);
        written.aftertouch(0.75);
        written.key_aftertouch(3, 1.0);
        written.reset_controllers();
        written.release_all();
        written.reset();
        let mut played = Outbox::default();
        for numbers in written.numbers().as_chunks().0 {
            play(*numbers, &mut played);
        }
        assert_eq!(played.numbers().len(), 9 * LENGTH);
        assert_eq!(played.numbers(), written.numbers());
    }
}
