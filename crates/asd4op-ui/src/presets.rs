//! Presets as the screen knows them: which one the sound came from, the state of the sheet to search
//! and load them, and that of the panel to save and delete them. The files are the caller's.

use crate::input::{Key, Modifiers};
use crate::preset_category::{PresetCategory, preset_kind};
use crate::preset_sheet::{PER_PAGE, SheetPart};
use crate::save_panel::PanelPart;
use crate::text_field;
use asd4op_engine::{Levels, NUM_OPS, Phases};
use std::mem;

/// What the user wants done with the presets. The caller answers with
/// [`Controls::list_presets`](crate::Controls::list_presets),
/// [`Controls::set_factory_presets`](crate::Controls::set_factory_presets),
/// [`Controls::set_preset`](crate::Controls::set_preset),
/// [`Controls::offer_way_back`](crate::Controls::offer_way_back),
/// [`Controls::close_presets`](crate::Controls::close_presets),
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
        /// The phases of their partials.
        phases: Box<[Phases; NUM_OPS]>,
    },
}

impl SavedSound {
    /// Whether the values or the drawn waves are others than those saved, with the precision
    /// they are saved in.
    fn differs(
        &self,
        values: &dyn Fn(usize) -> f64,
        levels: &[Levels; NUM_OPS],
        partial_phases: &[Phases; NUM_OPS],
    ) -> bool {
        match self {
            SavedSound::Nowhere => false,
            SavedSound::Lost => true,
            SavedSound::Values {
                values: saved,
                drawn,
                phases,
            } => {
                **drawn != *levels
                    || **phases != *partial_phases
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

/// What the tiles of the sheet are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetContent {
    /// The categories.
    #[default]
    Overview,
    /// The presets of one.
    Category(PresetCategory),
    /// What the search finds among all presets.
    Found,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresetSheet {
    pub content: SheetContent,
    /// The user has saved a preset, so there is a category for them.
    pub has_own: bool,
    /// The one in the overview that the current preset is in.
    pub current_category: Option<PresetCategory>,
    /// The first tile is the sound of a new asd.4op, and those of the names follow. It is so on the
    /// first page of all presets, but not of a search: what the user types is the name of a preset,
    /// so Enter never loads anything else.
    pub new_sound: bool,
    /// Those on the page that is shown. None in the overview.
    pub names: Vec<String>,
    /// Those of `names` that are factory sounds and not the user's own.
    pub factory: Vec<String>,
    /// Counted from 0.
    pub page: usize,
    /// As many as it takes for the category, or for all that the search finds.
    pub pages: usize,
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
    /// The one that is open, or `None` for the overview. A search leaves it as it is, to come back
    /// to.
    category: Option<PresetCategory>,
    in_category: Pages,
    search: PresetField,
    found: Pages,
    saving: Option<Saving>,
    problem: Option<PresetProblem>,
    way_back: bool,
}

/// Presets on pages, one of which is shown.
#[derive(Default)]
struct Pages {
    /// The places of the presets among all names, in the order to show them. Kept, because the
    /// screen asks for them much more often than they change.
    presets: Vec<usize>,
    /// The sound of a new asd.4op comes before them.
    new_sound: bool,
    /// The one that is shown.
    page: usize,
}

impl Pages {
    /// How many tiles come before those of the presets.
    fn tiles_before(&self) -> usize {
        usize::from(self.new_sound)
    }

    fn count(&self) -> usize {
        let tiles = self.tiles_before() + self.presets.len();
        tiles.div_ceil(PER_PAGE).max(1)
    }

    /// The presets on the page that is shown, and those after it.
    fn shown_and_later(&self) -> &[usize] {
        let first = (self.page * PER_PAGE).saturating_sub(self.tiles_before());
        self.presets.get(first..).unwrap_or_default()
    }

    fn shows_new_sound(&self) -> bool {
        self.new_sound && self.page == 0
    }

    /// The page is still there afterwards, or the last one is shown instead.
    fn replace(&mut self, presets: Vec<usize>) {
        self.presets = presets;
        self.page = self.page.min(self.count() - 1);
    }

    fn turn_to(&mut self, place: Option<usize>) {
        if let Some(place) = place {
            self.page = (self.tiles_before() + place) / PER_PAGE;
        }
    }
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
        phases: &[Phases; NUM_OPS],
    ) -> PresetView {
        PresetView {
            current: self.current.clone(),
            changed: self.sound.differs(values, drawn, phases),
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
        let pages = self.shown();
        let new_sound = pages.shows_new_sound();
        let room = PER_PAGE - usize::from(new_sound);
        let shown = pages.shown_and_later().iter().take(room);
        let names: Vec<String> = shown.map(|place| self.names[*place].clone()).collect();
        let factory = names.iter().filter(|name| self.is_factory(name));
        PresetSheet {
            content: match self.category {
                _ if self.has_search() => SheetContent::Found,
                Some(category) => SheetContent::Category(category),
                None => SheetContent::Overview,
            },
            has_own: self.has_own(),
            current_category: self.category_of_current(),
            new_sound,
            factory: factory.cloned().collect(),
            names,
            page: pages.page,
            pages: pages.count(),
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

    fn shown(&self) -> &Pages {
        if self.has_search() {
            &self.found
        } else {
            &self.in_category
        }
    }

    fn shown_mut(&mut self) -> &mut Pages {
        if self.has_search() {
            &mut self.found
        } else {
            &mut self.in_category
        }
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

    fn is_in(&self, category: PresetCategory, name: &String) -> bool {
        match category {
            PresetCategory::All => true,
            PresetCategory::Mine => !self.is_factory(name),
            PresetCategory::Kind(kind) => preset_kind(name) == Some(kind),
        }
    }

    /// Its kind, or "mine" for a preset of the user that has none.
    fn category_of_current(&self) -> Option<PresetCategory> {
        let current = self.current.as_ref()?;
        let is_own = self.names.contains(current) && !self.is_factory(current);
        let kind = preset_kind(current).map(PresetCategory::Kind);
        kind.or(is_own.then_some(PresetCategory::Mine))
    }

    /// The preset that has a name already.
    fn taken(&self, name: &str) -> Option<&String> {
        let mut names = self.names.iter();
        let exact = names.clone().find(|other| *other == name);
        exact.or_else(|| names.find(|other| same_letters(other, name)))
    }

    /// The sheet opens where the user left it, but with nothing searched for, and at the current
    /// preset if that is there.
    pub(crate) fn open_sheet(&mut self) -> PresetRequest {
        self.search = PresetField::default();
        // The names come next, and turn to the current preset if it was not there before.
        self.in_category.presets.clear();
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
        let new_in_category = self.place_of_current(&self.in_category).is_none();
        let newly_found = self.place_of_current(&self.found).is_none();
        self.names = names;
        self.fill_category();
        self.find_again();
        if new_in_category {
            self.turn_category_to_current();
        }
        if newly_found {
            self.turn_found_to_current();
        }
    }

    /// Follows [`Self::list`]. Only now is it known which presets are the user's own.
    pub(crate) fn set_factory(&mut self, names: Vec<String>) {
        let is_other = self.factory != names;
        self.factory = names;
        if self.category != Some(PresetCategory::Mine) {
            return;
        }
        if !self.has_own() {
            self.open(None);
        } else if is_other {
            self.fill_category();
            self.turn_category_to_current();
        }
    }

    /// For other names or another category.
    fn fill_category(&mut self) {
        let places = 0..self.names.len();
        let presets = match self.category {
            Some(category) => places
                .filter(|place| self.is_in(category, &self.names[*place]))
                .collect(),
            None => Vec::new(),
        };
        self.in_category.new_sound = self.category == Some(PresetCategory::All);
        self.in_category.replace(presets);
    }

    /// For other names or another search.
    fn find_again(&mut self) {
        self.found.replace(find(&self.names, &self.search.text));
    }

    /// A category, or the overview.
    fn open(&mut self, category: Option<PresetCategory>) {
        self.category = category;
        self.in_category.page = 0;
        self.fill_category();
        self.turn_category_to_current();
    }

    pub(crate) fn set_current(&mut self, name: Option<String>, sound: SavedSound) {
        self.current = name;
        self.sound = sound;
        self.turn_category_to_current();
        self.turn_found_to_current();
    }

    pub(crate) fn offer_way_back(&mut self, offered: bool) {
        self.way_back = offered;
    }

    fn place_of_current(&self, pages: &Pages) -> Option<usize> {
        let current = self.current.as_ref()?;
        let mut presets = pages.presets.iter();
        presets.position(|place| self.names[*place] == *current)
    }

    fn turn_category_to_current(&mut self) {
        let place = self.place_of_current(&self.in_category);
        self.in_category.turn_to(place);
    }

    fn turn_found_to_current(&mut self) {
        let place = self.place_of_current(&self.found);
        self.found.turn_to(place);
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
                let place = *self.shown().shown_and_later().get(index)?;
                return Some(PresetRequest::Load(self.names[place].clone()));
            }
            SheetPart::PreviousPage => {
                let pages = self.shown_mut();
                pages.page = pages.page.checked_sub(1).unwrap_or(pages.count() - 1);
            }
            SheetPart::NextPage => {
                let pages = self.shown_mut();
                pages.page = (pages.page + 1) % pages.count();
            }
            SheetPart::Search => self.search.press(was_searching),
            SheetPart::Category(category) => self.open(Some(category)),
            SheetPart::Overview => self.open(None),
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
                let first = *self.found.presets.first()?;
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
        self.found.page = 0;
        self.find_again();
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
