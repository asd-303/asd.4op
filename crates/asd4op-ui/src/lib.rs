#![forbid(unsafe_code)]
//! asd.4op's screen: draws a [`View`] into a picture, at any scale.
//!
//! The crate knows nothing about plugins, windows or hosts. A caller fills in a [`View`],
//! lets a [`Screen`] draw it, and puts the pixels wherever they are to be seen.
//!
//! [`Controls`] do the other direction. They take what the user does with pointer and keys,
//! give back edits of parameters and what to draw again, and fill in the [`View`].

mod controls;
mod envelope;
mod faces;
mod fm_switch;
mod graph;
mod input;
mod knob;
mod layout;
mod operator_letters;
mod operator_tabs;
mod page;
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
mod switch;
mod target_field;
mod target_sheet;
mod text_field;
mod theme;
mod upright;
mod value;
mod version_line;
mod view;
mod wave;

pub use controls::Controls;
pub use faces::FONT;
pub use input::{Button, Edit, Input, Key, Modifiers, Redraw, Response};
pub use layout::{HEIGHT, KEYBOARD_HEIGHT, Part, WIDTH, area};
pub use page::{Page, step_bars};
pub use plug_core::PresetProblem;
pub use plug_draw::{Instant, PixelArea, Point, Rect, Vec2};
pub use preset_category::{PRESET_KINDS, PresetCategory, preset_kind};
pub use presets::{
    Deletion, PresetField, PresetRequest, PresetSheet, PresetView, SavePanel, SavedSound,
    SheetContent, same_letters,
};
pub use range::PointedKnob;
pub use screen::Screen;
pub use screen_keyboard::{KeyboardView, Play, Played};
pub use theme::Accent;
pub use upright::{Piece, UPRIGHT_HEIGHT, UPRIGHT_WIDTH, Upright};
pub use version_line::DOWNLOADS;
pub use view::{
    Copying, Display, Knob, PointedBar, Readout, Readouts, Selection, TextField, Typing, View,
};
pub use wave::{Bars, bars};
