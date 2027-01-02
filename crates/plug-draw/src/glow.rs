//! The glow around what sounds: a blur of its shape, behind it, in its own colour.
//!
//! Blurring the pixels takes many times as long as drawing the whole screen. So the glow is made
//! of lines along the shape's edge, from wide to narrow, that add up to the strength a blur has
//! at each distance.

use std::f64::consts::TAU;

/// The standard deviation of the blur, in logical pixels.
const SPREAD: f64 = 2.0;
const OPACITY: f64 = 0.45;
/// How many lines there are, each one logical pixel further from the edge than the next.
/// Further out, a blur is too weak to be seen.
const LINES: usize = 4;

/// How strong the blur of a shape is at a distance from its edge. `thickness` is how far the
/// shape goes on behind the edge.
fn strength(distance: f64, thickness: f64) -> f64 {
    const PARTS: usize = 8;
    /// What lies further behind the edge than this makes no difference.
    const DEEPEST: f64 = 4.0 * SPREAD;
    let part = thickness.min(DEEPEST) / PARTS as f64;
    let bell = |x: f64| (-0.5 * (x / SPREAD).powi(2)).exp() / (SPREAD * TAU.sqrt());
    let parts = (0..PARTS).map(|i| bell(distance + (i as f64 + 0.5) * part) * part);
    OPACITY * parts.sum::<f64>()
}

/// How far from the edge each line reaches, and its opacity, in the order to draw them.
pub(crate) fn lines(thickness: f64) -> impl Iterator<Item = (f64, f32)> {
    let mut so_far = 0.0;
    (0..LINES).rev().map(move |i| {
        let wanted = strength(i as f64 + 0.5, thickness);
        // What this line has to add to those already there.
        let opacity = 1.0 - (1.0 - wanted) / (1.0 - so_far);
        so_far = wanted;
        ((i + 1) as f64, opacity as f32)
    })
}
