//! What JavaScript calls. Numbers go in and out as they are. For anything longer it asks where in the
//! module's memory something is, and reads or writes it there between two calls.
//!
//! The names begin with `page_` or `player_`, for the one of the two that a memory holds. Marking the
//! names is the only unsafe thing here: no other library may have the same ones.
#![allow(unsafe_code)]

use crate::messages::LENGTH;
use crate::page::Page;
use crate::player::Player;
use asd4op_ui::{Button, DOWNLOADS, FONT, Key, Modifiers, UPRIGHT_HEIGHT, UPRIGHT_WIDTH};
use std::cell::RefCell;

/// Room for the text of one key.
const LONGEST_TEXT: usize = 64;

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    static TEXT: RefCell<[u8; LONGEST_TEXT]> = const { RefCell::new([0; LONGEST_TEXT]) };
}

/// # Panics
/// Before [`page_new`].
fn page<T>(act: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with_borrow_mut(|page| act(page.as_mut().expect("no page yet")))
}

/// # Panics
/// Before [`player_new`].
fn player<T>(act: impl FnOnce(&mut Player) -> T) -> T {
    PLAYER.with_borrow_mut(|player| act(player.as_mut().expect("no player yet")))
}

/// The text of so many bytes that the page has left.
fn text(len: usize) -> String {
    TEXT.with_borrow(|text| String::from_utf8_lossy(&text[..len.min(LONGEST_TEXT)]).into_owned())
}

/// Shift is 1, Alt 2, and Control, or Command on a Mac, 4.
fn modifiers(held: u32) -> Modifiers {
    Modifiers {
        shift: held & 1 != 0,
        alt: held & 2 != 0,
        control: held & 4 != 0,
    }
}

fn button(is_left: bool) -> Button {
    if is_left { Button::Left } else { Button::Other }
}

#[unsafe(no_mangle)]
pub extern "C" fn page_new() {
    PAGE.set(Some(Page::new()));
}

/// The canvas has so many pixels, and `density` of them side by side are one of the page. `upright` is
/// the screen in pieces for a phone, which needs the shape that [`page_upright_shape`] gives.
#[unsafe(no_mangle)]
pub extern "C" fn page_resize(width: u16, height: u16, upright: bool, density: f64) {
    page(|page| page.resize(width, height, upright, density));
}

