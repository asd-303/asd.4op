//! A sound keeps the rules it was made with through all that the user and the host do with it, and
//! gets others only together with all of another sound.

use crate::presets::*;
use crate::rig::*;
use asd4op_clap::params::{GAIN, PARAMS, Params};
use asd4op_engine::Rules;
use asd4op_ui::{Button, Input, Modifiers, Point, Vec2};

/// Saved by asd.4op 0.1.0.
const OLD: &[u8] = include_bytes!("../fixtures/volume-routes.state");
/// Offers the sound that a preset replaced.
const WAY_BACK: Point = Point::new(640.0, 30.0);
/// The first tile of all presets.
const NEW_SOUND: Point = Point::new(365.0, 143.0);
const PART: &[u8] = b"RULE\x04\0\0\0";
const NEWEST: u32 = Rules::NEWEST.number();

fn number_in(state: &[u8]) -> Option<u32> {
    let at = state.windows(PART.len()).position(|name| name == PART)?;
    let number = state[at + PART.len()..].first_chunk().unwrap();
    Some(u32::from_le_bytes(*number))
}

#[test]
fn a_new_sound_has_the_newest_rules_and_one_without_a_number_the_first() {
    let (mut host, params) = playing();
    assert_eq!(params.rules(), Rules::NEWEST);
    assert_eq!(params.patch().rules, Rules::NEWEST);
    assert_eq!(number_in(&host.save()), Some(NEWEST));
    host.load(OLD);
    assert_eq!(params.rules(), Rules::FIRST);
    assert_eq!(params.patch().rules, Rules::FIRST);
    // Saved again, it has every value that 0.1.0 saved, and the defaults of those that came later.
    let entries = |state: &[u8]| {
        let count = u32::from_le_bytes(state[8..12].try_into().unwrap()) as usize;
        state[12..12 + 8 * count].as_chunks::<8>().0.to_vec()
    };
    let (old, saved) = (entries(OLD), entries(&host.save()));
    assert_eq!(saved.len(), PARAMS.len());
    for (entry, def) in saved.iter().zip(PARAMS) {
        let later = [
            (def.id as u32).to_le_bytes(),
            (def.default as f32).to_le_bytes(),
        ]
        .concat();
        assert!(old.contains(entry) || later == entry, "{}", def.name);
    }
    assert!(old.iter().all(|entry| saved.contains(entry)));
    assert_eq!(number_in(&host.save()), None);
}

#[test]
fn an_old_sound_keeps_its_rules_however_it_is_edited_and_saved() {
    let folder = TestFolder::new();
    let (mut host, params) = playing();
    host.load(OLD);
    let mut screen = folder.open(&params);
    // B's level by its ring, the gain by the host, and B onto C.
    screen.press(OPERATOR_B);
    screen.move_to(OPERATOR_B - Vec2::new(0.0, 40.0));
    screen.release();
    host.block(&automation(GAIN, -20.0));
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let c = Point::new(146.0, 190.0);
    let before = params.save();
    for input in [
        Input::Press {
            at: OPERATOR_B,
            button: Button::Left,
            modifiers: alt,
            time: std::time::Instant::now(),
        },
        Input::Move {
            at: c,
            modifiers: alt,
        },
        Input::Release {
            button: Button::Left,
        },
    ] {
        screen.live.handle(input);
    }
    assert!(params.save() != before, "B is copied");
    assert_eq!(params.rules(), Rules::FIRST);

    save_as(&mut screen, "old");
    assert_eq!(number_in(&folder.read("old.4op")), None);
    let (mut other, others) = playing();
    other.load(&host.save());
    assert_eq!(others.rules(), Rules::FIRST);
}

#[test]
fn the_rules_come_and_go_with_the_sound() {
    let folder = TestFolder::new();
    folder.write("bell.4op", sound(0.1));
    let old = Params::default();
    old.load(OLD).unwrap();
    folder.write("fog.4op", old.save());
    let (mut host, params) = playing();
    let mut screen = folder.open(&params);
    let mut rules = |screen: &mut TestScreen, at: Point| {
        screen.click(at);
        assert_eq!(params.patch().rules, params.rules());
        let number = params.rules().number();
        assert_eq!(number_in(&host.save()).unwrap_or(0), number);
        number
    };
    assert_eq!(rules(&mut screen, NEXT), NEWEST, "bell");
    assert_eq!(rules(&mut screen, NEXT), 0, "fog");
    params.edit(LEVEL, 0.9);
    params.end_edit(LEVEL);
    assert_eq!(rules(&mut screen, NEXT), NEWEST, "bell");
    assert_eq!(rules(&mut screen, WAY_BACK), 0, "fog with its change");
    screen.click(NAME);
    screen.click(ALL_PRESETS);
    assert_eq!(rules(&mut screen, NEW_SOUND), NEWEST, "a new sound");
}

#[test]
fn a_number_from_a_newer_version_is_kept() {
    let (mut host, params) = playing();
    let mut newer = params.save();
    let at = newer.len() - 4;
    newer[at] = 9;
    host.load(&newer);
    assert_eq!(params.rules(), Rules::from_number(9));
    host.block(&automation(LEVEL, 0.4));
    assert_eq!(number_in(&host.save()), Some(9));
}
