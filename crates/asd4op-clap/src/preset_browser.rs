//! What becomes of the user's wishes about presets: reads, writes and deletes the files, changes
//! the sound, and tells the screen. For the window's thread.

use crate::params::{Params, Sound};
use crate::preset_folder::sort_key;
use crate::preset_library::{Listed, PresetLibrary, is_same_name};
use asd4op_ui::{Controls, PresetProblem, PresetRequest, SavedSound};
use std::sync::Arc;

pub(crate) struct PresetBrowser {
    params: Arc<Params>,
    library: PresetLibrary,
    current: Option<String>,
    /// How many projects had been loaded when `current` was up to date.
    seen_loads: u32,
}

impl PresetBrowser {
    pub(crate) fn new(
        params: Arc<Params>,
        library: PresetLibrary,
        controls: &mut Controls,
    ) -> Self {
        let mut browser = Self {
            params,
            library,
            current: None,
            seen_loads: 0,
        };
        browser.show_project(controls);
        browser
    }

    /// Shows the preset of a project that was loaded since the last time. Returns whether there
    /// was one.
    pub(crate) fn follow_project(&mut self, controls: &mut Controls) -> bool {
        let is_new = self.params.preset.loads() != self.seen_loads;
        if is_new {
            self.show_project(controls);
        }
        is_new
    }

    fn show_project(&mut self, controls: &mut Controls) {
        (self.current, self.seen_loads) = self.params.preset.get();
        let saved = match &self.current {
            _ if !self.library.can_save() => SavedSound::Nowhere,
            None => self.saved(&self.params.new_sound()),
            Some(name) => match self.read(name) {
                Some(sound) => self.saved(&sound),
                None => SavedSound::Lost,
            },
        };
        controls.set_preset(self.current.clone(), saved);
    }

    /// The values in the order of the table with their ids, and the drawn levels.
    fn saved(&self, sound: &Sound) -> SavedSound {
        if !self.library.can_save() {
            return SavedSound::Nowhere;
        }
        let ids = self.params.table().iter().map(|def| def.id);
        SavedSound::Values {
            values: ids.zip(sound.values.iter().copied()).collect(),
            drawn: Box::new(sound.drawn),
        }
    }

    /// The sound of a preset, unless its file is missing or broken.
    fn read(&self, name: &str) -> Option<Sound> {
        self.read_own(name).or_else(|| self.read_factory(name))
    }

    fn read_own(&self, name: &str) -> Option<Sound> {
        let content = self.library.load_own(name).ok()?;
        self.params.sound_of(&content).ok()
    }

    fn read_factory(&self, name: &str) -> Option<Sound> {
        self.params.sound_of(self.library.load_factory(name)?).ok()
    }

    /// The sound of one of all presets, unless it is broken or one of the user's own takes its
    /// place.
    fn read_listed(&self, all: &[Listed], place: usize) -> Option<Sound> {
        let Listed { name, is_factory } = &all[place];
        if !is_factory {
            return self.read_own(name);
        }
        // Presets with the same name are next to each other. A broken one takes no place.
        let is_same = |other: &&Listed| is_same_name(&other.name, name);
        let before = all[..place].iter().rev().take_while(is_same);
        let after = all[place + 1..].iter().take_while(is_same);
        let is_replaced = before
            .chain(after)
            .any(|other| !other.is_factory && self.read_own(&other.name).is_some());
        if is_replaced {
            None
        } else {
            self.read_factory(name)
        }
    }

    pub(crate) fn carry_out(&mut self, request: PresetRequest, controls: &mut Controls) {
        match request {
            PresetRequest::List => {}
            PresetRequest::Load(name) => match self.read(&name) {
                Some(sound) => {
                    self.take(name, &sound, controls);
                    controls.close_presets();
                }
                None => controls.show_preset_problem(PresetProblem::NotLoaded),
            },
            PresetRequest::Previous => self.step(true, controls),
            PresetRequest::Next => self.step(false, controls),
            PresetRequest::Save { name, replace } => self.save(name, replace, controls),
            PresetRequest::Delete(name) => match self.library.delete(&name) {
                Ok(()) => {
                    let defaults = self.saved(&self.params.new_sound());
                    self.set_current(None, defaults, controls);
                }
                Err(problem) => controls.show_preset_problem(problem),
            },
        }
        // Another asd.4op may have changed the folder too.
        if controls.needs_preset_names() {
            self.list(controls);
        }
    }

    fn list(&self, controls: &mut Controls) {
        let all = self.library.list();
        let (mut names, mut factory) = (Vec::new(), Vec::new());
        for (place, preset) in all.iter().enumerate() {
            if self.read_listed(&all, place).is_none() {
                continue;
            }
            names.push(preset.name.clone());
            if preset.is_factory {
                factory.push(preset.name.clone());
            }
        }
        controls.list_presets(names);
        controls.set_factory_presets(factory);
    }

    /// The sound becomes that of a preset.
    fn take(&mut self, name: String, sound: &Sound, controls: &mut Controls) {
        let saved = self.saved(sound);
        if self.set_current(Some(name), saved, controls) {
            self.params.edit_all(&sound.values);
            self.params.take_drawn(sound);
        }
    }

    /// Returns `false` if a project was loaded meanwhile, which then stays as it is.
    fn set_current(
        &mut self,
        name: Option<String>,
        saved: SavedSound,
        controls: &mut Controls,
    ) -> bool {
        let is_set = self.params.preset.set(name.clone(), self.seen_loads);
        if is_set {
            self.current.clone_from(&name);
            controls.set_preset(name, saved);
        }
        is_set
    }

    /// Takes the preset before or after the current one, and goes round at the ends. Skips
    /// those that cannot be read.
    fn step(&mut self, back: bool, controls: &mut Controls) {
        let all = self.library.list();
        // The current one need not be there: then these are the places around its own.
        let current = self.current.as_deref().map(sort_key);
        let (before, after) = match &current {
            Some(current) => (
                all.partition_point(|preset| sort_key(&preset.name) < *current),
                all.partition_point(|preset| sort_key(&preset.name) <= *current),
            ),
            None => (0, 0),
        };
        let read = |place: usize| Some((self.read_listed(&all, place)?, all[place].name.clone()));
        let found = if back {
            let mut places = (0..before).rev().chain((before..all.len()).rev());
            places.find_map(read)
        } else {
            let mut places = (after..all.len()).chain(0..after);
            places.find_map(read)
        };
        if let Some((sound, name)) = found {
            self.take(name, &sound, controls);
        }
    }

    fn save(&mut self, name: String, replace: bool, controls: &mut Controls) {
        let content = self.params.save();
        let saved = self
            .library
            .save(&name, &content, replace)
            // What was written, even if the host has moved a value meanwhile.
            .and_then(|()| {
                let sound = self.params.sound_of(&content);
                sound.map_err(|_| PresetProblem::NotSaved)
            });
        match saved {
            Ok(sound) => {
                let saved = self.saved(&sound);
                self.set_current(Some(name), saved, controls);
                controls.close_saving();
            }
            Err(problem) => controls.show_preset_problem(problem),
        }
    }
}
