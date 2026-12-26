//! How many notes a slow device can play. The page asks how long the engine took and plays fewer notes
//! than the sound allows before the time runs out, as a block that is late is heard as a crack.

/// The share of the time there is that the notes may take. The rest is for what else the device does.
const MOST_LOAD: f64 = 0.65;
/// Beyond this share the sound is about to crack.
const LATE: f64 = 0.85;
/// How much an earlier measurement counts beside a new one. The page's clock only knows whole
/// milliseconds, so it takes several.
const MEMORY: f64 = 0.7;
/// A measurement ends after so many seconds of sound, or after so many of work if that comes first: a
/// device that is far too slow has to be relieved at once.
const SOUND: f64 = 0.08;
const WORK: f64 = 0.016;

/// Learns from every block what a note costs.
#[derive(Default)]
pub struct Overload {
    /// Of the measurement that goes on, in seconds: the sound made, that times its voices, and the work.
    sound: f64,
    voices: f64,
    work: f64,
    /// The last two over the measurements before.
    past: Option<(f64, f64)>,
    /// The last measurement took more time than there was, or nearly.
    is_late: bool,
}

impl Overload {
    /// The engine took `work` seconds for `sound` seconds with so many voices.
    pub fn took(&mut self, work: f64, sound: f64, voices: usize) {
        if voices == 0 {
            self.is_late = false;
            return;
        }
        self.sound += sound;
        self.voices += sound * voices as f64;
        self.work += work.max(0.0);
        if self.sound >= SOUND || self.work >= WORK {
            self.is_late = self.work > LATE * self.sound;
            let (voices, work) = self.past.unwrap_or_default();
            self.past = Some((MEMORY * voices + self.voices, MEMORY * work + self.work));
            (self.sound, self.voices, self.work) = (0.0, 0.0, 0.0);
        }
    }

    /// Another sound, whose notes cost something else. How many are played at first is as for the one
    /// before.
    pub fn forget(&mut self) {
        // So little that the next measurement decides.
        self.past = self.past.map(|(voices, work)| (0.01 * voices, 0.01 * work));
        self.is_late = false;
    }

    /// Whether those that sound are too many already, and some have to go. A browser needs a moment until it
    /// runs the engine at full speed, and as long as nothing is late no note has to pay for that.
    pub fn is_late(&self) -> bool {
        self.is_late
    }

    /// How many notes there is time for, at least one, or `None` before anything is known.
    pub fn most_notes(&self) -> Option<usize> {
        let (voices, work) = self.past?;
        Some(((MOST_LOAD * voices / work.max(1e-9)) as usize).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: f64 = 128.0 / 48_000.0;

    /// Plays so many blocks on a device where a voice takes `cost` of the time there is, whose clock
    /// knows whole milliseconds. Returns the seconds of sound that came too late and the voices at the end.
    fn play(overload: &mut Overload, cost: f64, wanted: usize, blocks: usize) -> (f64, usize) {
        let (mut late, mut clock) = (0.0, 0.0f64);
        // Pressed now, one after the other.
        let mut voices = overload
            .most_notes()
            .map_or(wanted, |most| wanted.min(most));
        for _ in 0..blocks {
            voices = overload
                .most_notes()
                .map_or(wanted, |most| wanted.min(most));
            let work = cost * voices as f64 * BLOCK;
            let ms = |time: f64| (1000.0 * time).floor() / 1000.0;
            let measured = ms(clock + work) - ms(clock);
            // The next block begins on time, or as soon as this one is done.
            clock += work.max(BLOCK);
            late += (work - BLOCK).max(0.0);
            overload.took(measured, BLOCK, voices);
        }
        (late, voices)
    }

    #[test]
    fn a_fast_device_plays_all_notes() {
        let (late, voices) = play(&mut Overload::default(), 0.03, 16, 4000);
        assert_eq!((late, voices), (0.0, 16));
    }

    #[test]
    fn a_slow_device_plays_as_many_as_it_has_time_for() {
        // Four of these would take 96 % of the time, and eight nearly twice what there is.
        let mut overload = Overload::default();
        let (late, voices) = play(&mut overload, 0.24, 8, 400);
        assert!(late < 0.02, "{late}");
        assert_eq!(voices, 2);
        assert_eq!(play(&mut overload, 0.24, 8, 4000), (0.0, 2));
    }

    #[test]
    fn a_cheaper_sound_gets_its_notes_back() {
        let mut overload = Overload::default();
        play(&mut overload, 0.3, 8, 400);
        overload.forget();
        let (late, voices) = play(&mut overload, 0.02, 8, 400);
        assert_eq!((late, voices), (0.0, 8));
    }

    #[test]
    fn one_note_is_always_played() {
        let mut overload = Overload::default();
        assert_eq!(play(&mut overload, 5.0, 4, 100).1, 1);
    }
}
