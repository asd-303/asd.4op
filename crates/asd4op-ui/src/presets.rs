//! Presets as the screen knows them: which one the sound came from, the state of the sheet to search
//! and load them, and that of the panel to save and delete them. The files are the caller's.

use crate::input::{Key, Modifiers};
use crate::preset_category::{PresetCategory, preset_kind};
use crate::preset_sheet::{PER_PAGE, SheetPart};
use crate::save_panel::PanelPart;
use crate::text_field;
use asd4op_engine::{Levels, NUM_OPS};
use std::mem;

/// What the user wants done with the presets. The caller answers with
/// [`Controls::list_presets`](crate::Controls::list_presets),
/// [`Controls::set_factory_presets`](crate::Controls::set_factory_presets),
/// [`Controls::set_preset`](crate::Controls::set_preset),
/// [`Controls::offer_way_back`](crate::Controls::offer_way_back),
/// [`Controls::end_preset_search`](crate::Controls::end_preset_search),
/// [`Controls::close_saving`](crate::Controls::close_saving) and
/// [`Controls::show_preset_problem`](crate::Controls::show_preset_problem).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetRequest {
    /// The sheet or the panel to save has just opened and needs the names.
    List,
    /// The user has picked one on the sheet.
    Load(String),
    /// The sound of a new asd.4op, picked on the sheet.
    New,
    /// The sound as it was before a preset replaced it, with the user's changes.
    Back,
    /// The one before the current preset, or the last one.
    Previous,
    /// The one after the current preset, or the first one.
    Next,
    Save {
        /// Not empty, but otherwise as the user has typed it.
        name: String,
        /// The user has agreed to replace the preset that has this name.
        replace: bool,
    },
    Delete(String),
}

/// Why something the user wanted was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetProblem {
    NoName,
    /// No file can have this name.
    BadName,
    /// It is that of a factory sound, which cannot be replaced.
    FactoryName,
    /// Another preset has this name, and the user has not agreed to replace it.
    NameTaken,
    NotSaved,
    NotLoaded,
    NotDeleted,
}

impl PresetProblem {
    #[cfg(test)]
    pub(crate) const ALL: [PresetProblem; 7] = [
        PresetProblem::NoName,
        PresetProblem::BadName,
        PresetProblem::FactoryName,
        PresetProblem::NameTaken,
        PresetProblem::NotSaved,
        PresetProblem::NotLoaded,
        PresetProblem::NotDeleted,
    ];

    pub(crate) const fn text(self) -> &'static str {
        match self {
            PresetProblem::NoName => "type a name first",
            PresetProblem::BadName => "this name cannot be used",
            PresetProblem::FactoryName => "name of a factory sound",
            PresetProblem::NameTaken => "this name is taken",
            PresetProblem::NotSaved => "could not be saved",
            PresetProblem::NotLoaded => "could not be loaded",
            PresetProblem::NotDeleted => "could not be deleted",
        }
    }
}

/// The sound that was last loaded or saved, to tell whether the user has changed it since.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SavedSound {
    /// Presets cannot be kept, so nothing needs saving.
    #[default]
    Nowhere,
    /// Its file is missing or broken, so whatever is heard is not saved.
    Lost,
    Values {
        /// The parameters' values by id.
        values: Vec<(usize, f64)>,
        /// The levels of the operators' drawn waves.
        drawn: Box<[Levels; NUM_OPS]>,
    },
}

impl SavedSound {
    /// Whether the values or the drawn levels are others than those saved, with the precision
    /// they are saved in.
    fn differs(&self, values: &dyn Fn(usize) -> f64, levels: &[Levels; NUM_OPS]) -> bool {
        match self {
            SavedSound::Nowhere => false,
            SavedSound::Lost => true,
            SavedSound::Values {
                values: saved,
                drawn,
            } => {
                **drawn != *levels
                    || saved
                        .iter()
                        .any(|(id, value)| values(*id) as f32 != *value as f32)
            }
        }
    }
}

/// What the screen shows of presets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresetView {
    /// The preset that the sound came from.
    pub current: Option<String>,
    /// The sound is no longer that of the preset.
    pub changed: bool,
    /// There is a place to keep presets, so the strip has the button to save.
    pub can_save: bool,
    /// The strip has the words that go back to the changes that a preset has replaced.
    pub way_back: bool,
    /// As it is when nothing is known, unless [`Display::Presets`](crate::Display::Presets) is
    /// shown.
    pub sheet: PresetSheet,
    /// The panel under "save", while it is open.
    pub saving: Option<SavePanel>,
}

