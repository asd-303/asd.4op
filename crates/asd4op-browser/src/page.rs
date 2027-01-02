//! The screen, the presets and the keys on the page's own thread. It has no engine: what changes the
//! sound and what is played is collected here for the [`Player`](crate::player::Player) in the audio
//! worklet.

use crate::fingers::Fingers;
use crate::messages::Outbox;
use asd4op_engine::{Levels, NUM_OPS, Phases};
use asd4op_instrument::factory_sounds::FACTORY_SOUNDS;
use asd4op_instrument::live_screen::{LiveScreen, Zoom};
use asd4op_instrument::params::{PARAMS, Params};
use asd4op_instrument::preset_folder::PresetFolder;
use asd4op_instrument::preset_library::PresetLibrary;
use asd4op_instrument::screen_keyboard::Players;
use asd4op_instrument::settings::SettingsFile;
use asd4op_instrument::system_opener::SystemOpener;
use asd4op_ui::{Button, Input, Instant, Key, Modifiers, PixelArea};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Page {
    params: Arc<Params>,
    pub(crate) live: LiveScreen,
    players: Players,
    /// What was played since the worklet was last told.
    pub played: Outbox,
    /// The keys held on the computer's keyboard and on MIDI keyboards. One that both hold sounds until
    /// both have let go.
    typed: u128,
    midi: u128,
    pub(crate) fingers: Fingers,
    /// Pixels of the canvas for each one of the page.
    pub(crate) density: f64,
    /// The part of the screen that the pointer holds something in.
    held: Option<Zoom>,
    /// Presses do not say where they are.
    pointer: (f64, f64),
    window: (u16, u16),
    /// The picture as a canvas takes it: red, green, blue and alpha, from the lowest byte.
    pub pixels: Vec<u32>,
    /// What of it the last update changed: left, top, width and height of each part.
    pub areas: Vec<u32>,
    /// The values as the worklet has them, none before it was told any.
    pub values: Vec<f32>,
    rules: Option<u32>,
    drawn: [(Levels, Phases); NUM_OPS],
    /// The tables of the drawn wave that was collected last.
    pub tables: Vec<f32>,
    /// The user has clicked the link to the downloads.
    opens_downloads: Arc<AtomicBool>,
}

fn bit(key: u8) -> u128 {
    1u128.checked_shl(key.into()).unwrap_or(0)
}

/// The keys in a set.
fn keys(set: u128) -> impl Iterator<Item = u8> {
    (0..128).filter(move |key| set & bit(*key) != 0)
}

