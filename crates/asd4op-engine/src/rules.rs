//! By which rules a sound is played.
//!
//! A song that opens has to sound as it did when it was made. So a change of how the same values
//! sound does not take the place of the old way: it becomes a rule here, the old way stays, and
//! every sound carries the number of the rules it was made with. A new sound is made with the
//! newest.
//!
//! To change how something sounds:
//!
//! 1. Raise [`Rules::NEWEST`] by one, if a version with the number it has is already out. All changes
//!    of one version share a number.
//! 2. Add a question to [`Rules`], such as [`Rules::drive_is_clean`], that is answered with
//!    `self.0 >= ` the new number, and say in it what the older sounds keep.
//! 3. Ask it in the engine where the two ways part, and keep the old way as it is, to the last bit. A
//!    sound may get other rules while a note sounds, so the change must not click. A note that starts
//!    afterwards never goes on from one of other rules, except in legato. If a value of a parameter
//!    stands for something else, ask it where `params` makes patches and texts of values: whoever has
//!    a sound calls [`Rules::patch`], [`Rules::format_value`] and [`Rules::parse_value`] with its rules.
//! 4. In `tests/rules.rs`, test both ways and raise the number that a new sound has.
//!
//! Nothing else has to change: the plugin saves and loads any number, and `tests/releases.rs` there
//! compares the sounds of every release with what they were. A number never gets another meaning, and
//! no rule is taken away. Factory sounds keep their number until someone gives them a new one and
//! listens to them.

use crate::Target;

/// The number of the rules of a sound, which is saved with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules(u32);

impl Default for Rules {
    /// Those of a new sound.
    fn default() -> Self {
        Self::NEWEST
    }
}

impl Rules {
    /// Those of asd.4op 0.1.0, whose sounds have no number yet.
    pub const FIRST: Self = Self(0);
    /// Since the version after 0.1.0.
    pub const NEWEST: Self = Self(1);

    /// A number from a newer asd.4op plays by the newest rules there are here, and is kept.
    pub const fn from_number(number: u32) -> Self {
        Self(number)
    }

    pub const fn number(self) -> u32 {
        self.0
    }

    /// Whether sources move the volume by a share of the gain, from silence to twice as loud.
    ///
    /// Before 1 they are added to the linear gain, which they lead no further than 1, or than the knob
    /// if it is set above that. The same amount is more at a low gain than at a high one there.
    pub(crate) fn volume_moves_by_a_share(self) -> bool {
        self.0 >= 1
    }

    /// Whether sources lead a ratio as far as Coarse goes, which is 48.
    ///
    /// Before 1 they lead it no further than 16, or than Coarse if that is set above.
    pub(crate) fn ratios_move_past_16(self) -> bool {
        self.0 >= 1
    }

    /// Whether the times of the envelopes, and the LFO's fade in, go up to a minute.
    ///
    /// Before 1 they end at 20 s, and the upper half of their knobs has other times.
    pub(crate) fn envelopes_take_a_minute(self) -> bool {
        self.0 >= 1
    }

    /// Whether the stages of envelopes take exactly their time, however long it is and however far they
    /// go.
    ///
    /// Before 1 one that takes seconds, or goes almost nowhere, takes a little more or less, or does not
    /// end, by how the steps of its samples are rounded. So a loop may stop, and a note may sound for ever.
    pub(crate) fn stages_are_exact(self) -> bool {
        self.0 >= 1
    }

    /// Whether the filter's drive bends at twice the sample rate.
    ///
    /// Before 1 it bends each sample on its own, and the partials that this makes above half the
    /// sample rate fold back.
    pub(crate) fn drive_is_clean(self) -> bool {
        self.0 >= 1
    }

    /// Whether a wave has only the partials that have room where modulation makes its phase go
    /// fastest, at twice the sample rate if some would have none.
    ///
    /// Before 1 it has those that its pitch alone has room for, and under modulation they fold.
    /// Only upward FM, which came later, is followed there too.
    pub(crate) fn tables_follow_the_phase(self) -> bool {
        self.0 >= 1
    }

    /// Whether a note that starts its envelopes again on a voice that still sounds has its own velocity
    /// and levels from its first sample on, while what still sounds of the note before fades out.
    ///
    /// Before 1 the levels glide to those of the new note in 5 ms, and with the ladder or the saturation
    /// so does the volume. So a soft note after a hard one starts too loud, and a hard one after a soft one
    /// too soft. Without those two the volume jumps, also in the middle of what still sounds.
    pub(crate) fn notes_start_as_they_are_played(self) -> bool {
        self.0 >= 1
    }

    /// Whether a note that gives way to a newer one before its first sample is dropped.
    ///
    /// Before 1 it fades out like one that has been heard, and adds up with the newer one.
    pub(crate) fn unheard_notes_are_dropped(self) -> bool {
        self.0 >= 1
    }

    /// Whether a filter without ladder and saturation rings out when the operators of a note are through.
    ///
    /// Before 1 what it still holds is thrown away within a sample, which clicks.
    pub(crate) fn filters_ring_out(self) -> bool {
        self.0 >= 1
    }

    /// Where an offset moves a target's value `base`, as [`Target::moved`], which knows the first
    /// rules only.
    pub fn moved(self, target: Target, base: f32, offset: f32) -> f32 {
        if target == Target::Volume && self.volume_moves_by_a_share() {
            // Unmoved it stays exactly as it is.
            base * (1.0 + offset).clamp(0.0, 2.0)
        } else if target.is_ratio() && self.ratios_move_past_16() {
            target.moved_ratio(base, offset)
        } else {
            target.moved(base, offset)
        }
    }

    /// The offset that moves the value `base` to another one, the other way of [`Self::moved`].
    pub(crate) fn offset_between(self, target: Target, base: f64, to: f64) -> f64 {
        if target == Target::Volume && self.volume_moves_by_a_share() {
            to / base - 1.0
        } else {
            target.offset_between(base, to)
        }
    }
}
