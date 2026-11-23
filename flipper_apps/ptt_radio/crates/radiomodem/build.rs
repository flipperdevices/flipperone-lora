//! Generated protobuf types for the radio modem RPC.
//!
//! `proto/radio_modem.proto` is a copy of `protobuf/radio_modem.proto`: a crate
//! cannot reach outside its own directory in a published or vendored build, and
//! the copy is what `tests/` compares against the original.
//! `scripts/check_proto.sh` reports when the two drift.

fn main() {
    println!("cargo:rerun-if-changed=proto/radio_modem.proto");
    let mut config = prost_build::Config::new();
    config
        .compile_protos(&["proto/radio_modem.proto"], &["proto"])
        .expect("compile radio_modem.proto");
}