/// A time on the page's clock, in milliseconds.
#[cfg(target_family = "wasm")]
pub(crate) fn instant(ms: f64) -> Instant {
    Instant::at(ms)
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn instant(ms: f64) -> Instant {
    static OPENED: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    *OPENED + std::time::Duration::from_secs_f64(ms / 1000.0)
}

/// Remembers that the page has to open the downloads, the only thing the screen ever opens.
#[cfg(target_family = "wasm")]
fn opener(opens: &Arc<AtomicBool>) -> SystemOpener {
    let opens = Arc::clone(opens);
    SystemOpener::with(move |_| {
        opens.store(true, Ordering::Relaxed);
        Ok(())
    })
}

#[cfg(not(target_family = "wasm"))]
fn opener(_opens: &Arc<AtomicBool>) -> SystemOpener {
    SystemOpener::none()
}

impl Default for Page {
    fn default() -> Self {
        Self::new()
    }
}

impl Page {
    /// A new asd.4op with the factory sounds. Nothing is remembered from one visit to the next.
    pub fn new() -> Self {
        let params = Arc::new(Params::default());
        let presets = PresetLibrary::new(PresetFolder::none(), FACTORY_SOUNDS);
        let opens_downloads = Arc::default();
        let mut live = LiveScreen::new(Arc::clone(&params), SettingsFile::none(), presets)
            .opening_with(opener(&opens_downloads));
        // Who comes to a page has no other keyboard in sight.
        live.show_keyboard(true);
        Self {
            players: Players::new(&params.keyboard),
            live,
            played: Outbox::default(),
            typed: 0,
            midi: 0,
            fingers: Fingers::default(),
            density: 1.0,
            held: None,
            pointer: (0.0, 0.0),
            window: (0, 0),
            pixels: Vec::new(),
            areas: Vec::new(),
            values: Vec::new(),
            rules: None,
            drawn: std::array::from_fn(|operator| {
                let drawn = params.drawn_waves();
                (drawn.levels(operator), drawn.phases(operator))
            }),
            tables: Vec::new(),
            opens_downloads,
            params,
        }
    }

    /// The canvas has so many pixels, and so many of them are one of the page. `upright` is the screen in
    /// pieces for a phone, for which the canvas has another shape.
    pub fn resize(&mut self, width: u16, height: u16, upright: bool, density: f64) {
        self.window = (width, height);
        self.density = density;
        self.pixels = vec![0; usize::from(width) * usize::from(height)];
        self.live.resize(width, height);
        self.live.set_upright(upright);
    }

    /// Brings the pixels up to date and says in [`Self::areas`] which have changed.
    pub fn update(&mut self, now: f64) {
        self.live.pass_time(instant(now));
        self.play_screen();
        self.areas.clear();
        for area in self.live.update() {
            self.live.copy(area, &mut self.pixels);
            self.order_colours(area);
            let PixelArea {
                x,
                y,
                width,
                height,
            } = area;
            self.areas.extend([x, y, width, height].map(u32::from));
        }
    }

    /// From `0xFFRRGGBB`, which windows take, to `0xFFBBGGRR`.
    fn order_colours(&mut self, area: PixelArea) {
        let (left, width) = (usize::from(area.x), usize::from(area.width));
        let rows = self.pixels.chunks_exact_mut(usize::from(self.window.0));
        for row in rows
            .skip(usize::from(area.y))
            .take(usize::from(area.height))
        {
            for pixel in &mut row[left..left + width] {
                *pixel = pixel.swap_bytes().rotate_right(8);
            }
        }
    }

    /// Whether the user wants the keyboard shown or hidden, for which the canvas needs another shape,
    /// if there is something new about it.
    pub fn take_asked_room(&self) -> Option<bool> {
        self.params.keyboard.take_asked_room()
    }

    pub fn take_opens_downloads(&self) -> bool {
        self.opens_downloads.swap(false, Ordering::Relaxed)
    }

    /// `x` and `y` are in pixels of the canvas.
    pub fn move_pointer(&mut self, x: f64, y: f64, modifiers: Modifiers) {
        self.pointer = (x, y);
        let at = match self.held {
            Some(zoom) => zoom.place(x, y),
            None => self.live.place(x, y),
        };
        self.live.handle(Input::Move { at, modifiers });
    }

    pub fn press_button(&mut self, button: Button, modifiers: Modifiers, now: f64) {
        let (x, y) = self.pointer;
        if self.live.press_operators(x, y) {
            return;
        }
        self.held = self.live.zoom_at(x, y);
        self.live.handle(Input::Press {
            at: self.live.place(x, y),
            button,
            modifiers,
            time: instant(now),
        });
    }

    pub fn release_button(&mut self, button: Button) {
        self.held = None;
        self.live.handle(Input::Release { button });
    }

    pub fn leave(&mut self) {
        self.live.handle(Input::PointerLeft);
    }

    /// Goes to a preset. Returns whether there is one of that name.
    pub fn open_preset(&mut self, name: &str) -> bool {
        self.live.open_preset(name)
    }

    /// A finger plays a key.
    pub(crate) fn play_key(&mut self, key: u8, velocity: f32) {
        (self.players).press(key, velocity, &self.params.keyboard, &mut self.played);
    }

    /// The wheel turned by so many notches, up being positive. Returns whether there is something to turn.
    pub fn scroll(&mut self, steps: f64, modifiers: Modifiers, now: f64) -> bool {
        let (x, y) = self.pointer;
        let at = self.live.place(x, y);
        self.live.handle(Input::Scroll {
            at,
            steps,
            modifiers,
            time: instant(now),
        })
    }

    /// Returns whether the screen had a use for the key. If not, it may play a note.
    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) -> bool {
        self.live.handle(Input::Key { key, modifiers })
    }

    pub fn is_typing(&self) -> bool {
        self.live.is_typing()
    }

    /// The page no longer gets the keys that are let go of, so none may go on sounding.
    pub fn lose_focus(&mut self) {
        self.live.handle(Input::FocusLost);
        self.lift_all_fingers();
        self.release_typed();
        self.play_screen();
    }

    /// Passes on what was played on the screen.
    pub fn play_screen(&mut self) {
        (self.players).play_screen(&self.params.keyboard, &mut self.played);
    }

    /// A key of the computer's keyboard plays a note.
    pub fn press_note(&mut self, key: u8, velocity: f32) {
        self.typed |= bit(key);
        (self.players).press(key, velocity, &self.params.keyboard, &mut self.played);
    }

    pub fn release_note(&mut self, key: u8) {
        self.typed &= !bit(key);
        self.let_go(key);
    }

    pub fn release_typed(&mut self) {
        for key in keys(self.typed) {
            self.release_note(key);
        }
    }

    pub fn midi(&mut self, message: [u8; 3]) {
        let keyboard = &self.params.keyboard;
        match message {
            [status, key, velocity] if status & 0xF0 == 0x90 && velocity > 0 => {
                self.midi |= bit(key);
            }
            [status, key, _] if matches!(status & 0xF0, 0x80 | 0x90) => {
                self.midi &= !bit(key);
                return self.let_go(key);
            }
            // All sound off, or all notes off.
            [status, 120 | 123, _] if status & 0xF0 == 0xB0 => (self.typed, self.midi) = (0, 0),
            _ => {}
        }
        self.players.midi(message, keyboard, &mut self.played);
    }

    /// A MIDI keyboard was unplugged, and no one is left to let go of its keys and wheels.
    pub fn release_midi(&mut self) {
        for key in keys(self.midi) {
            self.midi &= !bit(key);
            self.let_go(key);
        }
        (self.players).reset_wheels(&self.params.keyboard, &mut self.played);
    }

    pub(crate) fn let_go(&mut self, key: u8) {
        if (self.typed | self.midi) & bit(key) == 0 && !self.fingers.play(key) {
            (self.players).release(key, &self.params.keyboard, &mut self.played);
        }
    }

    /// The number of the sound's rules if they or a value have changed since the last call. The values
    /// are then in [`Self::values`].
    pub fn collect_values(&mut self) -> Option<u32> {
        let rules = self.params.rules().number();
        // The player has them in the order of the engine.
        let values = || PARAMS.iter().map(|def| self.params.get(def.id) as f32);
        // By their bits, so that nothing is ever different from itself.
        let bits = |value: f32| value.to_bits();
        let is_told = self.rules == Some(rules)
            && values().map(bits).eq(self.values.iter().copied().map(bits));
        if is_told {
            return None;
        }
        self.rules = Some(rules);
        self.values.clear();
        self.values.extend(values());
        Some(rules)
    }

    /// An operator whose drawn wave has changed since it was last given here. Its tables are then in
    /// [`Self::tables`]. To be called until there is none.
    pub fn collect_tables(&mut self) -> Option<usize> {
        let waves = self.params.drawn_waves();
        for (operator, told) in self.drawn.iter_mut().enumerate() {
            let now = (waves.levels(operator), waves.phases(operator));
            if *told != now {
                *told = now;
                if waves.copy_tables(operator, &mut self.tables) {
                    return Some(operator);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::LENGTH;
    use crate::player::Player;

    /// Tells the player what the page has for it, as the page and the worklet do.
    fn tell(page: &mut Page, player: &mut Player) {
        if let Some(rules) = page.collect_values() {
            player.values.copy_from_slice(&page.values);
            player.take_values(rules);
        }
        while let Some(operator) = page.collect_tables() {
            player.tables.copy_from_slice(&page.tables);
            player.take_tables(operator);
        }
        for numbers in page.played.numbers().as_chunks::<LENGTH>().0 {
            player.play(*numbers);
        }
        page.played.clear();
    }

    fn loudest(player: &mut Player, blocks: usize) -> f32 {
        let mut loudest = 0.0f32;
        for _ in 0..blocks {
            player.render(128);
            let both = player.left[..128].iter().chain(&player.right[..128]);
            loudest = both.fold(loudest, |loudest, sample| loudest.max(sample.abs()));
        }
        loudest
    }

    fn notes(page: &Page) -> Vec<(u8, u8)> {
        let numbers = page.played.numbers().as_chunks::<LENGTH>().0;
        numbers.iter().map(|n| (n[0] as u8, n[1] as u8)).collect()
    }

    #[test]
    fn a_typed_note_sounds_until_the_page_loses_the_focus() {
        let (mut page, mut player) = (Page::new(), Player::new(48_000.0));
        tell(&mut page, &mut player);
        assert_eq!(loudest(&mut player, 8), 0.0);
        page.press_note(60, 0.8);
        tell(&mut page, &mut player);
        assert!(loudest(&mut player, 100) > 0.01);
        page.lose_focus();
        tell(&mut page, &mut player);
        loudest(&mut player, 3000);
        assert_eq!(loudest(&mut player, 8), 0.0);
    }

    #[test]
    fn a_key_held_twice_sounds_until_both_let_go() {
        let mut page = Page::new();
        page.press_note(60, 0.8);
        page.midi([0x90, 60, 100]);
        page.midi([0x80, 60, 0]);
        assert_eq!(notes(&page), [(0, 60), (0, 60)]);
        page.release_note(60);
        assert_eq!(notes(&page).last(), Some(&(1, 60)));

        page.played.clear();
        page.midi([0x90, 62, 100]);
        page.press_note(62, 0.8);
        page.release_typed();
        assert_eq!(notes(&page).len(), 2);
        page.release_midi();
        assert_eq!(notes(&page)[2..], [(1, 62), (6, 0)], "the wheels too");
    }

    #[test]
    fn values_are_collected_once_for_each_change() {
        let mut page = Page::new();
        assert!(page.collect_values().is_some());
        assert_eq!(page.collect_values(), None);
        page.params.edit(asd4op_engine::params::GAIN, -3.0);
        assert!(page.collect_values().is_some());
        assert_eq!(page.collect_values(), None);
        assert_eq!(page.collect_tables(), None);
        page.params.drawn_waves().set_levels(2, &[0.5, 0.5]);
        assert_eq!(page.collect_tables(), Some(2));
        assert_eq!(page.collect_tables(), None);
    }

    #[test]
    fn the_picture_is_in_the_order_of_a_canvas() {
        let mut page = Page::new();
        page.resize(960, 640, false, 1.0);
        page.update(0.0);
        assert_eq!(page.areas, [0, 0, 960, 640]);
        // The background, which has less blue than red.
        let [red, _, blue, alpha] = page.pixels[0].to_le_bytes();
        assert!(alpha == 255 && red > blue, "{red} {blue}");
        page.update(20.0);
        assert!(page.areas.is_empty());
    }
}
