// `deny`, not `forbid`: names for JavaScript have to be marked unsafe, and nothing else is.
#![deny(unsafe_code)]
//! asd.4op in a web page.
//!
//! The page runs this module twice, each with a memory of its own. On the page's thread a
//! [`Page`](page::Page) has the screen, the presets and the keys; in the audio worklet a
//! [`Player`](player::Player) has the engine. What the first changes goes to the second in messages,
//! which `page/page.js` and `page/audio.js` carry, so the page needs no memory shared between threads
//! and no special headers from its server.

pub mod exports;
mod fingers;
pub mod messages;
pub mod overload;
pub mod page;
pub mod player;
