//! Straight lines in the accent colour are at least 4 px wide at 100 % and end exactly on
//! whole pixels, so none of their pixels is a blend with what lies beside them.

mod views;

use asd4op_ui::{Display, Page, Screen};

const ACCENT: [u8; 3] = [0xBF, 0xFF, 0x00];
const PANEL: [u8; 3] = [0x2C, 0x2A, 0x27];
const BACKGROUND: [u8; 3] = [0x19, 0x18, 0x16];

/// Counts the accent pixels between two points that lie across a line, given in logical
/// pixels, and those that are neither accent nor plain grey.
fn across(screen: &Screen, scale: f64, from: (f64, f64), to: (f64, f64)) -> (usize, usize) {
    let pixel = |v: f64| (v * scale) as usize;
    let (mut accent, mut blended) = (0, 0);
    for y in pixel(from.1)..=pixel(to.1) {
        for x in pixel(from.0)..=pixel(to.0) {
            let at = (y * usize::from(screen.width()) + x) * 4;
            let colour = &screen.pixels()[at..at + 3];
            if colour == ACCENT {
                accent += 1;
            } else if colour != PANEL && colour != BACKGROUND {
                blended += 1;
            }
        }
    }
    (accent, blended)
}

#[test]
fn straight_accent_lines_are_wide_and_on_whole_pixels() {
    for scale in [1.0, 1.5, 2.0] {
        let expected = (4.0 * scale) as usize;
        for (name, view) in views::all() {
            if name == "colours" {
                continue; // shows another accent
            }
            let mut screen = Screen::new(scale);
            screen.draw(&view);
            // Clear of the level rings above and the output line below. The pixels beside
            // these two carry their glow, which has tests of its own.
            let (vertical, _) = across(&screen, scale, (130.0, 400.0), (160.0, 400.0));
            assert_eq!(vertical, expected, "{name}, vertical output line");
            let (output, _) = across(&screen, scale, (60.0, 415.0), (60.0, 440.0));
            assert_eq!(output, expected, "{name}, output line");
            // The others do not sound, so they have no glow.
            if view.display == Display::Envelope {
                let page = across(&screen, scale, (334.0, 88.5), (334.0, 97.0));
                assert_eq!(page, (expected, 0), "{name}, line under the page's name");
                let (switch, blended) = across(&screen, scale, (730.0, 80.0), (750.0, 80.0));
                assert_eq!(blended, 0, "{name}, switch");
                assert!(switch > 0, "{name}, switch");
            }
            let section = match view.display {
                Display::Page(Page::Filter) => Some(30.0),
                Display::Page(Page::Lfo) => Some(73.0),
                Display::Page(Page::Pitch) => Some(107.0),
                Display::Page(Page::Matrix) => Some(155.0),
                Display::Page(Page::Main) => Some(202.0),
                Display::Page(Page::Global) => Some(247.0),
                Display::Envelope | Display::Wave | Display::Algorithms | Display::Presets => None,
            };
            if let Some(x) = section {
                let line = across(&screen, scale, (x, 530.0), (x, 545.0));
                assert_eq!(line, (expected, 0), "{name}, line under the section's name");
            }
        }
    }
}
