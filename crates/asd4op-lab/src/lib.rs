#![forbid(unsafe_code)]
//! Developer tools for making sounds with asd.4op, not part of the plugin: a renderer that plays an
//! asd.4op sound into a WAV file the way the plugin plays it in a host, and an analysis that
//! measures the tempo, the kick and the bass of a WAV file and compares two of them.
//!
//! The files to analyse may come from anywhere. They are read with every size checked, and a
//! broken one is an error.

pub mod analysis;
pub mod compare;
pub mod render;
pub mod sound;
pub mod wav;