impl PresetView {
    /// Whether the sound is that of a new asd.4op. Where nothing can be saved, no one knows.
    pub fn is_new_sound(&self) -> bool {
        self.current.is_none() && self.can_save && !self.changed
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresetSheet {
    /// The first tile is the sound of a new asd.4op, and those of the names follow. It is so on the
    /// first page of all presets, unless something is searched for: what the user types is the name
    /// of a preset, so Enter never loads anything else.
    pub new_sound: bool,
    /// Of those that the search finds in the category, the ones on the page that is shown.
    pub names: Vec<String>,
    /// Those of `names` that are factory sounds and not the user's own.
    pub factory: Vec<String>,
    /// Counted from 0.
    pub page: usize,
    /// As many as it takes for all that the search finds in the category.
    pub pages: usize,
    pub category: PresetCategory,
    /// The user has saved a preset, so there is a category for them.
    pub has_own: bool,
    pub search: PresetField,
    pub problem: Option<PresetProblem>,
}

/// Where a preset is saved and deleted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavePanel {
    /// The name to save under.
    pub name: PresetField,
    /// It is that of a preset, which saving would replace.
    pub replaces: bool,
    pub deletion: Deletion,
    pub problem: Option<PresetProblem>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Deletion {
    /// The current sound is no preset that could be deleted.
    #[default]
    Impossible,
    Offered,
    /// The user has clicked once. The next click deletes.
    Sure,
}

/// The search, or the name to save under.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PresetField {
    pub text: String,
    /// The keys go here.
    pub typing: bool,
    /// All of the text is selected, so the next letter replaces it.
    pub selected: bool,
}

impl PresetField {
    pub(crate) fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// A press on the field. The first one is for another text, the second for changing the one
    /// that is there.
    fn press(&mut self, was_typing: bool) {
        self.typing = true;
        self.selected = !was_typing;
    }

