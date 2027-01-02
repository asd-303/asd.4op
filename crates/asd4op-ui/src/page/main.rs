//! The main page: the wave the operators add up to, the way of playing, glide, the volume, tone
//! and spread.

use crate::canvas::{Align, Canvas};
use crate::envelope::{PLOT_LEFT, PLOT_RIGHT};
use crate::faces::MEDIUM;
use crate::geometry::Point;
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::page::{Content, Press};
use crate::path::BezPath;
use crate::switch::{HEADER_BASELINE, HEADER_LEFT, draw_switches, switch_at};
use crate::text::{Fonts, Style};
use crate::theme::{ACCENT_LINE, LABEL, LINE, PANEL, TEXT};
use crate::view::{Knob, View};
use asd4op_engine::algorithm::algorithm;
use asd4op_engine::env::EnvParams;
use asd4op_engine::heard::Heard;
use asd4op_engine::params::{GLIDE_ALWAYS, VOICE_MODE};
use asd4op_engine::{Engine, Global, Lfo, Matrix, NUM_OPS, Patch, Playing, VoiceMode, key_to_hz};

pub(super) const CONTENT: Content = Content {
    name: "main",
    knob_rows: |_| {
        [
            &[],
            &[
                Knob::GLIDE,
                Knob::ENVELOPE_TIME,
                Knob::VOLUME,
                Knob::VOLUME_BY_VELOCITY,
                Knob::TONE,
                Knob::SPREAD,
            ],
        ]
    },
    targets: &[],
    on: None,
    sliders: |_| Vec::new(),
    switches: &[],
    draw,
    differs,
    envelope: |_| None,
    press,
};

fn differs(before: &View, after: &View) -> bool {
    let (old, new) = (&before.patch, &after.patch);
    let playing = |patch: &Patch| (patch.playing.mode, patch.playing.glide_always);
    old.algorithm != new.algorithm
        || old.ops != new.ops
        || playing(old) != playing(new)
        || is_heard(before) != is_heard(after)
}

/// Whether any operator reaches the output, as the line under the graph shows it.
fn is_heard(view: &View) -> bool {
    let heard = Heard::of(&view.patch);
    (0..NUM_OPS).any(|x| heard.carrier(x))
}

/// The switches in the header: the ways of playing, of which one is always on, and whether
/// every note glides or only one that overlaps the note before.
const SWITCHES: [&str; 4] = ["poly", "mono", "legato", "glide always"];
const ALWAYS: usize = VoiceMode::ALL.len();

fn press(at: Point, _: &View, fonts: &Fonts) -> Option<Press> {
    match switch_at(at, fonts, SWITCHES)? {
        ALWAYS => Some(Press::Flip(GLIDE_ALWAYS)),
        number => Some(Press::Set(VOICE_MODE, number as f64)),
    }
}

const BASELINE: f64 = 352.0;
const HEIGHT: f64 = 236.0;
/// A little less than half the height, so the line stays between the grid lines.
const SWING: f64 = HEIGHT * 0.46;
/// The share of the plot that the line may cover before it gets thinner.
const LARGEST_COVER: f64 = 0.15;
const THINNEST_LINE: f64 = 1.0;
const STEPS_PER_CYCLE: usize = 302;
const CYCLES: usize = 2;

/// Two cycles of middle C, played by the engine with every envelope fully open. -1..=1.
fn summed_wave(patch: &Patch) -> Vec<f32> {
    const KEY: u8 = 60;
    let mut patch = *patch;
    patch.gain = 1.0;
    // The wave is that of a held note, long back on its pitch.
    patch.pitch_envelope.on = false;
    // The wave of the operators as they are set, not as the LFO or one way of playing moves them.
    patch.playing = Playing::default();
    patch.lfo = Lfo::default();
    // Nor as what shapes the whole sound does: transposed, it would not be middle C.
    patch.global = Global::default();
    patch.matrix = Matrix::default();
    // What the operators add up to, before the filter.
    patch.filter.on = false;
    for op in &mut patch.ops {
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.0,
        };
        // Of the levels as they are set, not as one velocity has them.
        (op.level_by_velocity, op.level_by_key) = (0.0, 0.0);
    }
    let mut engine = Engine::new(key_to_hz(KEY) * STEPS_PER_CYCLE as f32);
    engine.set_patch(&patch);
    engine.note_on(KEY, 1.0);
    let mut wave = vec![0.0; CYCLES * STEPS_PER_CYCLE + 1];
    engine.render(&mut wave);
    // The engine adds the heard operators up; their number is the most they can reach.
    let heard = algorithm(patch.algorithm).carriers.count_ones() as f32;
    for sample in &mut wave {
        *sample = if sample.is_finite() {
            (*sample / heard).clamp(-1.0, 1.0)
        } else {
            0.0
        };
    }
    wave
}

