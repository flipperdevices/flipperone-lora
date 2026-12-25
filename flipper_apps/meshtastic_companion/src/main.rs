#[cfg(target_os = "linux")]
mod ui;

#[cfg(target_os = "linux")]
flipctl_app::main!(ui::Companion::new());

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("meshtastic-app runs on the Flipper One; on a PC, try `cargo run --example console`");
}