    fn edit(&mut self, key: &Key, modifiers: Modifiers) {
        text_field::edit(&mut self.text, &mut self.selected, key, modifiers);
    }
}

#[derive(Default)]
pub(crate) struct Presets {
    current: Option<String>,
    sound: SavedSound,
    names: Vec<String>,
    /// Those of `names` that can be neither replaced nor deleted.
    factory: Vec<String>,
    /// All while there is a text to search for, so that a search never misses a preset.
    category: PresetCategory,
    search: PresetField,
    /// The places in `names` of those that the search finds in the category, in the order to show
    /// them. Kept, because the screen asks for them much more often than they change.
    found: Vec<usize>,
    page: usize,
    saving: Option<Saving>,
    problem: Option<PresetProblem>,
    way_back: bool,
}

/// The open panel to save.
struct Saving {
    name: PresetField,
    /// The user has clicked "delete" just before.
    sure: bool,
}

fn lowercase(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Some file systems take names that differ only in this for the same.
pub fn same_letters(a: &str, b: &str) -> bool {
    a == b || lowercase(a) == lowercase(b)
}

/// The places of the names that have every word of a text in them. Those that start with the
/// text come first.
fn find(names: &[String], text: &str) -> Vec<usize> {
    let text = lowercase(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    let text = words.join(" ");
    let (mut found, mut others) = (Vec::new(), Vec::new());
    for (place, name) in names.iter().enumerate() {
        let name = lowercase(name);
        if name.starts_with(&text) {
            found.push(place);
        } else if words.iter().all(|word| name.contains(word)) {
            others.push(place);
        }
    }
    found.append(&mut others);
    found
}

impl Presets {
    pub(crate) fn view(
        &self,
        open: bool,
        values: &dyn Fn(usize) -> f64,
        drawn: &[Levels; NUM_OPS],
    ) -> PresetView {
        PresetView {
            current: self.current.clone(),
            changed: self.sound.differs(values, drawn),
            can_save: self.sound != SavedSound::Nowhere,
            way_back: self.way_back,
            sheet: if open {
                self.sheet()
            } else {
                PresetSheet::default()
            },
            saving: self.saving.as_ref().map(|saving| self.panel(saving)),
        }
    }

    fn sheet(&self) -> PresetSheet {
        let new_sound = self.page == 0 && self.offers_new_sound();
        let room = PER_PAGE - usize::from(new_sound);
        let shown = self.found.iter().skip(self.first_on_page()).take(room);
        let names: Vec<String> = shown.map(|place| self.names[*place].clone()).collect();
        let factory = names.iter().filter(|name| self.is_factory(name));
        PresetSheet {
            new_sound,
            factory: factory.cloned().collect(),
            names,
            page: self.page,
            pages: self.pages(),
            category: self.category,
            has_own: self.has_own(),
            search: self.search.clone(),
            // The panel tells of its own.
            problem: self.problem.filter(|_| !self.is_saving()),
        }
    }

    fn panel(&self, saving: &Saving) -> SavePanel {
        let taken = self.taken(saving.name.text.trim());
        SavePanel {
            name: saving.name.clone(),
            replaces: taken.is_some_and(|name| !self.is_factory(name)),
            deletion: match self.deletable() {
                None => Deletion::Impossible,
                Some(_) if saving.sure => Deletion::Sure,
                Some(_) => Deletion::Offered,
            },
            problem: self.problem,
        }
    }

    fn offers_new_sound(&self) -> bool {
        self.category == PresetCategory::All && self.search.is_blank()
    }

    /// How many tiles come before those of the presets.
    fn tiles_before(&self) -> usize {
        usize::from(self.offers_new_sound())
    }

    /// The place in `found` of the first preset on the page that is shown.
    fn first_on_page(&self) -> usize {
        (self.page * PER_PAGE).saturating_sub(self.tiles_before())
    }

    fn pages(&self) -> usize {
        let tiles = self.tiles_before() + self.found.len();
        tiles.div_ceil(PER_PAGE).max(1)
    }

    fn deletable(&self) -> Option<&String> {
        let current = self.current.as_ref()?;
        (self.names.contains(current) && !self.is_factory(current)).then_some(current)
    }

    fn is_factory(&self, name: &String) -> bool {
        self.factory.contains(name)
    }

    fn has_own(&self) -> bool {
        self.names.iter().any(|name| !self.is_factory(name))
    }

    fn is_in_category(&self, name: &String) -> bool {
        match self.category {
            PresetCategory::All => true,
            PresetCategory::Mine => !self.is_factory(name),
            PresetCategory::Kind(kind) => preset_kind(name) == Some(kind),
        }
    }

    /// The preset that has a name already.
    fn taken(&self, name: &str) -> Option<&String> {
        let mut names = self.names.iter();
        let exact = names.clone().find(|other| *other == name);
        exact.or_else(|| names.find(|other| same_letters(other, name)))
    }

    /// The sheet opens, with nothing searched for and the category that was chosen last.
    pub(crate) fn open_sheet(&mut self) -> PresetRequest {
        self.search = PresetField::default();
        self.page = 0;
        self.list(Vec::new());
        PresetRequest::List
    }

    /// The panel to save opens, and another name can be typed at once.
    pub(crate) fn open_panel(&mut self) -> PresetRequest {
        self.saving = Some(Saving {
            name: PresetField {
                text: self.current.clone().unwrap_or_default(),
                typing: true,
                selected: true,
            },
            sure: false,
        });
        PresetRequest::List
    }

    pub(crate) fn close_panel(&mut self) {
        self.saving = None;
        self.problem = None;
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    pub(crate) fn list(&mut self, names: Vec<String>) {
        let is_new = self.place_of_current().is_none();
        self.names = names;
        self.find_again();
        self.page = self.page.min(self.pages() - 1);
        if is_new {
            self.turn_to_current();
        }
    }

    /// Follows [`Self::list`]. Only now is it known which presets are the user's own.
    pub(crate) fn set_factory(&mut self, names: Vec<String>) {
        let is_other = self.factory != names;
        self.factory = names;
        if self.category != PresetCategory::Mine {
            return;
        }
        if !self.has_own() {
            self.choose_category(PresetCategory::All);
        } else if is_other {
            self.find_again();
            self.page = self.page.min(self.pages() - 1);
            self.turn_to_current();
        }
    }

    /// For other names, another search or another category.
    fn find_again(&mut self) {
        let mut found = find(&self.names, &self.search.text);
        found.retain(|place| self.is_in_category(&self.names[*place]));
        self.found = found;
    }

    fn choose_category(&mut self, category: PresetCategory) {
        self.category = category;
        self.search = PresetField::default();
        self.find_again();
        self.page = 0;
        self.turn_to_current();
    }

    pub(crate) fn set_current(&mut self, name: Option<String>, sound: SavedSound) {
        self.current = name;
        self.sound = sound;
        self.turn_to_current();
    }

    pub(crate) fn offer_way_back(&mut self, offered: bool) {
        self.way_back = offered;
    }

    /// Among those that the search finds in the category.
    fn place_of_current(&self) -> Option<usize> {
        let current = self.current.as_ref()?;
        let mut found = self.found.iter();
        found.position(|place| self.names[*place] == *current)
    }

    fn turn_to_current(&mut self) {
        if let Some(place) = self.place_of_current() {
            self.page = (self.tiles_before() + place) / PER_PAGE;
        }
    }

    pub(crate) fn show_problem(&mut self, problem: PresetProblem) {
        self.problem = Some(problem);
    }

    /// Whether the search has the keys while the sheet is shown.
    pub(crate) fn is_searching(&self) -> bool {
        self.search.typing
    }

    /// Whether there is a text to search for.
    pub(crate) fn has_search(&self) -> bool {
        !self.search.is_blank()
    }

    pub(crate) fn end_search(&mut self) {
        self.search.typing = false;
    }

    pub(crate) fn is_naming(&self) -> bool {
        self.saving
            .as_ref()
            .is_some_and(|saving| saving.name.typing)
    }

    pub(crate) fn stop_typing(&mut self) {
        self.search.typing = false;
        if let Some(saving) = &mut self.saving {
            saving.name.typing = false;
        }
    }

    /// The user presses something other than the panel: whatever it is, this forgets a problem
    /// and ends the search's typing. Returns whether the search had the keys.
    pub(crate) fn settle(&mut self) -> bool {
        self.problem = None;
        mem::take(&mut self.search.typing)
    }

    /// A press on the sheet, after [`Self::settle`].
    pub(crate) fn press_sheet(
        &mut self,
        part: SheetPart,
        was_searching: bool,
    ) -> Option<PresetRequest> {
        match part {
            SheetPart::NewSound => return Some(PresetRequest::New),
            SheetPart::Preset(index) => {
                let place = *self.found.get(self.first_on_page() + index)?;
                return Some(PresetRequest::Load(self.names[place].clone()));
            }
            SheetPart::PreviousPage => {
                self.page = self.page.checked_sub(1).unwrap_or(self.pages() - 1);
            }
            SheetPart::NextPage => self.page = (self.page + 1) % self.pages(),
            SheetPart::Search => self.search.press(was_searching),
            SheetPart::Category(category) => self.choose_category(category),
        }
        None
    }

    /// A press while the panel is open, `None` being one outside of it.
    pub(crate) fn press_panel(&mut self, part: Option<PanelPart>) -> Option<PresetRequest> {
        self.problem = None;
        let Some(part) = part else {
            self.close_panel();
            return None;
        };
        let deletable = self.deletable().cloned();
        let saving = self.saving.as_mut()?;
        let was_sure = mem::take(&mut saving.sure);
        // The panel has the keys for as long as it is open, or Escape would not get here.
        let was_typing = mem::replace(&mut saving.name.typing, true);
        match part {
            PanelPart::Name => saving.name.press(was_typing),
            PanelPart::Save => return self.save(true),
            PanelPart::Delete if was_sure => return deletable.map(PresetRequest::Delete),
            PanelPart::Delete => saving.sure = deletable.is_some(),
            PanelPart::Nothing => {}
        }
        None
    }

    /// A key while the search has the keys.
    pub(crate) fn search_key(&mut self, key: &Key, modifiers: Modifiers) -> Option<PresetRequest> {
        self.problem = None;
        match key {
            // Without a search there is no first match, only a preset that no one asked for.
            Key::Enter if self.search.is_blank() => {
                self.search = PresetField::default();
            }
            Key::Enter => {
                let first = *self.found.first()?;
                return Some(PresetRequest::Load(self.names[first].clone()));
            }
            Key::Escape => {
                self.search.text.clear();
                self.search_changed();
            }
            _ => {
                let before = self.search.text.clone();
                self.search.edit(key, modifiers);
                if self.search.text != before {
                    self.search_changed();
                }
            }
        }
        None
    }

    fn search_changed(&mut self) {
        self.category = PresetCategory::All;
        self.find_again();
        self.page = 0;
        if self.search.is_blank() {
            self.turn_to_current();
        }
    }

    /// A key while the name to save under is typed.
    pub(crate) fn name_key(&mut self, key: &Key, modifiers: Modifiers) -> Option<PresetRequest> {
        self.problem = None;
        let saving = self.saving.as_mut()?;
        saving.sure = false;
        match key {
            Key::Enter => return self.save(false),
            _ => saving.name.edit(key, modifiers),
        }
        None
    }

    /// Only the button says that it replaces, so only the button does.
    fn save(&mut self, by_button: bool) -> Option<PresetRequest> {
        let name = self.saving.as_ref()?.name.text.trim();
        if name.is_empty() {
            self.problem = Some(PresetProblem::NoName);
            return None;
        }
        let taken = self.taken(name);
        if taken.is_some_and(|name| self.is_factory(name)) {
            self.problem = Some(PresetProblem::FactoryName);
            return None;
        }
        if taken.is_some() && !by_button {
            self.problem = Some(PresetProblem::NameTaken);
            return None;
        }
        Some(PresetRequest::Save {
            replace: taken.is_some(),
            name: taken.map_or(name, String::as_str).to_string(),
        })
    }
}
