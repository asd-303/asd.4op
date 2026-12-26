//! The drawn waves of the operators: the levels and phases of their partials, and the tables made from
//! them.
//!
//! Both are set on any thread but the audio thread, which builds the tables there. The audio
//! thread takes the newest tables when it is ready for them, without waiting and without
//! allocating, and fades from the ones before so that the change does not click.
//!
//! Each operator has four sets of tables. The audio thread holds two: the one it plays and the
//! one it fades from. The thread that sets levels holds one to write into. The fourth lies
//! between them: the newest, or the one the audio thread gave back. Handing one over is swapping
//! its number with the one between, so neither side ever touches a set that the other holds.

use crate::NUM_OPS;
use crate::wave::{self, Bank, Levels, MAX_PARTIALS, Phases, Series};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};

/// Set on the number between the two sides while the set it names is newer than the one played.
const NEWER: u8 = 4;
const SETS: usize = 4;

/// The drawn waves of all operators, shared by the threads that set them, the audio thread, and
/// whoever saves them.
#[derive(Default)]
pub struct DrawnWaves {
    ops: [DrawnWave; NUM_OPS],
}

struct DrawnWave {
    writer: Mutex<Writer>,
    /// Made when the levels are set for the first time. Until then it plays [`SINE`].
    sets: OnceLock<[Box<[AtomicU32]>; SETS]>,
    between: AtomicU8,
    /// The audio thread's two sets.
    played: AtomicU8,
    faded_from: AtomicU8,
}

struct Writer {
    levels: Levels,
    phases: Phases,
    /// The set it writes into next.
    own: u8,
}

impl Default for DrawnWave {
    fn default() -> Self {
        Self {
            writer: Mutex::new(Writer {
                levels: wave::sine_levels(),
                phases: NO_PHASES,
                own: 3,
            }),
            sets: OnceLock::new(),
            between: AtomicU8::new(2),
            played: AtomicU8::new(0),
            faded_from: AtomicU8::new(1),
        }
    }
}

const NO_PHASES: Phases = [0.0; MAX_PARTIALS];

/// The tables of a drawn wave with only the first partial.
static SINE: LazyLock<Box<[AtomicU32]>> =
    LazyLock::new(|| atomic(&wave::sine_levels(), &NO_PHASES));

fn atomic(levels: &Levels, phases: &Phases) -> Box<[AtomicU32]> {
    let tables = wave::drawn_tables(levels, phases);
    tables.iter().map(|v| AtomicU32::new(v.to_bits())).collect()
}

impl DrawnWaves {
    /// Gives an operator new levels, and leaves the phases as they are. See [`Self::set_partials`].
    pub fn set_levels(&self, operator: usize, levels: &[f32]) {
        self.set_partials(operator, levels, &self.phases(operator));
    }

