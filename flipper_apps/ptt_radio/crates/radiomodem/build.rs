//! Generated protobuf types for the radio modem RPC.
//!
//! The schema is the shared `protobuf/radio_modem.proto` at the repository root:
//! one copy for the firmware, the host library and this crate, so the two cannot
//! drift. The trade-off is that the crate reads a file outside its own directory,
//! which is fine while it is part of this repository and not published on its own.
//!
//! The crate is built from two layouts: the repository itself, where the root is a
//! few directories up, and the cross image, where only the app's directory is
//! mounted and the root is not above it at all. So the schema is found by walking up
//! for `protobuf/radio_modem.proto`, and `RADIOMODEM_PROTO` names it outright when
//! the build mounts it somewhere else.

use std::path::{Path, PathBuf};

fn main() {
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let schema = schema_path(&crate_dir);
    let schema_dir = schema
        .parent()
        .expect("the schema has a directory")
        .to_path_buf();

    println!("cargo:rerun-if-changed={}", schema.display());
    println!("cargo:rerun-if-env-changed=RADIOMODEM_PROTO");
    prost_build::Config::new()
        .compile_protos(&[&schema], &[schema_dir])
        .expect("compile radio_modem.proto");
}

/// The schema, by `RADIOMODEM_PROTO` or by the nearest `protobuf/` above the crate.
fn schema_path(crate_dir: &Path) -> PathBuf {
    if let Some(named) = std::env::var_os("RADIOMODEM_PROTO") {
        return PathBuf::from(named);
    }
    for dir in crate_dir.ancestors() {
        let candidate = dir.join("protobuf").join("radio_modem.proto");
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "radio_modem.proto not found above {}; set RADIOMODEM_PROTO",
        crate_dir.display()
    );
}
