//! The name in the strip and the sheet of presets: what the user does, what is asked of the
//! caller, and what the answers change.

use crate::user::*;
use asd4op_engine::NUM_OPS;
use asd4op_engine::params::PARAMS;
use asd4op_engine::wave::sine_levels;
use asd4op_ui::{
    Display, Input, Key, Knob, Page, Part, Point, PresetProblem, PresetRequest, PresetSheet,
    Redraw, SavedSound, Screen,
};

pub const PREVIOUS_PRESET: Point = Point::new(299.0, 30.0);
pub const NAME: Point = Point::new(394.0, 30.0);
pub const NEXT_PRESET: Point = Point::new(489.0, 30.0);
/// Opens the panel to save.
pub const STRIP_SAVE: Point = Point::new(532.0, 30.0);

pub const PREVIOUS_PAGE: Point = Point::new(511.0, 83.0);
pub const NEXT_PAGE: Point = Point::new(591.0, 83.0);
pub const SEARCH: Point = Point::new(778.0, 83.0);

/// The first tile, unless something is searched for.
pub const NEW_SOUND: Point = Point::new(365.5, 143.0);

/// The tile in the overview that opens all presets. The sheet opens there again afterwards.
pub const ALL_PRESETS: Point = Point::new(349.0, 135.0);

/// The tile of a preset on the first page, where "new sound" comes before them.
pub fn preset(index: usize) -> Point {
    place(index + 1)
}

/// The middle of a tile, counted from the top left.
pub fn place(index: usize) -> Point {
    let (column, row) = ((index % 4) as f64, (index / 4) as f64);
    Point::new(
        284.0 + 163.0 * (column + 0.5),
        110.0 + 202.0 / 3.0 * (row + 0.5),
    )
}

pub fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

pub fn numbered(count: usize) -> Vec<String> {
    (1..=count).map(|number| format!("{number:03}")).collect()
}

pub fn defaults() -> SavedSound {
    SavedSound::Values {
        values: PARAMS.iter().map(|d| (d.id, d.default)).collect(),
        drawn: Box::new([sine_levels(); NUM_OPS]),
        phases: Box::new([[0.0; 64]; NUM_OPS]),
    }
}

pub fn load(name: &str) -> Option<PresetRequest> {
    Some(PresetRequest::Load(name.to_string()))
}

/// In front of an asd.4op with the sound of a preset.
pub fn user_of(name: Option<&str>) -> User {
    let mut user = User::new();
    let name = name.map(str::to_string);
    user.controls.set_preset(name, defaults());
    user
}

/// All of these presets on the sheet, with the first of them loaded.
pub fn user_at_sheet(presets: &[&str]) -> User {
    let mut user = user_of(presets.first().copied());
    assert_eq!(user.click(NAME).preset, Some(PresetRequest::List));
    user.controls.list_presets(names(presets));
    user.click(ALL_PRESETS);
    user
}

pub fn sheet(user: &User) -> PresetSheet {
    user.view().presets.sheet
}

#[test]
fn the_name_opens_and_closes_the_sheet() {
    let mut user = user_of(Some("bell"));
    user.click(MAIN);
    assert_eq!(user.view().presets.current.as_deref(), Some("bell"));
    assert_eq!(user.click(NAME).preset, Some(PresetRequest::List));
    assert_eq!(user.view().display, Display::Presets);
    assert!(
        !user.controls.is_typing(&|_| 0.0),
        "the keys are the host's"
    );
    assert_eq!(user.click(NAME).preset, None);
    let main = Display::Page(Page::Main);
    assert_eq!(user.view().display, main, "back where the user was");

    // Other things take its place as they do for the other sheets.
    for (place, display) in [
        (MAIN, Display::Page(Page::Main)),
        (ALGORITHM_NAME, Display::Algorithms),
        (OPERATORS[1], Display::Envelope),
    ] {
        let selection = user.controls.selection();
        user.click(NAME);
        assert_eq!(user.controls.selection(), selection, "it is only passing");
        user.click(place);
        assert_eq!(user.view().display, display);
    }
    assert_eq!(user.edits, []);
}

