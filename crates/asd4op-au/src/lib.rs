#![forbid(unsafe_code)]
//! asd.4op as an Audio Unit (version 2): the CLAP plugin, and clap-wrapper's C++ code that offers
//! it to Mac hosts. Empty on other systems, which have no Audio Units.
#![cfg(target_os = "macos")]

// The wrapper looks for the CLAP plugin by the name of its entry symbol. Without this line Rust
// would see no use of the crate and leave it out.
use asd4op_clap as _;

clap_wrapper::export_auv2!();