/// The file of the screen's font, for the text beside the canvas.
#[unsafe(no_mangle)]
pub extern "C" fn page_font() -> *const u8 {
    FONT.as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn page_font_len() -> usize {
    FONT.len()
}

/// The height of the upright screen for a width of 1.
#[unsafe(no_mangle)]
pub extern "C" fn page_upright_shape() -> f64 {
    UPRIGHT_HEIGHT / UPRIGHT_WIDTH
}

/// Goes to the preset whose name, in so many bytes, is where the text of a key goes. Returns whether
/// there is one.
#[unsafe(no_mangle)]
pub extern "C" fn page_open_preset(name_len: usize) -> bool {
    let name = text(name_len);
    page(|page| page.open_preset(&name))
}

/// A finger touches the canvas. Returns whether it plays or holds something, so that the page has to
/// stay where it is.
#[unsafe(no_mangle)]
pub extern "C" fn page_finger_down(id: i32, x: f64, y: f64, now: f64) -> bool {
    page(|page| {
        page.put_finger(id, (x, y), now);
        page.fingers.hold()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn page_finger_moved(id: i32, x: f64, y: f64) {
    page(|page| page.move_finger(id, (x, y)));
}

/// Whether any finger plays or holds something.
#[unsafe(no_mangle)]
pub extern "C" fn page_fingers_hold() -> bool {
    page(|page| page.fingers.hold())
}

/// `presses` is whether it went up where it was, and was not taken by the browser to move the page.
#[unsafe(no_mangle)]
pub extern "C" fn page_finger_up(id: i32, presses: bool, now: f64) {
    page(|page| page.lift_finger(id, presses, now));
}

/// How many areas of the picture have changed.
#[unsafe(no_mangle)]
pub extern "C" fn page_update(now: f64) -> usize {
    page(|page| {
        page.update(now);
        page.areas.len() / 4
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn page_areas() -> *const u32 {
    page(|page| page.areas.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn page_pixels() -> *const u32 {
    page(|page| page.pixels.as_ptr())
}

/// 1 if the keyboard is to be shown, 0 if it is to be hidden, and -1 if nothing was asked.
#[unsafe(no_mangle)]
pub extern "C" fn page_asked_keyboard() -> i32 {
    page(|page| page.take_asked_room().map_or(-1, i32::from))
}

/// The length of the address to open, which is then where the text of a key goes, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn page_address_to_open() -> usize {
    if !page(|page| page.take_opens_downloads()) {
        return 0;
    }
    TEXT.with_borrow_mut(|text| text[..DOWNLOADS.len()].copy_from_slice(DOWNLOADS.as_bytes()));
    DOWNLOADS.len()
}

#[unsafe(no_mangle)]
pub extern "C" fn page_pointer_moved(x: f64, y: f64, held: u32) {
    page(|page| page.move_pointer(x, y, modifiers(held)));
}

#[unsafe(no_mangle)]
pub extern "C" fn page_pointer_left() {
    page(Page::leave);
}

#[unsafe(no_mangle)]
pub extern "C" fn page_button_pressed(is_left: bool, held: u32, now: f64) {
    page(|page| page.press_button(button(is_left), modifiers(held), now));
}

#[unsafe(no_mangle)]
pub extern "C" fn page_button_released(is_left: bool) {
    page(|page| page.release_button(button(is_left)));
}

#[unsafe(no_mangle)]
pub extern "C" fn page_scrolled(steps: f64, held: u32, now: f64) -> bool {
    page(|page| page.scroll(steps, modifiers(held), now))
}

/// Where the text of a key goes, in UTF-8.
#[unsafe(no_mangle)]
pub extern "C" fn page_text() -> *mut u8 {
    TEXT.with_borrow_mut(|text| text.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn page_text_room() -> usize {
    LONGEST_TEXT
}

/// A key: 0 is one that writes the text of so many bytes, and the others are in the order below.
/// Returns whether the screen had a use for it.
#[unsafe(no_mangle)]
pub extern "C" fn page_key_pressed(which: u32, text_len: usize, held: u32) -> bool {
    let key = match which {
        0 => Key::Text(text(text_len)),
        1 => Key::Enter,
        2 => Key::Escape,
        3 => Key::Tab,
        4 => Key::Backspace,
        5 => Key::Delete,
        6 => Key::Left,
        7 => Key::Right,
        _ => Key::Other,
    };
    page(|page| page.press_key(key, modifiers(held)))
}

#[unsafe(no_mangle)]
pub extern "C" fn page_is_typing() -> bool {
    page(|page| page.is_typing())
}

#[unsafe(no_mangle)]
pub extern "C" fn page_focus_lost() {
    page(Page::lose_focus);
}

#[unsafe(no_mangle)]
pub extern "C" fn page_note_pressed(key: u8, velocity: f32) {
    page(|page| page.press_note(key, velocity));
}

#[unsafe(no_mangle)]
pub extern "C" fn page_note_released(key: u8) {
    page(|page| page.release_note(key));
}

#[unsafe(no_mangle)]
pub extern "C" fn page_midi(status: u8, first: u8, second: u8) {
    page(|page| page.midi([status, first, second]));
}

#[unsafe(no_mangle)]
pub extern "C" fn page_midi_unplugged() {
    page(Page::release_midi);
}

/// How many numbers say what was played since [`page_forget_played`].
#[unsafe(no_mangle)]
pub extern "C" fn page_played_len() -> usize {
    page(|page| {
        page.play_screen();
        page.played.numbers().len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn page_played() -> *const f32 {
    page(|page| page.played.numbers().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn page_forget_played() {
    page(|page| page.played.clear());
}

/// The number of the rules if the sound's values have changed since the last call, or else -1.
#[unsafe(no_mangle)]
pub extern "C" fn page_collect_values() -> f64 {
    page(|page| page.collect_values().map_or(-1.0, f64::from))
}

#[unsafe(no_mangle)]
pub extern "C" fn page_values() -> *const f32 {
    page(|page| page.values.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn page_values_len() -> usize {
    page(|page| page.values.len())
}

/// The operator whose drawn wave has changed since the last call, or -1 if there is no other.
#[unsafe(no_mangle)]
pub extern "C" fn page_collect_tables() -> i32 {
    page(|page| page.collect_tables().map_or(-1, |operator| operator as i32))
}

#[unsafe(no_mangle)]
pub extern "C" fn page_tables() -> *const f32 {
    page(|page| page.tables.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn page_tables_len() -> usize {
    page(|page| page.tables.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_new(sample_rate: f32) {
    PLAYER.set(Some(Player::new(sample_rate)));
}

#[unsafe(no_mangle)]
pub extern "C" fn player_values() -> *mut f32 {
    player(|player| player.values.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_values_len() -> usize {
    player(|player| player.values.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_take_values(rules: u32) {
    player(|player| player.take_values(rules));
}

#[unsafe(no_mangle)]
pub extern "C" fn player_tables() -> *mut f32 {
    player(|player| player.tables.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_tables_len() -> usize {
    player(|player| player.tables.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_take_tables(operator: usize) {
    player(|player| player.take_tables(operator));
}

/// One thing that was played, as [`page_played`] has it.
#[unsafe(no_mangle)]
pub extern "C" fn player_play(what: f32, key: f32, value: f32) {
    const { assert!(LENGTH == 3) };
    player(|player| player.play([what, key, value]));
}

#[unsafe(no_mangle)]
pub extern "C" fn player_render(frames: usize) {
    player(|player| player.render(frames));
}

/// How long the last block took, in milliseconds.
#[unsafe(no_mangle)]
pub extern "C" fn player_took(ms: f64) {
    player(|player| player.took(ms));
}

/// How many voices sounded in it.
#[unsafe(no_mangle)]
pub extern "C" fn player_voices() -> usize {
    player(|player| player.voices())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_left() -> *const f32 {
    player(|player| player.left.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn player_right() -> *const f32 {
    player(|player| player.right.as_ptr())
}

/// The tempo for what follows a song, in beats per minute.
#[unsafe(no_mangle)]
pub extern "C" fn player_set_tempo(tempo: f64) {
    player(|player| player.set_tempo(tempo));
}