#[test]
fn the_arrows_ask_for_the_neighbours_and_leave_the_display() {
    let mut user = user_of(None);
    user.click(MAIN);
    let main = user.view().display;
    assert_eq!(user.click(NEXT_PRESET).preset, Some(PresetRequest::Next));
    let previous = Some(PresetRequest::Previous);
    assert_eq!(user.click(PREVIOUS_PRESET).preset, previous);
    assert_eq!(user.view().display, main);
    user.click(NAME);
    user.click(NEXT_PRESET);
    assert_eq!(user.view().display, Display::Presets, "to listen to many");
}

#[test]
fn a_sound_that_differs_from_its_preset_is_marked() {
    let mut user = user_of(Some("bell"));
    assert!(!user.view().presets.changed);
    let level = user.value("B Level");
    user.automate("B Level", 0.9);
    assert!(user.view().presets.changed);
    user.automate("B Level", level);
    assert!(!user.view().presets.changed, "it is the preset again");

    // Every parameter counts.
    for def in PARAMS {
        let mut user = user_of(None);
        let other = if def.default == def.max {
            def.min
        } else {
            def.max
        };
        user.automate(def.name, other);
        assert!(user.view().presets.changed, "{}", def.name);
    }
}

#[test]
fn a_lost_preset_is_marked_and_nothing_is_where_nothing_can_be_saved() {
    let mut user = User::new();
    user.automate("B Level", 0.9);
    assert!(!user.view().presets.changed);
    let name = Some("gone".to_string());
    user.controls.set_preset(name.clone(), SavedSound::Lost);
    assert!(user.view().presets.changed);
    user.controls.set_preset(name, SavedSound::Nowhere);
    assert!(!user.view().presets.changed);
}

#[test]
fn a_tile_asks_for_its_preset() {
    let mut user = user_at_sheet(&["a", "b", "c"]);
    for (index, name) in ["a", "b", "c"].into_iter().enumerate() {
        assert_eq!(user.click(preset(index)).preset, load(name));
    }
    assert_eq!(user.click(preset(3)).preset, None, "an empty place");
}

/// A way to pick a sound on the sheet, with what it asks for.
type Pick<'a> = &'a dyn Fn(&mut User) -> Option<PresetRequest>;

#[test]
fn a_loaded_sound_closes_the_sheet_and_the_screen_is_as_before() {
    let search = |user: &mut User| {
        user.click(SEARCH);
        user.write("b");
        user.key(Key::Enter).preset
    };
    let found = |user: &mut User| {
        user.click(SEARCH);
        user.write("b");
        user.click(place(0)).preset
    };
    let picks: [(Pick, _); 4] = [
        (&|user| user.click(preset(1)).preset, load("b")),
        (
            &|user| user.click(NEW_SOUND).preset,
            Some(PresetRequest::New),
        ),
        (&search, load("b")),
        (&found, load("b")),
    ];
    for place in [None, Some(OPERATORS[2]), Some(MAIN), Some(LFO)] {
        for (pick, expected) in &picks {
            let mut user = user_of(Some("a"));
            if let Some(place) = place {
                user.click(place);
            }
            let (display, selected) = (user.view().display, user.view().selected);
            user.click(NAME);
            user.controls.list_presets(names(&["a", "b", "c"]));
            user.click(ALL_PRESETS);
            assert_eq!(pick(&mut user), *expected);
            assert_eq!(user.view().display, Display::Presets, "not loaded yet");
            user.controls.close_presets();
            assert_eq!(user.view().display, display);
            assert_eq!(user.view().selected, selected);
            assert!(!user.is_typing(), "the host has the keys");
            assert_eq!(user.edits, []);
        }
    }
}

#[test]
fn a_preset_that_is_not_loaded_leaves_the_sheet_open() {
    let mut user = user_at_sheet(&["a", "b"]);
    assert_eq!(user.click(preset(1)).preset, load("b"));
    user.controls.show_preset_problem(PresetProblem::NotLoaded);
    assert_eq!(user.view().display, Display::Presets);
    assert_eq!(sheet(&user).problem, Some(PresetProblem::NotLoaded));
    assert_eq!(sheet(&user).names, ["a", "b"]);
    assert_eq!(user.click(preset(1)).preset, load("b"), "to try again");
}

