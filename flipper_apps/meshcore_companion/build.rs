fn main() {
    println!("cargo:rerun-if-changed=assets/unifont.bin");
    if !std::path::Path::new("assets/unifont.bin").exists() {
        panic!("assets/unifont.bin is missing: run `python3 scripts/pack_unifont.py` first");
    }
    // the panel's pages are the Flipper One's; a build for a PC has none
    #[cfg(target_os = "linux")]
    flipctl_app::build::compile("ui/pages.slint");
}
