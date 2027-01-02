//! The current values of a plugin's parameters.

use crate::edits::EditableValue;
use crate::param::{Param, Table};
use crate::replacements::Replacements;
use std::sync::atomic::{AtomicU32, Ordering};

/// The current values, readable and writable from any thread. Nothing here waits. Only making
/// these values, and saving and reading a state, allocates.
pub struct ParamValues {
    table: Table,
    /// Every id with its place in the table, in the order of the ids.
    places: Box<[(u32, usize)]>,
    /// One for each parameter of the table.
    pub(crate) values: Box<[EditableValue]>,
    replacements: Replacements,
    /// The number of the rules that the values go by. No parameter: hosts neither see nor automate it.
    /// It is replaced together with the values.
    rules: AtomicU32,
}

impl ParamValues {
    /// All as in a new plugin, which goes by the rules with this number.
    pub fn new(table: Table, rules: u32) -> Self {
        let new = table.params().iter().map(|param| param.new);
        let ids = table.params().iter().map(|param| param.id);
        let mut places: Box<[(u32, usize)]> = ids.zip(0..).collect();
        places.sort_unstable();
        Self {
            table,
            places,
            values: new.map(EditableValue::new).collect(),
            replacements: Replacements::default(),
            rules: AtomicU32::new(rules),
        }
    }

    pub fn table(&self) -> Table {
        self.table
    }

    pub fn rules(&self) -> u32 {
        self.rules.load(Ordering::Relaxed)
    }

    /// Where the parameter with an id is in the table, if there is one.
    pub fn position(&self, id: u32) -> Option<usize> {
        let place = self.places.binary_search_by_key(&id, |(id, _)| *id).ok()?;
        Some(self.places[place].1)
    }

    /// The parameter with an id, if there is one.
    pub fn param(&self, id: u32) -> Option<&'static Param> {
        self.find(id).map(|(param, _)| param)
    }

    /// The value of the parameter with an id, if there is one.
    pub fn get(&self, id: u32) -> Option<f64> {
        self.find(id).map(|(_, slot)| slot.get())
    }

    pub(crate) fn find(&self, id: u32) -> Option<(&'static Param, &EditableValue)> {
        let place = self.position(id)?;
        Some((&self.table.params()[place], &self.values[place]))
    }

    /// Every value, in the order of the table.
    pub fn all(&self) -> impl Iterator<Item = f64> {
        self.values.iter().map(EditableValue::get)
    }

    /// A value from the host, clamped to the parameter's range; unknown ids are ignored.
    pub fn set(&self, id: u32, value: f64) {
        if let Some((param, slot)) = self.find(id) {
            slot.automate(param.sanitize(value));
        }
    }

    /// What `read` makes of the values, or `None` while another thread replaces all of them. It would
    /// be made of a mixture then.
    pub fn whole<T>(&self, read: impl FnOnce() -> T) -> Option<T> {
        self.replacements.read(read)
    }

    /// Edits that belong together: [`Self::whole`] gives nothing while they are made.
    pub fn at_once(&self, edit: impl FnOnce()) {
        self.replacements.replace(edit);
    }

    /// Takes on every value of a saved state, in the order of the table and within the ranges, and its
    /// rules. The host is not told, as it is the one that loads.
    pub fn load(&self, values: &[f64], rules: u32) {
        self.replace_all(values, rules, EditableValue::load);
    }

    pub(crate) fn replace_all(
        &self,
        values: &[f64],
        rules: u32,
        give: impl Fn(&EditableValue, f64),
    ) {
        self.replacements.replace(|| {
            self.rules.store(rules, Ordering::Relaxed);
            for (slot, value) in self.values.iter().zip(values) {
                give(slot, *value);
            }
        });
    }
}