fn draw(canvas: &mut Canvas, view: &View) {
    canvas.fill(display_panel(view).to_rounded_rect(PANEL_RADIUS), PANEL);
    let title = Style::new(MEDIUM, 14.0);
    canvas.text(
        "main",
        (HEADER_LEFT, HEADER_BASELINE),
        Align::Left,
        title,
        TEXT,
    );
    let playing = &view.patch.playing;
    let [poly, mono, legato] = VoiceMode::ALL.map(|mode| playing.mode == mode);
    let on = [poly, mono, legato, playing.glide_always];
    draw_switches(canvas, SWITCHES, on, view.accent.colour());
    for y in [BASELINE - HEIGHT, BASELINE - HEIGHT / 2.0] {
        canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, y, 1.0, LINE);
    }
    canvas.horizontal(PLOT_LEFT, PLOT_RIGHT, BASELINE, 1.0, LABEL);

    let points = points(&summed_wave(&view.patch));
    let mut line = BezPath::new();
    line.move_to(points[0]);
    for point in &points[1..] {
        line.line_to(*point);
    }
    let mut area = line.clone();
    area.line_to((PLOT_RIGHT, BASELINE));
    area.line_to((PLOT_LEFT, BASELINE));
    area.close_path();
    let (sounds, width) = (is_heard(view), line_width(&points));
    let ink = view.ink(sounds);
    canvas.fill(area, ink.with_alpha(0.13));
    if sounds {
        canvas.glowing_stroke(line, ink, width);
    } else {
        canvas.stroke(line, ink, width);
    }
}

/// Where the wave's samples are on the screen.
fn points(wave: &[f32]) -> Vec<Point> {
    let step = (PLOT_RIGHT - PLOT_LEFT) / (wave.len() - 1) as f64;
    let middle = BASELINE - HEIGHT / 2.0;
    wave.iter()
        .enumerate()
        .map(|(i, sample)| {
            let x = PLOT_LEFT + step * i as f64;
            Point::new(x, middle - SWING * f64::from(*sample))
        })
        .collect()
}

