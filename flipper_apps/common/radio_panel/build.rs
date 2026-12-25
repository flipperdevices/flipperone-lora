fn main() {
    println!("cargo:rerun-if-changed=assets/unifont.bin");
    if !std::path::Path::new("assets/unifont.bin").exists() {
        panic!("radio_panel/assets/unifont.bin is missing: run `python3 scripts/pack_unifont.py` in flipper_apps/common/radio_panel");
    }
}
