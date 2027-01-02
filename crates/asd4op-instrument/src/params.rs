//! asd.4op's parameters and the rest of its sound: what the window, the host and the engine share, and
//! the state saved in projects.
//!
//! The table itself, and the texts of its values, are the engine crate's, shared with the
//! screen; here it becomes the one that `plug-core` keeps the values of. A parameter's CLAP id is its id
//! there. Hosts count through the table by index instead, in the order the parameters were released.

use crate::drawn_levels::{self, AllLevels};
use crate::drawn_phases::{self, AllPhases};
use crate::preset_name::SharedPresetName;
use crate::screen_keyboard::SharedKeyboard;
use crate::selection::SharedSelection;
pub use asd4op_engine::params::*;
use asd4op_engine::{DrawnWaves, Patch, Rules};
use plug_core::{Letters, Meaning, Param, ParamValues, Table};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

/// The synth's first name. It is at the start of every sound and project saved so far, so it stays.
const LETTERS: Letters = *b"OPAL";

// Checked while compiling, like the rest of the table in the engine: a sound that lacks a parameter
// takes its default.
const _: () = {
    let mut n = 0;
    while n < PARAMS.len() {
        assert!(PARAMS[n].min <= PARAMS[n].default && PARAMS[n].default <= PARAMS[n].max);
        n += 1;
    }
};

/// What the values of a parameter mean, which the engine knows by this.
struct Shown(Kind);

impl Meaning for Shown {
    fn text(&self, value: f64, rules: u32) -> String {
        Rules::from_number(rules).format_value(self.0, value)
    }

    fn parse(&self, text: &str, rules: u32) -> Option<f64> {
        Rules::from_number(rules).parse_value(self.0, text)
    }
}

/// The ids of the parameters that came after 0.2.0, in the order they were released. Until then that was
/// the order of the ids. Only ever add at the end: `asd4op-clap/tests/parameter_order.rs` holds the rest.
const ADDED: &[usize] = &[];

/// asd.4op's own table, which is that of the engine in the order of release, and the same for
/// `plug-core`. Made once for all that are open.
static TABLE: LazyLock<(&[ParamDef], Table)> = LazyLock::new(|| {
    let table = in_order_of_release(PARAMS, ADDED).leak();
    (table, translated(table))
});

/// A table with the parameters of these ids at the end, in the order they are given.
fn in_order_of_release(table: &[ParamDef], added: &[usize]) -> Vec<ParamDef> {
    let mut table = table.to_vec();
    table.sort_by_key(|def| {
        added
            .iter()
            .position(|id| *id == def.id)
            .map_or(0, |n| n + 1)
    });
    table
}

/// A table of the engine for `plug-core`. It stays in memory for good.
fn translated(table: &[ParamDef]) -> Table {
    let meanings: Vec<Shown> = table.iter().map(|def| Shown(def.shown_as)).collect();
    let params: Vec<Param> = table
        .iter()
        .zip(meanings.leak())
        .map(|(def, meaning)| Param {
            id: number(def.id),
            name: def.name,
            group: def.module,
            min: def.min,
            max: def.max,
            steps: def.kind.is_stepped(),
            absent: def.default,
            new: def.in_new_sound(),
            meaning,
        })
        .collect();
    Table::new(params.leak())
}

/// An id as `plug-core` has it. One that is too large for that is none.
fn number(id: usize) -> u32 {
    u32::try_from(id).unwrap_or(u32::MAX)
}

/// A saved sound: the values in the order of the table, the drawn waves, and the rules it sounds
/// by.
pub(crate) struct Sound {
    pub(crate) values: Vec<f64>,
    pub(crate) drawn: AllLevels,
    pub(crate) phases: AllPhases,
    pub(crate) rules: Rules,
}

impl Sound {
    /// Whether all of it is the same, with the precision it is saved in.
    pub(crate) fn is_same(&self, other: &Sound) -> bool {
        let [own, others] = [self, other].map(|sound| sound.values.iter().map(|v| *v as f32));
        self.rules == other.rules
            && self.drawn == other.drawn
            && self.phases == other.phases
            && own.eq(others)
    }
}

