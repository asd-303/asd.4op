//! Parameters as a plugin's author writes them: a table of numbers and names, and what the values mean.

/// A parameter.
#[derive(Clone, Copy)]
pub struct Param {
    /// Saved in songs and known to hosts, so it never changes.
    pub id: u32,
    pub name: &'static str,
    /// What it belongs to, for hosts that list parameters in groups. May be empty.
    pub group: &'static str,
    /// Hosts may keep automation as a share of the range, so that never changes either.
    pub min: f64,
    pub max: f64,
    /// Only whole values have a meaning. Hosts show a list or a notched knob, but may still send others.
    pub steps: bool,
    /// The value for a state that was saved without this parameter, which leaves everything as it was. So
    /// it never changes.
    pub absent: f64,
    /// The value in a new plugin, and the one that hosts and screens go back to.
    pub new: f64,
    pub meaning: &'static dyn Meaning,
}

impl Param {
    /// Clamps into the range; a value that is no number, or infinite, becomes [`Self::absent`].
    pub fn sanitize(&self, value: f64) -> f64 {
        if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.absent
        }
    }
}

/// What the values of a parameter mean to the user. `meanings` has some that are ready; a plugin may
/// write others.
///
/// `rules` is the number of the rules that the values go by, for a meaning that changed with them.
pub trait Meaning: Sync {
    /// A value as a text. Not for the audio thread.
    fn text(&self, value: f64, rules: u32) -> String;

    /// The value a text stands for, or `None` if it is none. It may lie outside the range. Understands
    /// at least what [`Self::text`] writes.
    fn parse(&self, text: &str, rules: u32) -> Option<f64>;
}

/// The parameters of a plugin, in the order they were released. New ones go at the end, whatever their
/// ids: some hosts of Audio Units are said to keep automation by the place in this list.
///
/// A mistake in a table is found while it is compiled, if it is a constant or a static:
///
/// ```
/// # use plug_core::{Param, Table, meanings::Percent};
/// # const fn param(id: u32, absent: f64, new: f64) -> Param {
/// #     let (min, max) = (0.0, 1.0);
/// #     Param { id, name: "", group: "", min, max, steps: false, absent, new, meaning: &Percent }
/// # }
/// static TABLE: Table = Table::new(&[param(7, 0.0, 1.0), param(2, 0.0, 1.0)]);
/// ```
///
/// An id that is there twice:
///
/// ```compile_fail,E0080
/// # use plug_core::{Param, Table, meanings::Percent};
/// # const fn param(id: u32, absent: f64, new: f64) -> Param {
/// #     let (min, max) = (0.0, 1.0);
/// #     Param { id, name: "", group: "", min, max, steps: false, absent, new, meaning: &Percent }
/// # }
/// static TABLE: Table = Table::new(&[param(7, 0.0, 1.0), param(7, 0.0, 1.0)]);
/// ```
///
/// An id that is not below 2³¹. VST3 has no more bits for it:
///
/// ```compile_fail,E0080
/// # use plug_core::{Param, Table, meanings::Percent};
/// # const fn param(id: u32, absent: f64, new: f64) -> Param {
/// #     let (min, max) = (0.0, 1.0);
/// #     Param { id, name: "", group: "", min, max, steps: false, absent, new, meaning: &Percent }
/// # }
/// static TABLE: Table = Table::new(&[param(7, 0.0, 1.0), param(1 << 31, 0.0, 1.0)]);
/// ```
///
/// A value for states without the parameter that is out of its range:
///
/// ```compile_fail,E0080
/// # use plug_core::{Param, Table, meanings::Percent};
/// # const fn param(id: u32, absent: f64, new: f64) -> Param {
/// #     let (min, max) = (0.0, 1.0);
/// #     Param { id, name: "", group: "", min, max, steps: false, absent, new, meaning: &Percent }
/// # }
/// static TABLE: Table = Table::new(&[param(7, 0.0, 1.0), param(2, 1.5, 1.0)]);
/// ```
///
/// A value for a new plugin that is:
///
/// ```compile_fail,E0080
/// # use plug_core::{Param, Table, meanings::Percent};
/// # const fn param(id: u32, absent: f64, new: f64) -> Param {
/// #     let (min, max) = (0.0, 1.0);
/// #     Param { id, name: "", group: "", min, max, steps: false, absent, new, meaning: &Percent }
/// # }
/// static TABLE: Table = Table::new(&[param(7, 0.0, 1.0), param(2, 0.0, -0.5)]);
/// ```
#[derive(Clone, Copy)]
pub struct Table(&'static [Param]);

impl Table {
    /// # Panics
    /// If an id is there twice or not below 2³¹, or if a range is not finite or lacks the parameter's
    /// own values.
    pub const fn new(params: &'static [Param]) -> Self {
        let mut n = 0;
        while n < params.len() {
            let Param {
                id,
                min,
                max,
                absent,
                new,
                ..
            } = params[n];
            let mut before = 0;
            while before < n {
                assert!(params[before].id != id, "an id is there twice");
                before += 1;
            }
            assert!(id < 1 << 31, "an id is not below 2^31");
            assert!(min.is_finite() && max.is_finite(), "a range without end");
            assert!(min <= absent && absent <= max, "`absent` is out of range");
            assert!(min <= new && new <= max, "`new` is out of range");
            n += 1;
        }
        Self(params)
    }

    pub const fn params(self) -> &'static [Param] {
        self.0
    }
}
