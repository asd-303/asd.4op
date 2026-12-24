//! One part can be drawn again without the rest, and gives the same picture.

mod views;

use asd4op_engine::{FilterPatch, OP_A, OP_B, OP_D, PitchEnvelope};
use asd4op_ui::{Accent, Display, Knob, Page, Part, PixelArea, Screen, View};

/// 1.37 stands for a window dragged to any size.
const SCALES: [f64; 4] = [1.0, 1.37, 1.5, 2.0];

fn drawn(view: &View, scale: f64) -> Screen {
    let mut screen = match view.keyboard {
        Some(_) => Screen::with_keyboard(scale),
        None => Screen::new(scale),
    };
    screen.draw(view);
    screen
}

/// Shapes at the same place in a picture and in a part of it may be rounded differently, by
/// one step of a channel, and by two where the layers of a glow add up. Anything missing or left
/// over differs by more: the faintest edge of a glow by four in its strongest channel.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 2)
}

/// Draws `before`, then only `parts` of `after`, and expects what drawing all of `after`
/// gives.
fn assert_parts_are_enough(before: &View, after: &View, parts: &[Part]) {
    for scale in SCALES {
        let mut screen = drawn(before, scale);
        let old = screen.pixels().to_vec();
        let expected = drawn(after, scale);
        assert!(!same(&old, expected.pixels()), "nothing changed at {scale}");
        let areas: Vec<PixelArea> = parts
            .iter()
            .map(|part| screen.draw_part(after, *part).expect("the part is shown"))
            .collect();
        assert!(
            same(screen.pixels(), expected.pixels()),
            "{parts:?} at {scale}"
        );

        let width = usize::from(screen.width());
        for (i, (new, old)) in (screen.pixels().chunks(4).zip(old.chunks(4))).enumerate() {
            let (x, y) = (i % width, i / width);
            let reported = areas.iter().any(|a| {
                let (left, top) = (usize::from(a.x), usize::from(a.y));
                (left..left + usize::from(a.width)).contains(&x)
                    && (top..top + usize::from(a.height)).contains(&y)
            });
            assert!(new == old || reported, "({x}, {y}) changed unreported");
        }
    }
}

#[test]
fn a_level_drag_needs_the_graph_the_display_and_the_knob() {
    let before = views::envelope();
    let mut after = before.clone();
    after.patch.ops[after.selected].level = 0.3;
    after.readouts[Knob::Level].position = 0.3;
    after.readouts[Knob::Level].text = "−20.9 dB".to_string();
    let parts = [Part::Graph, Part::Display, Part::Knob(Knob::Level)];
    assert_parts_are_enough(&before, &after, &parts);
}

#[test]
fn a_volume_drag_needs_only_its_knob() {
    let before = views::main();
    let mut after = before.clone();
    after.readouts[Knob::VOLUME].position = 0.1;
    assert_parts_are_enough(&before, &after, &[Part::Knob(Knob::VOLUME)]);
}

#[test]
fn what_is_played_needs_only_the_keyboard() {
    let (before, after) = (views::keyboard(), views::keyboard_played());
    let played = |view: &View| View {
        keyboard: view.keyboard,
        ..after.clone()
    };
    for (from, to) in [(&before, &after), (&after, &before)] {
        assert_parts_are_enough(&played(from), &played(to), &[Part::Keyboard]);
    }
}

#[test]
fn no_glow_is_left_over_or_cut_off_beside_the_edges_of_the_graph() {
    let before = views::envelope();
    // Four operators side by side reach furthest out, four in a column furthest up.
    for (algorithm, selected) in [(11, OP_A), (11, OP_D), (1, OP_D)] {
        for (from, to) in [(1.0, 0.2), (0.2, 1.0)] {
            let mut before = before.clone();
            before.patch.algorithm = algorithm;
            before.selected = selected;
            before.patch.ops[selected].level = from;
            let mut after = before.clone();
            after.patch.ops[selected].level = to;
            assert_parts_are_enough(&before, &after, &[Part::Graph, Part::Display]);
        }
    }
}

#[test]
fn no_glow_is_left_over_beside_the_output_line_of_an_operator_switched_off() {
    let mut on = views::main();
    // All four operators reach the output.
    on.patch.algorithm = 11;
    let mut one_off = on.clone();
    one_off.patch.ops[OP_D].on = false;
    let mut all_off = on.clone();
    for op in &mut all_off.patch.ops {
        op.on = false;
    }
    for (a, b) in [(&on, &one_off), (&one_off, &all_off), (&on, &all_off)] {
        assert_parts_are_enough(a, b, &[Part::Graph, Part::Display]);
        assert_parts_are_enough(b, a, &[Part::Graph, Part::Display]);
    }
}

#[test]
fn no_glow_of_an_old_wave_is_left_over() {
    let mut before = views::main();
    before.patch.ops[OP_B].level = 0.8;
    let mut after = before.clone();
    after.patch.ops[OP_B].level = 0.3;
    assert_parts_are_enough(&before, &after, &[Part::Graph, Part::Display]);
    assert_parts_are_enough(&after, &before, &[Part::Graph, Part::Display]);
}