/// Current parameter values, readable and writable from any thread.
pub struct Params {
    table: &'static [ParamDef],
    /// Their values, and the rules the sound goes by, for whoever knows nothing of the sound.
    pub values: ParamValues,
    /// No parameter, and not in [`Self::save`]. It is here because the window and the project
    /// share it in the same way as the values.
    pub selection: SharedSelection,
    /// Shared like the selection, and no parameter either.
    pub preset: SharedPresetName,
    /// What is played on the screen. No part of the project.
    pub keyboard: SharedKeyboard,
    /// The levels and phases of the drawn waves, which are part of the sound but no parameters: a
    /// host could not show or automate 256 levels in a useful way.
    drawn: Arc<DrawnWaves>,
    /// The user has changed drawn levels, or the rules with the whole sound, since the host was last
    /// told. Hosts learn of changed values from the values, but of these only when told that the state
    /// changed.
    drawing_unreported: AtomicBool,
    /// The user has replaced the sound with one of other rules since the host was last told that the
    /// same values have other texts.
    texts_unreported: AtomicBool,
}

impl Default for Params {
    fn default() -> Self {
        let (table, translated) = *TABLE;
        Self::with(table, translated)
    }
}

impl Params {
    /// The parameters of a table, in the order of release, which has to contain those
    /// of [`PARAMS`] that the sound is made from. All as in a new sound. Each call keeps some memory for
    /// good, which [`Self::default`] does not.
    pub fn of(table: &'static [ParamDef]) -> Self {
        Self::with(table, translated(table))
    }

    fn with(table: &'static [ParamDef], translated: Table) -> Self {
        Self {
            table,
            values: ParamValues::new(translated, Rules::NEWEST.number()),
            selection: SharedSelection::default(),
            preset: SharedPresetName::default(),
            keyboard: SharedKeyboard::default(),
            drawn: Arc::default(),
            drawing_unreported: AtomicBool::new(false),
            texts_unreported: AtomicBool::new(false),
        }
    }

    /// The drawn waves, which the engine plays and the screen shows and changes.
    pub fn drawn_waves(&self) -> &Arc<DrawnWaves> {
        &self.drawn
    }

    /// The user has finished a change of drawn levels, from any thread: one step of the sound
    /// for the host to save and to undo.
    pub fn drawing_done(&self) {
        self.drawing_unreported.store(true, Ordering::Relaxed);
    }

    /// Whether drawn levels have changed since the last call. For the main thread, which tells
    /// the host.
    pub fn take_drawing_done(&self) -> bool {
        self.drawing_unreported.swap(false, Ordering::Relaxed)
    }

    /// Whether values have other texts since the last call. For the main thread, as above.
    pub fn take_texts_changed(&self) -> bool {
        self.texts_unreported.swap(false, Ordering::Relaxed)
    }

    /// Returns whether any levels or phases changed.
    fn set_drawn(&self, sound: &Sound) -> bool {
        let mut changed = false;
        for (operator, (levels, phases)) in sound.drawn.iter().zip(&sound.phases).enumerate() {
            // Most sounds leave them as they are, and their tables need not be made again.
            if self.drawn.levels(operator) != *levels || self.drawn.phases(operator) != *phases {
                self.drawn.set_partials(operator, levels, phases);
                changed = true;
            }
        }
        changed
    }

    /// The user replaces the whole sound with a saved one.
    pub(crate) fn take(&self, sound: &Sound) {
        let changes_rules = self.rules() != sound.rules;
        self.edit_all(&sound.values, sound.rules);
        if self.set_drawn(sound) || changes_rules {
            self.drawing_done();
        }
        if changes_rules {
            self.texts_unreported.store(true, Ordering::Relaxed);
        }
    }

    /// The levels of every operator's drawn wave.
    pub(crate) fn all_drawn(&self) -> AllLevels {
        std::array::from_fn(|operator| self.drawn.levels(operator))
    }

