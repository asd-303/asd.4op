//! "back to my changes" in the strip, which stands there for as long as the caller offers it.

use crate::presets::*;
use crate::save_panel::FIELD;
use crate::user::*;
use asd4op_ui::{Part, Point, PresetRequest, Redraw};

pub const WAY_BACK: Point = Point::new(640.0, 30.0);

#[test]
fn it_is_there_only_while_it_is_offered() {
    let mut user = user_of(Some("bell"));
    assert_eq!(user.click(WAY_BACK).preset, None);
    let before = user.view();
    user.controls.offer_way_back(true);
    let strip = Redraw::Parts(vec![Part::Strip]);
    assert_eq!(Redraw::between(&before, &user.view()), strip);
    assert_eq!(user.click(WAY_BACK).preset, Some(PresetRequest::Back));
    user.controls.offer_way_back(false);
    assert_eq!(user.view(), before);
    assert_eq!(user.click(WAY_BACK).preset, None);
    assert_eq!(user.edits, [], "the caller has the sound to go back to");
}

#[test]
fn it_leaves_whatever_is_shown() {
    for place in [
        OPERATORS[1],
        FILTER,
        LFO,
        PITCH,
        MATRIX,
        MAIN,
        GLOBAL,
        ALGORITHM_NAME,
        NAME,
    ] {
        let mut user = user_of(Some("bell"));
        user.controls.offer_way_back(true);
        user.click(place);
        let before = user.view();
        assert_eq!(user.click(WAY_BACK).preset, Some(PresetRequest::Back));
        assert_eq!(user.view(), before);
    }
}

#[test]
fn a_press_on_it_only_closes_an_open_panel_to_save() {
    let mut user = user_of(Some("bell"));
    user.controls.offer_way_back(true);
    user.click(STRIP_SAVE);
    user.click(FIELD);
    assert_eq!(user.click(WAY_BACK).preset, None);
    assert_eq!(user.view().presets.saving, None);
    assert_eq!(user.click(WAY_BACK).preset, Some(PresetRequest::Back));
}
