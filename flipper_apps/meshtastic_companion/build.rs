fn main() {
    // the protobufs at the version the modem's Meshtastic firmware is built from
    println!("cargo:rerun-if-changed=vendor/protobufs/meshtastic");
    let files = [
        "meshtastic/mesh.proto",
        "meshtastic/admin.proto",
        "meshtastic/telemetry.proto",
        "meshtastic/portnums.proto",
        "meshtastic/channel.proto",
        "meshtastic/config.proto",
        "meshtastic/module_config.proto",
    ];
    let fds = protox::compile(files, ["vendor/protobufs"])
        .unwrap_or_else(|e| panic!("vendor/protobufs: {e} (git submodule update --init?)"));
    prost_build::Config::new().compile_fds(fds).expect("generate the protobufs");

    // the panel's pages are the Flipper One's; a build for a PC has none
    #[cfg(target_os = "linux")]
    flipctl_app::build::compile("ui/pages.slint");
}