#[test]
fn the_open_colours_stay_on_top_of_the_graph() {
    let before = views::colours();
    let mut after = before.clone();
    after.patch.ops[0].level = 0.5;
    assert_parts_are_enough(&before, &after, &[Part::Graph, Part::Display]);
}

#[test]
fn drawing_every_part_again_changes_nothing() {
    // The glow of the topmost operator reaches under the open colours.
    let mut topmost = views::colours();
    topmost.patch.algorithm = 1;
    topmost.selected = OP_D;
    let views = views::all().into_iter().chain([("topmost", topmost)]);
    for (name, view) in views {
        for scale in SCALES {
            let mut screen = drawn(&view, scale);
            let before = screen.pixels().to_vec();
            let knobs = [
                Knob::Attack,
                Knob::Decay,
                Knob::Sustain,
                Knob::Release,
                Knob::Coarse,
                Knob::Fine,
                Knob::Frequency,
                Knob::Multiplier,
                Knob::Level,
                Knob::Feedback,
                Knob::Phase,
                Knob::VOLUME,
                Knob::LFO_AMOUNT,
            ];
            let parts = [
                Part::Graph,
                Part::Sections,
                Part::Ratio,
                Part::Display,
                Part::SavePanel,
                Part::Keyboard,
                Part::Strip,
            ];
            for part in parts.into_iter().chain(knobs.map(Part::Knob)) {
                screen.draw_part(&view, part);
                assert!(
                    same(screen.pixels(), &before),
                    "{name}: {part:?} at {scale}"
                );
            }
        }
    }
}

#[test]
fn a_part_that_is_not_shown_is_not_drawn() {
    let view = views::envelope();
    let mut screen = drawn(&view, 1.0);
    let before = screen.pixels().to_vec();
    for knob in [Knob::VOLUME, Knob::Frequency, Knob::Multiplier] {
        assert_eq!(screen.draw_part(&view, Part::Knob(knob)), None);
    }
    assert!(screen.pixels() == before);
}

#[test]
fn every_accent_colours_the_output_line_with_its_own_colour() {
    let colours = [
        (Accent::Acid, [0xBF, 0xFF, 0x00]),
        (Accent::Amber, [0xFF, 0xB2, 0x1A]),
        (Accent::Coral, [0xFF, 0x81, 0x52]),
        (Accent::Red, [0xFF, 0x5C, 0x4D]),
        (Accent::Pink, [0xFF, 0x7A, 0xC8]),
        (Accent::Violet, [0xAE, 0x8B, 0xFF]),
        (Accent::Blue, [0x5C, 0xB0, 0xFF]),
        (Accent::Ice, [0x4D, 0xEE, 0xFF]),
        (Accent::Mint, [0x33, 0xFF, 0xA0]),
        (Accent::Bone, [0xE9, 0xE2, 0xD0]),
    ];
    assert_eq!(colours.map(|(accent, _)| accent), Accent::ALL);
    for (accent, colour) in colours {
        let view = View {
            accent,
            ..views::envelope()
        };
        let screen = drawn(&view, 1.0);
        // The output line of the graph, in every row it covers.
        for y in 426..430 {
            let pixel = &screen.pixels()[(y * 960 + 60) * 4..][..3];
            assert_eq!(pixel, colour, "{accent:?}");
        }
    }
}

#[test]
fn odd_values_and_scales_do_not_break_the_drawing() {
    let mut view = views::envelope();
    view.selected = usize::MAX;
    for algorithm in [0, u8::MAX] {
        view.patch.algorithm = algorithm;
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 1e30] {
            for op in &mut view.patch.ops {
                op.ratio = value;
                op.level = value;
                op.phase = value;
                op.env.attack_s = value;
                op.env.decay_s = value;
                op.env.sustain = value;
                op.env.release_s = value;
            }
            view.patch.pitch_envelope = PitchEnvelope {
                initial: value,
                amount: value,
                sustain: value,
                end: value,
                release_s: value,
                attack_curve: value,
                decay_curve: value,
                release_curve: value,
                attack_s: value,
                decay_s: value,
                ..PitchEnvelope::default()
            };
            view.patch.filter = FilterPatch {
                hz: value,
                resonance: value,
                envelope: value,
                ..FilterPatch::default()
            };
            view.readouts[Knob::Level].position = value;
            view.patch.lfo.amount = value;
            view.patch.lfo.phase = value;
            for display in [
                Display::Envelope,
                Display::Algorithms,
                Display::Presets,
                Display::Page(Page::Pitch),
                Display::Page(Page::Filter),
                Display::Page(Page::Main),
                Display::Page(Page::Lfo),
            ] {
                view.display = display;
                drawn(&view, 1.0);
            }
        }
    }
    for (scale, width) in [(0.0, 240), (-1.0, 240), (f64::NAN, 960), (1e9, 7680)] {
        assert_eq!(Screen::new(scale).width(), width);
    }
}

#[test]
fn nothing_of_an_old_filter_curve_is_left_over() {
    let before = views::filter();
    let mut after = before.clone();
    after.patch.filter.hz = 300.0;
    after.patch.filter.resonance = 1.0;
    assert_parts_are_enough(&before, &after, &[Part::Display]);
    assert_parts_are_enough(&after, &before, &[Part::Display]);
}
