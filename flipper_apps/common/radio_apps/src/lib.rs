//! The radio modem's apps: MeshCore, Meshtastic and PTT Radio each put the modem in a mode
//! of its own, so one at a time can use it. Which of the others is running, asking it to
//! close, and closing when asked.
//!
//! An app is found by the program its bundle runs, in `/proc`. It is asked to close with
//! SIGTERM, which is also how the panel ends an app; an app that called
//! [`watch_close_requests`] then sees [`close_requested`] and closes the way its Close
//! key does, saving what it has. Off Linux there is no other app to find.

pub mod modem;

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// The apps, by the programs they run as (the bundle's and the build's) and the name the
/// person knows them by.
const APPS: [(&[&str], &str); 3] = [
    (&["meshcore-companion", "meshcore-app"], "MeshCore"),
    (&["meshtastic-companion", "meshtastic-app"], "Meshtastic"),
    (&["pttradio-app"], "PTT Radio"),
];

/// Another radio app, running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub pid: u32,
    /// As the Apps list names it.
    pub name: &'static str,
}

/// Which app a program is, by its file name.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn app_of(program: &str) -> Option<&'static str> {
    APPS.iter().find(|(programs, _)| programs.contains(&program)).map(|(_, name)| *name)
}

/// The first radio app running other than `me` (as the Apps list names it, "MeshCore").
pub fn other_running(me: &str) -> Option<Peer> {
    running().into_iter().find(|p| p.name != me)
}

/// Every radio app running, this one included.
#[cfg(target_os = "linux")]
pub fn running() -> Vec<Peer> {
    let own = std::process::id();
    let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut found: Vec<Peer> = dir
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid != own)
        .filter_map(|pid| Some(Peer { pid, name: app_of(&program(pid)?)? }))
        .collect();
    found.sort_by_key(|p| p.pid);
    found
}

#[cfg(not(target_os = "linux"))]
pub fn running() -> Vec<Peer> {
    Vec::new()
}

/// The file name of the program `pid` runs, from its first argument.
#[cfg(target_os = "linux")]
fn program(pid: u32) -> Option<String> {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let first = cmdline.split(|b| *b == 0).next()?;
    let path = String::from_utf8_lossy(first);
    Some(path.rsplit('/').next()?.to_string())
}

/// Whether `peer` is still there.
#[cfg(target_os = "linux")]
pub fn still_running(peer: &Peer) -> bool {
    program(peer.pid).and_then(|p| app_of(&p)) == Some(peer.name)
}

#[cfg(not(target_os = "linux"))]
pub fn still_running(_peer: &Peer) -> bool {
    false
}

/// Ask `peer` to close, as the panel would.
#[cfg(target_os = "linux")]
pub fn ask_to_close(peer: &Peer) -> bool {
    still_running(peer) && unsafe { libc::kill(peer.pid as libc::pid_t, libc::SIGTERM) } == 0
}

#[cfg(not(target_os = "linux"))]
pub fn ask_to_close(_peer: &Peer) -> bool {
    false
}

static CLOSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "linux")]
extern "C" fn on_term(_: libc::c_int) {
    CLOSE.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// From now on SIGTERM no longer ends this app at once: [`close_requested`] says it came,
/// and the app closes itself, saving what it has.
pub fn watch_close_requests() {
    #[cfg(target_os = "linux")]
    unsafe {
        libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
}

/// Whether another app, or the panel, has asked this one to close.
pub fn close_requested() -> bool {
    CLOSE.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_known_by_bundle_and_build_names() {
        assert_eq!(app_of("meshcore-companion"), Some("MeshCore"));
        assert_eq!(app_of("meshtastic-app"), Some("Meshtastic"));
        assert_eq!(app_of("pttradio-app"), Some("PTT Radio"));
        assert_eq!(app_of("meshcore-aarch64.fap.AppImage"), None);
    }

    #[test]
    fn this_process_is_not_another_app() {
        assert!(running().iter().all(|p| p.pid != std::process::id()));
    }
}
