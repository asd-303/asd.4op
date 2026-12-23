#![forbid(unsafe_code)]
//! asd.4op as a VST3 plugin: the CLAP plugin, and clap-wrapper's C++ code that offers it to VST3
//! hosts. A crate of its own, so that building the CLAP needs no C++ compiler.

// The wrapper looks for the CLAP plugin by the name of its entry symbol. Without this line Rust
// would see no use of the crate and leave it out.
use asd4op_clap as _;

clap_wrapper::export_vst3!();