    /// Gives an operator new levels, limited to 0..=1, and phases in degrees, brought to 0..360.
    /// Builds its tables, so it is for any thread but the audio thread. Does nothing for an operator
    /// that does not exist.
    pub fn set_partials(&self, operator: usize, levels: &[f32], phases: &[f32]) {
        let Some(drawn) = self.ops.get(operator) else {
            return;
        };
        let levels = wave::limited(levels);
        let phases = wave::limited_phases(phases);
        let tables = wave::drawn_tables(&levels, &phases);
        let mut writer = drawn.lock();
        let sets = drawn
            .sets
            .get_or_init(|| std::array::from_fn(|_| atomic(&writer.levels, &writer.phases)));
        for (slot, value) in sets[usize::from(writer.own)].iter().zip(&tables) {
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        // Release: whoever takes the set sees what was written into it.
        let given_back = drawn.between.swap(writer.own | NEWER, Ordering::AcqRel);
        writer.own = given_back & !NEWER;
        writer.levels = levels;
        writer.phases = phases;
    }

    /// The levels of an operator's drawn wave, as last set.
    pub fn levels(&self, operator: usize) -> Levels {
        match self.ops.get(operator) {
            Some(drawn) => drawn.lock().levels,
            None => wave::sine_levels(),
        }
    }

    /// The phases of its partials, as last set.
    pub fn phases(&self, operator: usize) -> Phases {
        match self.ops.get(operator) {
            Some(drawn) => drawn.lock().phases,
            None => NO_PHASES,
        }
    }

    /// For the audio thread: plays the newest tables of an operator from now on, if there are
    /// newer ones than those it plays. Returns whether it does.
    pub(crate) fn take_newest(&self, operator: usize) -> bool {
        let drawn = &self.ops[operator];
        if drawn.sets.get().is_none() || drawn.between.load(Ordering::Relaxed) & NEWER == 0 {
            return false;
        }
        // The set faded from is no longer needed: it goes to the writer.
        let spare = drawn.faded_from.load(Ordering::Relaxed);
        // Acquire: sees what was written into the set it takes.
        let newest = drawn.between.swap(spare, Ordering::AcqRel) & !NEWER;
        let played = drawn.played.swap(newest, Ordering::Relaxed);
        drawn.faded_from.store(played, Ordering::Relaxed);
        true
    }

    /// For the audio thread: the operator's tables of one series, those it plays and those it
    /// fades from.
    pub(crate) fn banks(&self, operator: usize, series: Series) -> [Bank<'_>; 2] {
        let drawn = &self.ops[operator];
        let bank = |set: &AtomicU8| {
            let data: &[AtomicU32] = match drawn.sets.get() {
                Some(sets) => &sets[usize::from(set.load(Ordering::Relaxed))],
                None => &SINE,
            };
            Bank::drawn(data, series)
        };
        [bank(&drawn.played), bank(&drawn.faded_from)]
    }

    /// Makes what the audio thread may need, so that it does not have to.
    pub(crate) fn prepare() {
        LazyLock::force(&SINE);
    }
}

impl DrawnWave {
    fn lock(&self) -> MutexGuard<'_, Writer> {
        // A writer that panicked left whole levels and a whole set behind.
        self.writer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wave::{Bank, MAX_PARTIALS, read};

    fn first_value(waves: &DrawnWaves, which: usize) -> f32 {
        let bank: Bank = waves.banks(0, Series::All)[which];
        read(bank.table(bank.place(MAX_PARTIALS)), 0.25)
    }

    #[test]
    fn the_audio_thread_plays_new_levels_once_it_takes_them() {
        let waves = DrawnWaves::default();
        assert!(!waves.take_newest(0));
        assert!((first_value(&waves, 0) - 1.0).abs() < 1e-3);

        let mut half = wave::sine_levels();
        half[0] = 0.5;
        waves.set_levels(0, &half);
        assert_eq!(waves.levels(0), half);
        // Not before it takes them.
        assert!((first_value(&waves, 0) - 1.0).abs() < 1e-3);
        assert!(waves.take_newest(0));
        assert!((first_value(&waves, 0) - 0.5).abs() < 1e-3);
        assert!((first_value(&waves, 1) - 1.0).abs() < 1e-3);
        assert!(!waves.take_newest(0));
    }

    #[test]
    fn a_set_that_the_audio_thread_holds_is_never_written() {
        let waves = DrawnWaves::default();
        // Makes the sets, which the audio thread plays from then on.
        waves.set_levels(0, &wave::sine_levels());
        waves.take_newest(0);
        let level = |n: usize| {
            let mut levels = [0.0; MAX_PARTIALS];
            levels[0] = n as f32 / 100.0;
            levels
        };
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for n in 0..=100 {
                    waves.set_levels(0, &level(n));
                }
            });
            let held = || [first_value(&waves, 0), first_value(&waves, 1)];
            let mut taken = held();
            while !writer.is_finished() {
                if waves.take_newest(0) {
                    // It fades from what it played.
                    assert_eq!(first_value(&waves, 1), taken[0]);
                    taken = held();
                }
                assert_eq!(held(), taken);
            }
        });
        waves.take_newest(0);
        assert!((first_value(&waves, 0) - 1.0).abs() < 1e-3);
    }
}