/// The longer the line, the thinner it is, or a crowded wave would be one block of colour.
/// The width follows the length smoothly, so it does not jump while a knob is turned.
fn line_width(points: &[Point]) -> f64 {
    let length: f64 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    let plot = (PLOT_RIGHT - PLOT_LEFT) * 2.0 * SWING;
    (LARGEST_COVER * plot / length).clamp(THINNEST_LINE, ACCENT_LINE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use asd4op_engine::{DEFAULT_ALGORITHM, MatrixSource, OP_A, OP_B, Route, Target};

    #[test]
    fn a_lone_operator_draws_two_sine_cycles() {
        let mut patch = Patch::default();
        patch.ops[OP_B].level = 0.0;
        assert_eq!(patch.algorithm, DEFAULT_ALGORITHM);
        let wave = summed_wave(&patch);
        for (i, sample) in wave.iter().enumerate() {
            let angle = std::f32::consts::TAU * i as f32 / STEPS_PER_CYCLE as f32;
            assert!((sample - angle.sin()).abs() < 1e-2, "step {i}: {sample}");
        }
    }

    /// Two cycles of the silent leader, in each of which the wave starts again.
    #[test]
    fn an_operator_that_another_one_restarts_is_drawn_so() {
        let mut patch = Patch::default();
        patch.ops[OP_A].ratio = 1.5;
        patch.ops[OP_B].ratio = 1.0;
        patch.ops[OP_B].level = 0.0;
        let furthest = |wave: &[f32]| {
            let (first, second) = wave.split_at(STEPS_PER_CYCLE);
            let apart = first.iter().zip(second).map(|(a, b)| (a - b).abs());
            apart.fold(0.0, f32::max)
        };
        assert!(furthest(&summed_wave(&patch)) > 1.0);
        patch.ops[OP_A].sync = Some(OP_B);
        assert!(furthest(&summed_wave(&patch)) < 0.02);
    }

    #[test]
    fn the_wave_is_that_of_a_note_back_on_its_pitch() {
        let mut patch = Patch::default();
        let wave = summed_wave(&patch);
        patch.pitch_envelope.amount = 60.0;
        assert_eq!(summed_wave(&patch), wave);
    }

    #[test]
    fn the_header_has_room_for_all_switches() {
        let fonts = embedded_fonts();
        let title = HEADER_LEFT + fonts.width("main", Style::new(MEDIUM, 14.0));
        assert!(title + 20.0 < crate::switch::lefts(&fonts, SWITCHES)[0]);
        assert_eq!(SWITCHES[..ALWAYS], VoiceMode::ALL.map(VoiceMode::name));
    }

    #[test]
    fn the_way_of_playing_does_not_change_the_wave() {
        let mut patch = Patch::default();
        let wave = summed_wave(&patch);
        patch.playing = Playing {
            mode: VoiceMode::Legato,
            glide_s: 2.0,
            glide_always: true,
        };
        assert_eq!(summed_wave(&patch), wave);
    }

    #[test]
    fn what_shapes_the_whole_sound_does_not_change_the_wave() {
        let mut patch = Patch::default();
        let wave = summed_wave(&patch);
        patch.global.transpose = 12.0;
        patch.global.spread = 1.0;
        patch.global.pan = -1.0;
        patch.global.tone = 1.0;
        patch.global.shaper.on = true;
        assert_eq!(summed_wave(&patch), wave);
    }

    fn width_of(patch: &Patch) -> f64 {
        line_width(&points(&summed_wave(patch)))
    }

    #[test]
    fn the_matrix_does_not_bend_the_wave() {
        let mut patch = Patch::default();
        patch.matrix.0[MatrixSource::Velocity as usize][0] = Route {
            target: Target::Pitch,
            amount: 1.0,
        };
        assert_eq!(summed_wave(&patch), summed_wave(&Patch::default()));
    }

    #[test]
    fn the_line_gets_thinner_without_jumps_as_the_wave_gets_crowded() {
        let mut patch = Patch::default();
        assert_eq!(width_of(&patch), ACCENT_LINE, "the first sound");

        for op in &mut patch.ops[OP_B..] {
            op.ratio = 7.0;
        }
        let widths: Vec<f64> = (0..=400)
            .map(|step| {
                for op in &mut patch.ops[OP_B..] {
                    op.level = step as f32 / 400.0;
                }
                width_of(&patch)
            })
            .collect();
        assert_eq!(widths[0], ACCENT_LINE);
        assert_eq!(widths[400], THINNEST_LINE);
        for pair in widths.windows(2) {
            assert!((pair[0] - pair[1]).abs() < 0.3, "{pair:?}");
        }
    }

    #[test]
    fn stays_in_range_for_every_algorithm_and_broken_values() {
        for number in 0..=255 {
            let mut patch = Patch {
                algorithm: number,
                ..Patch::default()
            };
            for op in &mut patch.ops {
                op.level = 1.0;
                op.feedback = 1.0;
            }
            patch.ops[OP_A].phase = f32::NAN;
            let wave = summed_wave(&patch);
            assert!(wave.iter().all(|s| (-1.0..=1.0).contains(s)), "{number}");
            let width = line_width(&points(&wave));
            assert!((THINNEST_LINE..=ACCENT_LINE).contains(&width), "{number}");
        }
    }
}