    /// The phases of their partials.
    pub(crate) fn all_phases(&self) -> AllPhases {
        std::array::from_fn(|operator| self.drawn.phases(operator))
    }

    /// In the order of release.
    pub fn table(&self) -> &'static [ParamDef] {
        self.table
    }

    /// The value of a parameter.
    ///
    /// # Panics
    /// If there is no parameter with this id.
    pub fn get(&self, id: usize) -> f64 {
        match self.values.get(number(id)) {
            Some(value) => value,
            None => panic!("no parameter has the id {id}"),
        }
    }

    /// Where the parameter with an id is in the table, if there is one.
    pub fn position(&self, id: usize) -> Option<usize> {
        self.values.position(number(id))
    }

    /// Every value, in the order of the table.
    pub fn all(&self) -> impl Iterator<Item = f64> {
        self.values.all()
    }

    /// A value from the host, clamped to the parameter's range; unknown ids are ignored.
    pub fn set(&self, id: usize, value: f64) {
        self.values.set(number(id), value);
    }

    /// The user grabs a control, as [`ParamValues::begin_edit`].
    pub fn begin_edit(&self, id: usize) {
        self.values.begin_edit(number(id));
    }

    /// The user gives a parameter a new value, as [`ParamValues::edit`].
    pub fn edit(&self, id: usize, value: f64) {
        self.values.edit(number(id), value);
    }

    /// The user lets go of a control.
    pub fn end_edit(&self, id: usize) {
        self.values.end_edit(number(id));
    }

    /// The user replaces every value and the rules, as [`ParamValues::edit_all`].
    pub fn edit_all(&self, values: &[f64], rules: Rules) {
        self.values.edit_all(values, rules.number());
    }

    /// The engine's patch. Called on the audio thread, so it only reads atomics.
    pub fn patch(&self) -> Patch {
        self.rules().patch(|id| self.get(id))
    }

    /// The patch, or `None` while another thread replaces all of the sound. It would be a mixture
    /// of both then. Never waits.
    pub fn whole_patch(&self) -> Option<Patch> {
        self.values.whole(|| self.patch())
    }

    /// The rules that the sound sounds by.
    pub fn rules(&self) -> Rules {
        Rules::from_number(self.values.rules())
    }

    /// The sound of a new asd.4op.
    pub(crate) fn new_sound(&self) -> Sound {
        Sound {
            values: self.table.iter().map(ParamDef::in_new_sound).collect(),
            drawn: drawn_levels::untouched(),
            phases: drawn_phases::NONE,
            rules: Rules::NEWEST,
        }
    }

    /// The sound as it is now.
    pub(crate) fn sound(&self) -> Sound {
        Sound {
            values: self.all().collect(),
            drawn: self.all_drawn(),
            phases: self.all_phases(),
            rules: self.rules(),
        }
    }

    // The format is that of `plug-core`. After the parameters come the parts of the sound, which are the
    // drawn waves and the rules, and in a project those of what is none. Each part is left out while it
    // has nothing to say, so a sound is saved as it was before the part existed.

    /// The sound alone.
    pub fn save(&self) -> Vec<u8> {
        let mut parts = drawn_levels::part(&self.all_drawn());
        parts.extend(drawn_phases::part(&self.all_phases()));
        self.values.save(LETTERS, &parts)
    }

    /// Replaces every value with the state's, or the default where the state has none, and the
    /// drawn waves likewise. All of the sound is checked before anything is written, so a bad
    /// one changes nothing. Returns the parts that follow the sound.
    pub fn load<'a>(&self, data: &'a [u8]) -> Result<&'a [u8], &'static str> {
        let (sound, rest) = self.parse(data)?;
        self.values.load(&sound.values, sound.rules.number());
        self.set_drawn(&sound);
        Ok(rest)
    }

    /// The sound in a state, without taking it on.
    pub(crate) fn sound_of(&self, data: &[u8]) -> Result<Sound, &'static str> {
        Ok(self.parse(data)?.0)
    }

    fn parse<'a>(&self, data: &'a [u8]) -> Result<(Sound, &'a [u8]), &'static str> {
        let (saved, rest) = self.values.read(LETTERS, data)?;
        let sound = Sound {
            values: saved.values,
            drawn: drawn_levels::load(rest)?,
            phases: drawn_phases::load(rest)?,
            rules: Rules::from_number(saved.rules),
        };
        Ok((sound, rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use asd4op_engine::{NUM_ALGORITHMS, NUM_OPS, OP_C, OP_D};

    // AC14: the prototype's parameters, written out by hand. Saved projects depend on every
    // field; never edit this list.
    #[test]
    fn prototype_params_are_frozen() {
        use Kind::*;
        let prototype: [(&str, &str, f64, f64, f64, Kind); 16] = [
            ("Gain", "", -48.0, 6.0, -12.0, Db),
            ("A Coarse", "Operator A", 0.0, 48.0, 1.0, Coarse),
            ("A Fine", "Operator A", 0.0, 1000.0, 0.0, Fine),
            ("A Level", "Operator A", 0.0, 1.0, 1.0, Percent),
            ("A Attack", "Operator A", 0.0, 1.0, 0.1, Time),
            ("A Decay", "Operator A", 0.0, 1.0, 0.416, Time),
            ("A Sustain", "Operator A", 0.0, 1.0, 0.6, Percent),
            ("A Release", "Operator A", 0.0, 1.0, 0.35, Time),
            ("B Coarse", "Operator B", 0.0, 48.0, 2.0, Coarse),
            ("B Fine", "Operator B", 0.0, 1000.0, 0.0, Fine),
            ("B Level", "Operator B", 0.0, 1.0, 0.35, Percent),
            ("B Attack", "Operator B", 0.0, 1.0, 0.1, Time),
            ("B Decay", "Operator B", 0.0, 1.0, 0.448, Time),
            ("B Sustain", "Operator B", 0.0, 1.0, 0.2, Percent),
            ("B Release", "Operator B", 0.0, 1.0, 0.35, Time),
            ("B Feedback", "Operator B", 0.0, 1.0, 0.0, Percent),
        ];
        for (id, (name, module, min, max, default, kind)) in prototype.into_iter().enumerate() {
            let d = param(id);
            assert_eq!(
                (d.name, d.module, d.min, d.max, d.default, d.kind),
                (name, module, min, max, default, kind),
                "id {id}"
            );
        }
    }

    #[test]
    fn table_matches_layout_constants() {
        assert_eq!(param(GAIN).name, "Gain");
        assert_eq!(param(ALGORITHM).name, "Algorithm");
        assert_eq!(param(ALGORITHM).kind, Kind::Algorithm);
        for (x, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
            let module = format!("Operator {letter}");
            let names = [
                "Coarse", "Fine", "Level", "Attack", "Decay", "Sustain", "Release",
            ];
            for (n, name) in names.into_iter().enumerate() {
                let d = param(OP_BASE[x] + n);
                assert_eq!(d.name, format!("{letter} {name}"));
                assert_eq!(d.module, module);
            }
            let names = [
                "On",
                "Fixed",
                "Fixed Freq",
                "Fixed Multi",
                "Phase",
                "Retrigger",
            ];
            for (n, name) in names.into_iter().enumerate() {
                let d = param(OP_EXTRA_BASE[x] + n);
                assert_eq!(d.name, format!("{letter} {name}"));
                assert_eq!(d.module, module);
            }
            assert_eq!(param(OP_FEEDBACK[x]).name, format!("{letter} Feedback"));
            assert_eq!(param(OP_FEEDBACK[x]).module, module);
        }
        // The layout claims each of the operators' ids exactly once.
        let mut claimed = [0; 58];
        claimed[GAIN] += 1;
        claimed[ALGORITHM] += 1;
        for x in 0..NUM_OPS {
            (0..OP_PARAMS).for_each(|n| claimed[OP_BASE[x] + n] += 1);
            (0..OP_EXTRA_PARAMS).for_each(|n| claimed[OP_EXTRA_BASE[x] + n] += 1);
            claimed[OP_FEEDBACK[x]] += 1;
        }
        assert_eq!(claimed, [1; 58]);
        for d in PARAMS {
            assert!(d.min <= d.default && d.default <= d.max, "{}", d.name);
        }
    }

    #[test]
    fn stepped_kinds() {
        let mut stepped: Vec<String> = PARAMS[..58]
            .iter()
            .filter(|d| d.kind.is_stepped())
            .map(|d| d.name.to_string())
            .collect();
        let mut expected = vec!["Algorithm".to_string()];
        for letter in ["A", "B", "C", "D"] {
            for name in ["Coarse", "On", "Fixed", "Fixed Multi", "Retrigger"] {
                expected.push(format!("{letter} {name}"));
            }
        }
        stepped.sort_unstable();
        expected.sort_unstable();
        assert_eq!(stepped, expected);
    }

    #[test]
    fn default_patch_matches_engine_default() {
        let p = Params::default().patch();
        let e = Patch::default();
        for i in 0..NUM_OPS {
            let (a, b) = (&p.ops[i], &e.ops[i]);
            assert!((a.ratio - b.ratio).abs() < 1e-6, "op {i}");
            assert!((a.level - b.level).abs() < 1e-6, "op {i}");
            assert!((a.env.attack_s - b.env.attack_s).abs() < 2e-4, "op {i}");
            assert!((a.env.decay_s - b.env.decay_s).abs() < 0.01, "op {i}");
            assert!((a.env.sustain - b.env.sustain).abs() < 1e-6, "op {i}");
            assert!((a.env.release_s - b.env.release_s).abs() < 0.01, "op {i}");
            assert_eq!(a.fixed, b.fixed, "op {i}");
            assert!((a.fixed_hz - b.fixed_hz).abs() < 1e-3, "op {i}");
            assert_eq!(a.fixed_multi, b.fixed_multi, "op {i}");
            assert_eq!(a.phase, b.phase, "op {i}");
            assert_eq!(a.retrigger, b.retrigger, "op {i}");
            assert_eq!(a.on, b.on, "op {i}");
            assert_eq!(a.feedback, b.feedback, "op {i}");
        }
        assert_eq!(p.algorithm, e.algorithm);
        assert!((p.gain - e.gain).abs() < 0.01);
    }

    #[test]
    fn patch_reads_every_operator() {
        let p = Params::default();
        for x in 0..NUM_OPS {
            let extra = OP_EXTRA_BASE[x];
            p.set(OP_BASE[x], 3.0 + x as f64);
            p.set(OP_BASE[x] + 1, 500.0);
            p.set(OP_BASE[x] + 2, 0.25 * x as f64);
            p.set(OP_BASE[x] + 5, 0.1 * x as f64);
            p.set(extra, (x % 2) as f64);
            p.set(extra + 1, 1.0);
            p.set(extra + 2, 1.0);
            p.set(extra + 3, x as f64);
            p.set(extra + 4, 90.0 * x as f64);
            p.set(extra + 5, 0.0);
            p.set(OP_FEEDBACK[x], 0.2 * x as f64);
        }
        p.set(ALGORITHM, 9.0);
        let patch = p.patch();
        assert_eq!(patch.algorithm, 9);
        for (x, op) in patch.ops.iter().enumerate() {
            let x32 = x as f32;
            assert!((op.ratio - (3.0 + x32) * 1.5).abs() < 1e-5, "op {x}");
            assert!((op.level - 0.25 * x32).abs() < 1e-6, "op {x}");
            assert!((op.env.sustain - 0.1 * x32).abs() < 1e-6, "op {x}");
            assert_eq!(op.on, x % 2 == 1, "op {x}");
            assert!(op.fixed, "op {x}");
            assert!((op.fixed_hz - 1000.0).abs() < 1e-3, "op {x}");
            assert_eq!(op.fixed_multi, [0.1, 1.0, 10.0, 100.0][x], "op {x}");
            assert!((op.phase - 90.0 * x32).abs() < 1e-4, "op {x}");
            assert!(!op.retrigger, "op {x}");
            assert!((op.feedback - 0.2 * x32).abs() < 1e-6, "op {x}");
        }
        assert_eq!(patch.ops[OP_C].fixed_multi, 10.0);
        assert_eq!(patch.ops[OP_D].fixed_multi, 100.0);
    }

    #[test]
    fn fixed_frequency_mapping() {
        assert!((fixed_hz(0.0) - 1.0).abs() < 1e-9);
        assert!((fixed_hz(2.0 / 3.0) - 100.0).abs() < 1e-9);
        assert!((fixed_hz(1.0) - 1000.0).abs() < 1e-9);
        for hz in [1.0, 2.5, 100.0, 440.0, 1000.0] {
            assert!((fixed_hz(hz_to_fixed(hz)) - hz).abs() < 1e-9 * hz);
        }
        assert_eq!(
            [0.0, 1.0, 2.0, 3.0, 4.0].map(multiplier),
            [0.1, 1.0, 10.0, 100.0, 1000.0]
        );
        assert_eq!(multiplier(2.4), 10.0);
        assert_eq!(multiplier(-7.0), 0.1);
        assert_eq!(multiplier(99.0), 1000.0);
    }

    #[test]
    fn time_mapping_round_trips() {
        for ms in [0.0, 1.0, 2.0, 600.0, 5000.0, 20000.0] {
            assert!((time_to_ms(ms_to_time(ms)) - ms).abs() < 1e-6 * ms.max(1.0));
        }
    }

    // AC15: value to text to value, across each parameter's whole range.
    #[test]
    fn text_round_trips() {
        for d in PARAMS {
            let steps = 100;
            let sweep = (0..=steps).map(|k| d.min + (d.max - d.min) * k as f64 / steps as f64);
            for v in sweep.chain([d.default]) {
                let text = format_value(d.shown_as, v);
                let back = parse_value(d.shown_as, &text)
                    .unwrap_or_else(|| panic!("{}: cannot parse {text:?}", d.name));
                assert_eq!(text, format_value(d.shown_as, back), "{} at {v}", d.name);
                assert!(
                    (d.min..=d.max).contains(&back),
                    "{}: {text:?} parses to {back}, outside the range",
                    d.name
                );
                if d.kind.is_stepped() && v == v.round() {
                    assert_eq!(back, v, "{}: {text:?}", d.name);
                }
            }
        }
        assert_eq!(
            parse_value(Kind::Time, "1.5 s")
                .map(time_to_ms)
                .map(f64::round),
            Some(1500.0)
        );
        assert_eq!(parse_value(Kind::Coarse, "x0.5"), Some(0.0));
        assert_eq!(parse_value(Kind::Algorithm, "7"), Some(7.0));
        assert_eq!(parse_value(Kind::Switch, "on"), Some(1.0));
        assert_eq!(parse_value(Kind::Switch, "Off"), Some(0.0));
        assert_eq!(parse_value(Kind::Multiplier, "x0.1"), Some(0.0));
        assert_eq!(parse_value(Kind::Multiplier, "1000"), Some(4.0));
        assert_eq!(parse_value(Kind::Degrees, "90°"), Some(90.0));
        let khz = parse_value(Kind::Hz, "1 kHz").map(fixed_hz);
        assert!((khz.unwrap() - 1000.0).abs() < 1e-9);
        let hz = parse_value(Kind::Hz, "250 Hz").map(fixed_hz);
        assert!((hz.unwrap() - 250.0).abs() < 1e-9);
        assert_eq!(parse_value(Kind::Hz, "-5 Hz"), None);
        assert_eq!(parse_value(Kind::Multiplier, "x0"), None);
        assert_eq!(parse_value(Kind::Switch, "maybe"), None);
    }

    #[test]
    fn coarse_zero_is_half() {
        assert_eq!(coarse_ratio(0.0), 0.5);
        assert_eq!(coarse_ratio(3.0), 3.0);
    }

    // AC15: out-of-range and non-finite values are clamped or reset.
    #[test]
    fn set_clamps_and_ignores_unknown() {
        let p = Params::default();
        p.set(GAIN, 99.0);
        assert_eq!(p.get(GAIN), 6.0);
        p.set(GAIN, f64::NAN);
        assert_eq!(p.get(GAIN), -12.0);
        p.set(9999, 1.0);

        p.set(ALGORITHM, 99.0);
        assert_eq!(p.get(ALGORITHM), NUM_ALGORITHMS as f64);
        p.set(ALGORITHM, -3.0);
        assert_eq!(p.get(ALGORITHM), 1.0);
        p.set(ALGORITHM, f64::INFINITY);
        assert_eq!(p.get(ALGORITHM), 4.0);
        let a = OP_EXTRA_BASE[0];
        p.set(a, 7.0);
        assert_eq!(p.get(a), 1.0);
        p.set(a + 2, 5.0);
        assert_eq!(p.get(a + 2), 1.0);
        p.set(a + 3, -1.0);
        assert_eq!(p.get(a + 3), 0.0);
        p.set(a + 4, 720.0);
        assert_eq!(p.get(a + 4), 360.0);
        p.set(a + 5, f64::NEG_INFINITY);
        assert_eq!(p.get(a + 5), 1.0);
        p.set(OP_FEEDBACK[3], 2.0);
        assert_eq!(p.get(OP_FEEDBACK[3]), 1.0);

        // A host may send any value to a stepped parameter; the patch rounds it.
        for v in [1.4, 10.6, 11.0] {
            p.set(ALGORITHM, v);
            assert!((1..=NUM_ALGORITHMS as u8).contains(&p.patch().algorithm));
        }
    }

    #[test]
    fn state_round_trips_and_rejects_garbage() {
        let a = Params::default();
        for d in PARAMS {
            a.set(d.id, if d.default == d.max { d.min } else { d.max });
        }
        let b = Params::default();
        b.load(&a.save()).unwrap();
        for d in PARAMS {
            assert_eq!(b.get(d.id), a.get(d.id), "{}", d.name);
        }

        assert!(b.load(b"nope").is_err());
        let mut truncated = a.save();
        truncated.truncate(20);
        assert!(b.load(&truncated).is_err());
    }

    fn moved_new_params() -> Params {
        let p = Params::default();
        for d in PARAMS.iter().filter(|d| d.id >= ALGORITHM) {
            p.set(d.id, if d.default == d.max { d.min } else { d.max });
        }
        p
    }

    // AC17: a state saved by the 16-parameter prototype.
    #[test]
    fn prototype_state_loads_and_resets_new_params() {
        let blob = include_bytes!("../../asd4op-clap/tests/fixtures/prototype-moved.state");
        assert_eq!(blob.len(), 140);
        let p = moved_new_params();
        p.load(blob).unwrap();
        let expected: [f32; 16] = [
            -6.0, 3.0, 250.0, 0.8, 0.2, 0.5, 0.4, 0.3, 5.0, 100.0, 0.6, 0.15, 0.3, 0.5, 0.25, 0.3,
        ];
        for (i, v) in expected.into_iter().enumerate() {
            assert_eq!(p.get(i), v as f64, "{}", param(i).name);
        }
        for d in PARAMS.iter().filter(|d| d.id >= expected.len()) {
            assert_eq!(p.get(d.id), d.default as f32 as f64, "{}", d.name);
        }
    }

    #[test]
    fn failed_load_leaves_params_untouched() {
        let p = moved_new_params();
        let before: Vec<f64> = p.all().collect();
        let good = Params::default().save();

        let mut truncated = good.clone();
        // In the last value. A part that is cut off counts as missing.
        truncated.truncate(12 + 8 * PARAMS.len() - 1);
        let mut huge_count = good.clone();
        huge_count[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut newer = good.clone();
        newer[4..8].copy_from_slice(&2u32.to_le_bytes());
        for blob in [&truncated[..], &huge_count, &newer, b"OPAL", b""] {
            assert!(p.load(blob).is_err());
            let after: Vec<f64> = p.all().collect();
            assert_eq!(after, before);
        }
    }

    #[test]
    fn the_audio_thread_gets_no_mixture_of_two_sounds() {
        let p = Params::default();
        let sound = |value: fn(&ParamDef) -> f64| PARAMS.iter().map(value).collect::<Vec<_>>();
        let sounds = [sound(|d| d.min), sound(|d| d.max)];
        let rules = [Rules::FIRST, Rules::NEWEST];
        let patches = [0, 1].map(|n| {
            p.edit_all(&sounds[n], rules[n]);
            p.patch()
        });
        assert_eq!(patches.map(|patch| patch.rules), rules);
        std::thread::scope(|scope| {
            let window = scope.spawn(|| {
                for turn in 0..5000 {
                    p.edit_all(&sounds[turn % 2], rules[turn % 2]);
                }
            });
            while !window.is_finished() {
                if let Some(patch) = p.whole_patch() {
                    assert!(patches.contains(&patch));
                }
            }
        });
        assert!(p.whole_patch().is_some());
    }
    #[test]
    fn drawn_waves_are_saved_and_loaded_with_the_sound() {
        use asd4op_engine::Shape;
        use asd4op_engine::wave::{sine_levels, starting_levels};
        let square = starting_levels(Shape::Square);
        let a = Params::default();
        a.drawn_waves().set_levels(2, &square);
        let b = Params::default();
        b.drawn_waves().set_levels(0, &starting_levels(Shape::Saw));
        b.load(&a.save()).unwrap();
        let levels =
            |p: &Params| std::array::from_fn::<_, NUM_OPS, _>(|x| p.drawn_waves().levels(x));
        assert_eq!(
            levels(&b),
            [sine_levels(), sine_levels(), square, sine_levels()]
        );
        assert_eq!(b.sound_of(&a.save()).unwrap().drawn, levels(&a));

        // A state from before there were drawn waves gives each operator a sine again.
        let before = include_bytes!("../../asd4op-clap/tests/fixtures/untouched.state");
        b.load(before).unwrap();
        assert_eq!(levels(&b), [sine_levels(); NUM_OPS]);

        // Drawn waves that cannot be read change nothing, neither the waves nor the values.
        b.drawn_waves().set_levels(1, &square);
        b.set(GAIN, -30.0);
        let mut broken = a.save();
        // The count of A's levels, after the sound's entries and the drawn waves' name and length.
        let count_of_a = 12 + 8 * PARAMS.len() + 8;
        assert_eq!(broken[count_of_a - 8..count_of_a - 4], *b"DRAW");
        broken[count_of_a] = 65;
        assert!(b.load(&broken).is_err());
        assert_eq!(b.drawn_waves().levels(1), square);
        assert_eq!(b.get(GAIN), -30.0);
    }

    #[test]
    fn unknown_ids_in_state_are_ignored() {
        let mut blob = Params::default().save();
        blob[8..12].copy_from_slice(&(PARAMS.len() as u32 + 1).to_le_bytes());
        // After the last entry, where the parts begin.
        let end = 12 + 8 * PARAMS.len();
        let unknown = [9999u32.to_le_bytes(), 1.0f32.to_le_bytes()].concat();
        blob.splice(end..end, unknown);
        let p = Params::default();
        p.load(&blob).unwrap();
        assert_eq!(p.get(GAIN), -12.0);
    }

    #[test]
    fn a_later_parameter_is_at_the_end_whatever_its_id() {
        let ids = |added: &[usize]| -> Vec<usize> {
            let table = in_order_of_release(&PARAMS[..5], added);
            table.iter().map(|def| def.id).collect()
        };
        assert_eq!(ids(&[]), [0, 1, 2, 3, 4]);
        assert_eq!(ids(&[3, 1]), [0, 2, 4, 3, 1]);
    }
}