#[test]
fn a_double_click_on_a_preset_does_not_press_what_the_sheet_lay_over() {
    let mut user = user_of(Some("a"));
    user.click(LFO);
    user.click(crate::lfo::STEPS);
    user.click(NAME);
    user.controls.list_presets(names(&["a", "b", "c", "d"]));
    user.click(ALL_PRESETS);
    user.edits.clear();
    // One of the steps lies under it, and takes the level of any press.
    let at = preset(4 - 1);
    assert_eq!(user.click(at).preset, load("d"));
    user.controls.close_presets();
    user.wait(150);
    user.press(at);
    user.release();
    assert_eq!(user.edits, []);
    user.click(at);
    assert_ne!(user.edits, [], "a click of its own");
}

#[test]
fn the_first_tile_asks_for_a_new_sound_unless_something_is_searched() {
    let mut user = user_at_sheet(&["a", "b", "c"]);
    assert!(sheet(&user).new_sound);
    assert_eq!(user.click(NEW_SOUND).preset, Some(PresetRequest::New));
    assert_eq!(user.view().display, Display::Presets);
    user.click(SEARCH);
    assert_eq!(
        user.key(Key::Enter).preset,
        None,
        "only a click asks for it"
    );
    user.click(SEARCH);
    user.write("b");
    assert!(!sheet(&user).new_sound);
    assert_eq!(user.click(place(0)).preset, load("b"));

    // It is there without any presets, and only on the first page.
    let mut user = user_at_sheet(&[]);
    assert_eq!(user.click(NEW_SOUND).preset, Some(PresetRequest::New));
    assert_eq!(user.click(preset(0)).preset, None);
    user.controls.list_presets(numbered(12));
    user.click(NEXT_PAGE);
    assert!(!sheet(&user).new_sound);
    assert_eq!(user.click(place(0)).preset, load("012"));
}

#[test]
fn the_tile_of_the_new_sound_is_lit_while_that_is_the_sound() {
    let mut user = user_at_sheet(&[]);
    assert!(user.view().presets.is_new_sound());
    let before = user.view();
    user.automate("A Feedback", 0.5);
    let after = user.view();
    assert!(!after.presets.is_new_sound());
    let Redraw::Parts(parts) = Redraw::between(&before, &after) else {
        panic!("everything is drawn again");
    };
    assert!(parts.contains(&Part::Display));
    let user = user_at_sheet(&["a"]);
    assert!(!user.view().presets.is_new_sound(), "it is a preset");
}

#[test]
fn more_than_eleven_presets_take_pages() {
    let mut user = user_at_sheet(&[]);
    user.click(NAME);
    for (count, pages) in [(0, 1), (11, 1), (12, 2), (23, 2), (500, 42)] {
        user.click(NAME);
        user.controls.list_presets(numbered(count));
        let shown = sheet(&user);
        assert_eq!((shown.page, shown.pages), (0, pages), "{count}");
        assert_eq!(shown.names, numbered(count.min(11)));
        user.click(NEXT_PAGE);
        assert_eq!(sheet(&user).page, usize::from(pages > 1));
        user.click(PREVIOUS_PAGE);
        user.click(PREVIOUS_PAGE);
        assert_eq!(sheet(&user).page, pages - 1, "round to the last");
        user.click(NEXT_PAGE);
        assert_eq!(sheet(&user).page, 0, "and to the first");
        user.click(NAME);
    }
    user.click(NAME);
    user.controls.list_presets(numbered(13));
    user.click(NEXT_PAGE);
    assert_eq!(sheet(&user).names, ["012", "013"]);
    assert_eq!(user.click(place(1)).preset, load("013"));
}

#[test]
fn the_page_follows_the_current_preset() {
    let mut user = user_of(Some("030"));
    user.click(NAME);
    user.click(ALL_PRESETS);
    user.controls.list_presets(numbered(40));
    assert_eq!(sheet(&user).page, 2);
    user.controls
        .set_preset(Some("001".to_string()), defaults());
    assert_eq!(sheet(&user).page, 0);
    // The last page may go away with its only preset.
    user.click(PREVIOUS_PAGE);
    assert_eq!(sheet(&user).page, 3);
    user.controls.list_presets(numbered(35));
    assert_eq!(sheet(&user).page, 2);
}

