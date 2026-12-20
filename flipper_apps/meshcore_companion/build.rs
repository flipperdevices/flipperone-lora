fn main() {
    // the panel's pages are the Flipper One's; a build for a PC has none
    #[cfg(target_os = "linux")]
    flipctl_app::build::compile("ui/pages.slint");
}
