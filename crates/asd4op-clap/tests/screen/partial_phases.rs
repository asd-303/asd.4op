//! The phases of a drawn wave's partials on the live screen, in presets and in projects.

use crate::presets::*;
use crate::rig::*;
use asd4op_clap::params::{OP_WAVE_BASE, Params};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::wave::{sine_levels, starting_levels};
use asd4op_engine::{NUM_OPS, OP_A, Phases, Shape};
use asd4op_ui::{Accent, Controls, Point, Selection};

const WAVE_TAB: Point = Point::new(424.0, 80.0);
const WAY_BACK: Point = Point::new(640.0, 30.0);
const FIRST_BAR: Point = Point::new(312.0, 194.0);
/// The saw, under the bars.
const START_FROM_SAW: Point = Point::new(434.0, 294.0);

fn phases() -> Phases {
    std::array::from_fn(|place| 5.5 * place as f32)
}

/// Gives operator A a drawn saw with phases.
fn draw(params: &Params) {
    params.set(OP_WAVE_BASE[OP_A], Shape::Drawn.number().into());
    let saw = starting_levels(Shape::Saw);
    params.drawn_waves().set_partials(OP_A, &saw, &phases());
}

#[test]
fn drawing_keeps_them_and_a_shape_to_start_from_does_not() {
    let (mut host, params) = playing();
    draw(&params);
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.click(WAVE_TAB);
    screen.click(FIRST_BAR);
    let levels = params.drawn_waves().levels(OP_A);
    assert!(levels[0] < 1.0 && levels[1..] == starting_levels(Shape::Saw)[1..]);
    assert_eq!(params.drawn_waves().phases(OP_A), phases());
    let project = host.save();

    screen.click(START_FROM_SAW);
    assert_eq!(
        params.drawn_waves().levels(OP_A),
        starting_levels(Shape::Saw)
    );
    assert_eq!(params.drawn_waves().phases(OP_A), [0.0; 64]);

    // The host undoes that with the project from before.
    host.load(&project);
    assert_eq!(params.drawn_waves().levels(OP_A), levels);
    assert_eq!(params.drawn_waves().phases(OP_A), phases());
}

#[test]
fn a_project_with_other_phases_is_shown() {
    let (mut host, params) = playing();
    draw(&params);
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    screen.click(WAVE_TAB);
    screen.update();
    let with_phases = host.save();
    let shown = screen.pixels.clone();
    params
        .drawn_waves()
        .set_partials(OP_A, &starting_levels(Shape::Saw), &[]);
    assert!(screen.update());
    assert!(screen.pixels != shown);
    host.load(&with_phases);
    assert!(screen.update());
    assert_same_picture(&screen.pixels, &shown);

    let mut controls = Controls::new(Accent::default());
    controls.select(Selection {
        operator: OP_A,
        page: None,
        wave: true,
    });
    let waves = params.drawn_waves();
    controls.show_drawn(std::array::from_fn(|x| waves.levels(x)));
    controls.show_phases(std::array::from_fn(|x| waves.phases(x)));
    assert_same_picture(&shown, &picture_of(&params, &controls));
}

#[test]
fn a_preset_and_the_way_back_have_them() {
    let folder = TestFolder::new();
    let (_host, first) = playing();
    draw(&first);
    save_as(&mut folder.open(&first), "drawn");
    assert_eq!(folder.read("drawn.4op"), first.save());

    let (_host, second) = playing();
    let mut screen = folder.open(&second);
    let own: Phases = [90.0; 64];
    second
        .drawn_waves()
        .set_partials(OP_A, &sine_levels(), &own);
    screen.click(NEXT);
    assert_eq!(second.drawn_waves().phases(OP_A), phases());
    assert_eq!(second.save(), first.save());
    // Phases alone are a change to go back to.
    screen.click(WAY_BACK);
    assert_eq!(second.drawn_waves().phases(OP_A), own);
    let others = (1..NUM_OPS).map(|x| second.drawn_waves().phases(x));
    assert!(others.eq([[0.0; 64]; NUM_OPS - 1]));
}
