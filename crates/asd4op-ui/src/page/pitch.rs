//! The pitch page: the envelope of a note's pitch, and its knobs.

use crate::canvas::{Align, Canvas};
use crate::envelope::{self, Owner};
use crate::faces::MEDIUM;
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, ON_SWITCH};
use crate::switch::{HEADER_BASELINE, HEADER_LEFT, draw_switches};
use crate::text::Style;
use crate::theme::{PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::params::PITCH_ON;
use asd4op_engine::{PitchEnvelope, Target};

pub(super) const CONTENT: Content = Content {
    name: "pitch",
    knob_rows: |_| [ENVELOPE, LEVELS],
    targets: &[],
    on: Some(PITCH_ON),
    sliders: |view| envelope::sliders(view, Owner::Pitch),
    switches: &[],
    draw,
    differs,
    envelope: |_| Some(Owner::Pitch),
    press: |_, _, _| None,
};

const ENVELOPE: &[Knob] = &[
    Knob::PITCH_ATTACK,
    Knob::PITCH_DECAY,
    Knob::PITCH_SUSTAIN,
    Knob::PITCH_RELEASE,
    Knob::PITCH_BY_VELOCITY,
    Knob::PITCH_BY_KEY,
];
const LEVELS: &[Knob] = &[
    Knob::PITCH_INITIAL,
    Knob::PITCH_AMOUNT,
    Knob::PITCH_END,
    Knob::PITCH_TARGET,
];

fn differs(before: &View, after: &View) -> bool {
    // These are only on their knobs.
    let shown = |view: &View| PitchEnvelope {
        target: Target::Pitch,
        time_by_velocity: 0.0,
        time_by_key: 0.0,
        ..view.patch.pitch_envelope
    };
    shown(before) != shown(after)
}

fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    let title = Style::new(MEDIUM, 14.0);
    let at = (HEADER_LEFT, HEADER_BASELINE);
    canvas.text("pitch", at, Align::Left, title, TEXT);
    let on = view.patch.pitch_envelope.on;
    draw_switches(canvas, ON_SWITCH, [on], view.accent.colour());
    envelope::draw_envelope(canvas, view, Owner::Pitch, on);
}