#[test]
fn a_preset_that_cannot_be_loaded_is_told_until_the_next_press_or_key() {
    let mut user = user_at_sheet(&["bell"]);
    user.controls.show_preset_problem(PresetProblem::NotLoaded);
    assert_eq!(sheet(&user).problem, Some(PresetProblem::NotLoaded));
    user.click(SEARCH);
    assert_eq!(sheet(&user).problem, None);
    user.controls.show_preset_problem(PresetProblem::NotLoaded);
    user.write("x");
    assert_eq!(sheet(&user).problem, None);
}

/// Keeps a picture up to date with what the user does, and checks which parts that takes.
/// `None` stands for all of them.
struct Watched {
    user: User,
    screen: Screen,
}

impl Watched {
    fn new(user: User) -> Self {
        let mut screen = Screen::new(1.0);
        screen.draw(&user.view());
        Self { user, screen }
    }

    #[track_caller]
    fn check(&mut self, act: impl FnOnce(&mut User), expected: Option<&[Part]>) {
        let before = self.user.view();
        act(&mut self.user);
        let after = self.user.view();
        let redraw = Redraw::between(&before, &after);
        match (&redraw, expected) {
            (Redraw::All, None) => self.screen.draw(&after),
            (Redraw::Parts(parts), Some(expected)) => {
                assert_eq!(parts, expected);
                for part in parts {
                    self.screen.draw_part(&after, *part);
                }
            }
            _ => panic!("{redraw:?} instead of {expected:?}"),
        }
        let mut whole = Screen::new(1.0);
        whole.draw(&after);
        let mut pairs = self.screen.pixels().iter().zip(whole.pixels());
        assert!(pairs.all(|(a, b)| a.abs_diff(*b) <= 1));
    }
}

#[test]
fn every_step_on_the_sheet_redraws_what_it_changes() {
    let mut window = Watched::new(user_of(Some("001")));
    let (display, strip) = (&[Part::Display][..], &[Part::Strip][..]);
    let feedback = |value| move |user: &mut User| user.automate("A Feedback", value);
    let knob = Part::Knob(Knob::Feedback);
    // From no feedback at all, the graph gets the loop.
    window.check(feedback(0.5), Some(&[Part::Graph, knob, Part::Strip]));
    window.check(feedback(0.6), Some(&[knob]));
    let rename = |user: &mut User| user.controls.set_preset(Some("x".into()), SavedSound::Lost);
    window.check(rename, Some(strip));
    let open = |user: &mut User| {
        user.click(NAME);
        user.controls.list_presets(numbered(20));
    };
    window.check(open, None);
    window.check(|user| drop(user.click(ALL_PRESETS)), Some(display));
    window.check(|user| drop(user.click(NEXT_PAGE)), Some(display));
    window.check(|user| drop(user.click(SEARCH)), Some(display));
    window.check(|user| user.write("013"), Some(display));
    window.check(|user| user.write("no such"), Some(display));
    window.check(|user| drop(user.key(Key::Escape)), Some(display));
    window.check(|user| drop(user.give(Input::FocusLost)), Some(display));
    let pick = |user: &mut User| user.controls.set_preset(Some("013".into()), defaults());
    window.check(pick, Some(&[Part::Display, Part::Strip]));
    window.check(|user| user.controls.close_presets(), None);
}

#[test]
fn every_step_in_the_panel_redraws_only_the_panel() {
    use crate::save_panel::{DELETE, FIELD};
    for page in [
        None,
        Some(MAIN),
        Some(PITCH),
        Some(NAME),
        Some(ALGORITHM_NAME),
    ] {
        let mut window = Watched::new(user_of(Some("001")));
        if let Some(page) = page {
            window.check(|user| drop(user.click(page)), None);
        }
        let open = |user: &mut User| {
            user.click(STRIP_SAVE);
            user.controls.list_presets(numbered(20));
        };
        window.check(open, None);
        let panel = Some(&[Part::SavePanel][..]);
        window.check(|user| drop(user.click(DELETE)), panel);
        window.check(|user| user.write("013"), panel);
        window.check(|user| drop(user.key(Key::Enter)), panel);
        window.check(|user| drop(user.click(FIELD)), panel);
        // What moves under the panel leaves it whole.
        let knob = Part::Knob(Knob::Level);
        let level = |user: &mut User| user.automate("A Level", 0.3);
        if page.is_none() {
            let parts = [Part::Graph, Part::Display, knob, Part::Strip];
            window.check(level, Some(&parts));
        }
        window.check(|user| drop(user.key(Key::Escape)), None);
    }
}
