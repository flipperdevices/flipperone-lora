//! Generated protobuf types for the radio modem RPC.
//!
//! The schema is the shared `protobuf/radio_modem.proto` at the repository root:
//! one copy for the firmware, the host library and this crate, so the two cannot
//! drift. The trade-off is that the crate reads a file outside its own directory,
//! which is fine while it is part of this repository and not published on its own.

use std::path::PathBuf;

fn main() {
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    // radiomodem -> crates -> ptt_radio -> flipper_apps -> repository root
    let root = crate_dir
        .ancestors()
        .nth(4)
        .expect("the crate sits four levels below the repository root")
        .to_path_buf();
    let schema_dir = root.join("protobuf");
    let schema = schema_dir.join("radio_modem.proto");

    println!("cargo:rerun-if-changed={}", schema.display());
    prost_build::Config::new()
        .compile_protos(&[schema], &[schema_dir])
        .expect("compile radio_modem.proto");
}
