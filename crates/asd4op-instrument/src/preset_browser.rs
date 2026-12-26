//! What becomes of the user's wishes about presets: reads, writes and deletes the files, changes
//! the sound, and tells the screen. For the window's thread.

use crate::params::{Params, Sound};
use crate::preset_folder::sort_key;
use crate::preset_library::{Listed, PresetLibrary, is_same_name};
use crate::preset_name::WayBack;
use asd4op_ui::{Controls, PresetProblem, PresetRequest, SavedSound};
use std::sync::Arc;

pub(crate) struct PresetBrowser {
    params: Arc<Params>,
    library: PresetLibrary,
    current: Option<String>,
    /// The sound of `current` without the user's changes, or of a new asd.4op. `None` if its file
    /// is missing or broken.
    saved: Option<Sound>,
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
            saved: None,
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
        let (name, loads) = self.params.preset.get();
        self.seen_loads = loads;
        let saved = self.saved_as(name.as_deref());
        self.show(name, saved, controls);
    }

    /// The sound of a preset, or of a new asd.4op without one.
    fn saved_as(&self, name: Option<&str>) -> Option<Sound> {
        match name {
            Some(name) => self.read(name),
            None => Some(self.params.new_sound()),
        }
    }

    /// Shows which preset the sound comes from, which is `saved` without the user's changes.
    fn show(&mut self, name: Option<String>, saved: Option<Sound>, controls: &mut Controls) {
        let sound = match &saved {
            _ if !self.library.can_save() => SavedSound::Nowhere,
            None => SavedSound::Lost,
            // The values in the order of the table with their ids, and the drawn waves.
            Some(sound) => {
                let ids = self.params.table().iter().map(|def| def.id);
                SavedSound::Values {
                    values: ids.zip(sound.values.iter().copied()).collect(),
                    drawn: Box::new(sound.drawn),
                    phases: Box::new(sound.phases),
                }
            }
        };
        self.current.clone_from(&name);
        self.saved = saved;
        controls.set_preset(name, sound);
        controls.offer_way_back(self.params.preset.has_way_back());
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

    /// Opens a preset by its name. Returns whether there is one that is not broken.
    pub(crate) fn open(&mut self, name: &str, controls: &mut Controls) -> bool {
        let sound = self.read(name);
        let is_there = sound.is_some();
        if let Some(sound) = sound {
            self.take(Some(name.to_string()), sound, controls);
        }
        is_there
    }

    pub(crate) fn carry_out(&mut self, request: PresetRequest, controls: &mut Controls) {
        match request {
            PresetRequest::List => {}
            PresetRequest::Load(name) => match self.read(&name) {
                Some(sound) => {
                    self.take(Some(name), sound, controls);
                    controls.close_presets();
                }
                None => controls.show_preset_problem(PresetProblem::NotLoaded),
            },
            PresetRequest::New => {
                self.take(None, self.params.new_sound(), controls);
                controls.close_presets();
            }
            PresetRequest::Back => self.go_back(controls),
            PresetRequest::Previous => self.step(true, controls),
            PresetRequest::Next => self.step(false, controls),
            PresetRequest::Save { name, replace } => self.save(name, replace, controls),
            PresetRequest::Delete(name) => match self.library.delete(&name) {
                Ok(()) => {
                    let new = self.params.new_sound();
                    self.set_current(None, Some(new), controls);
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

    /// The sound becomes that of a preset, or of a new asd.4op.
    fn take(&mut self, name: Option<String>, sound: Sound, controls: &mut Controls) {
        let replaced = self.changes();
        if !self.params.preset.set(name.clone(), self.seen_loads) {
            return;
        }
        if let Some(replaced) = replaced {
            self.params.preset.keep(replaced, self.seen_loads);
        }
        self.play(&sound);
        self.show(name, Some(sound), controls);
    }

    /// The sound now, if it is saved nowhere. While there is a way back the user has changed
    /// nothing: what differs then was moved by the host, and must not take the place of the
    /// user's own changes.
    fn changes(&self) -> Option<WayBack> {
        if self.params.preset.has_way_back() {
            return None;
        }
        let sound = self.params.sound();
        let is_saved = self
            .saved
            .as_ref()
            .is_some_and(|saved| saved.is_same(&sound));
        (!is_saved).then(|| WayBack {
            name: self.current.clone(),
            sound,
        })
    }

    /// The sound becomes the one that was kept when a preset replaced it.
    fn go_back(&mut self, controls: &mut Controls) {
        let Some(WayBack { name, sound }) = self.params.preset.take_way_back(self.seen_loads)
        else {
            return;
        };
        let saved = self.saved_as(name.as_deref());
        if self.set_current(name, saved, controls) {
            self.play(&sound);
        }
    }

    /// The user has changed the sound that a preset brought, and so is done with the one before.
    pub(crate) fn sound_edited(&mut self, controls: &mut Controls) {
        self.params.preset.forget_way_back();
        controls.offer_way_back(false);
    }

    fn play(&self, sound: &Sound) {
        self.params.take(sound);
    }

    /// Returns `false` if a project was loaded meanwhile, which then stays as it is.
    fn set_current(
        &mut self,
        name: Option<String>,
        saved: Option<Sound>,
        controls: &mut Controls,
    ) -> bool {
        let is_set = self.params.preset.set(name.clone(), self.seen_loads);
        if is_set {
            self.show(name, saved, controls);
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
            self.take(Some(name), sound, controls);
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
                self.set_current(Some(name), Some(sound), controls);
                controls.close_saving();
            }
            Err(problem) => controls.show_preset_problem(problem),
        }
    }
}
