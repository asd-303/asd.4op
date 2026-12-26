//! Factory sounds among the presets: they are listed and found like the user's own, but not saved
//! over or deleted.

use crate::presets::*;
use crate::save_panel::{DELETE, FIELD, SAVE};
use crate::user::*;
use asd4op_ui::{Deletion, Key, PresetProblem, PresetRequest, SavePanel};

/// "kick" and "pad" are factory sounds, "bell" and "my kick" the user's own.
fn list(user: &mut User) {
    user.controls
        .list_presets(names(&["bell", "kick", "my kick", "pad"]));
    user.controls.set_factory_presets(names(&["kick", "pad"]));
}

/// The panel to save is open, with this preset loaded.
fn user_at_panel(current: &str) -> User {
    let mut user = user_of(Some(current));
    assert_eq!(user.click(STRIP_SAVE).preset, Some(PresetRequest::List));
    list(&mut user);
    user
}

fn panel(user: &User) -> SavePanel {
    user.view().presets.saving.expect("the panel is open")
}

#[test]
fn the_sheet_tells_which_are_factory_sounds() {
    let mut user = user_of(None);
    user.click(NAME);
    user.click(ALL_PRESETS);
    list(&mut user);
    assert_eq!(sheet(&user).names, ["bell", "kick", "my kick", "pad"]);
    assert_eq!(sheet(&user).factory, ["kick", "pad"]);
    assert_eq!(user.click(preset(1)).preset, load("kick"));

    user.click(SEARCH);
    user.write("kick");
    assert_eq!(sheet(&user).names, ["kick", "my kick"]);
    assert_eq!(sheet(&user).factory, ["kick"], "only of those shown");
    assert_eq!(user.key(Key::Enter).preset, load("kick"));
}

#[test]
fn saving_under_the_name_of_a_factory_sound_is_refused_with_the_reason() {
    let mut user = user_at_panel("kick");
    for typed in ["kick", " KICK "] {
        user.click(FIELD);
        while !panel(&user).name.text.is_empty() {
            user.key(Key::Backspace);
        }
        user.write(typed);
        assert!(!panel(&user).replaces, "it is not offered");
        assert_eq!(user.click(SAVE).preset, None, "{typed}");
        assert_eq!(panel(&user).problem, Some(PresetProblem::FactoryName));
        user.click(FIELD);
        assert_eq!(panel(&user).problem, None);
        assert_eq!(user.key(Key::Enter).preset, None, "{typed}");
        assert_eq!(panel(&user).problem, Some(PresetProblem::FactoryName));
        assert!(user.is_typing(), "another name can be typed at once");
    }
    user.write(" 2");
    let save = |name: &str, replace| {
        let name = name.to_string();
        Some(PresetRequest::Save { name, replace })
    };
    assert_eq!(user.click(SAVE).preset, save("KICK  2", false));
}

#[test]
fn a_factory_sound_cannot_be_deleted() {
    let mut user = user_at_panel("kick");
    assert_eq!(panel(&user).deletion, Deletion::Impossible);
    assert_eq!(user.click(DELETE).preset, None);
    assert_eq!(user.click(DELETE).preset, None);

    let mut user = user_at_panel("bell");
    assert_eq!(panel(&user).deletion, Deletion::Offered, "the user's own");
    user.click(DELETE);
    let delete = PresetRequest::Delete("bell".to_string());
    assert_eq!(user.click(DELETE).preset, Some(delete));
}

#[test]
fn a_preset_of_the_user_takes_the_place_of_a_factory_sound() {
    let mut user = user_at_panel("kick");
    user.controls.set_factory_presets(names(&["pad"]));
    assert!(panel(&user).replaces);
    assert_eq!(panel(&user).deletion, Deletion::Offered);
}
