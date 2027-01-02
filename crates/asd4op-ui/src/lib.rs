#![forbid(unsafe_code)]
//! asd.4op's screen: draws a [`View`] into a picture, at any scale.
//!
//! The crate knows nothing about plugins, windows or hosts. A caller fills in a [`View`],
//! lets a [`Screen`] draw it, and puts the pixels wherever they are to be seen.
//!
//! [`Controls`] do the other direction. They take what the user does with pointer and keys,
//! give back edits of parameters and what to draw again, and fill in the [`View`].

mod canvas;
mod colour;
mod controls;
mod coverage;
mod envelope;
mod faces;
mod flatten;
mod fm_switch;
mod font;
mod geometry;
mod glow;
mod graph;
mod input;
mod instant;
mod knob;
mod known_shapes;
mod layout;
mod operator_letters;
mod operator_tabs;
mod page;
mod parallel;
mod path;
mod picture;
mod preset_category;
mod preset_field;
mod preset_sheet;
mod presets;
mod range;
mod ratio;
mod save_panel;
mod screen;
mod screen_keyboard;
mod sheet;
mod strip;
mod stroke;
mod switch;
mod target_field;
mod target_sheet;
mod text;
mod text_field;
mod theme;
mod upright;
mod value;
mod version_line;
mod view;
mod wave;

pub use controls::Controls;
pub use faces::FONT;
pub use geometry::{Point, Rect, Vec2};
pub use input::{Button, Edit, Input, Key, Modifiers, Redraw, Response};
pub use instant::Instant;
pub use layout::{HEIGHT, KEYBOARD_HEIGHT, Part, WIDTH, area};
pub use page::{Page, step_bars};
pub use preset_category::{PRESET_KINDS, PresetCategory, preset_kind};
pub use presets::{
    Deletion, PresetField, PresetProblem, PresetRequest, PresetSheet, PresetView, SavePanel,
    SavedSound, SheetContent, same_letters,
};
pub use range::PointedKnob;
pub use screen::{PixelArea, Screen};
pub use screen_keyboard::{KeyboardView, Play, Played};
pub use theme::Accent;
pub use upright::{Piece, UPRIGHT_HEIGHT, UPRIGHT_WIDTH, Upright};
pub use version_line::DOWNLOADS;
pub use view::{
    Copying, Display, Knob, PointedBar, Readout, Readouts, Selection, TextField, Typing, View,
};
pub use wave::{Bars, bars};
