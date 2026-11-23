//! Pulse/PipeWire discovery and device labels.

/// One sound device as the panel lists it: what to pass to the backend, and what to
/// show a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The name a backend takes, e.g. a Pulse sink name or `default`.
    pub id: String,
    /// What the menu prints.
    pub name: String,
}

impl Device {
    fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
        }
    }
}

/// Point audio tools at the session Pulse/PipeWire server when a hosted app's
/// private runtime directory does not contain a working socket.
///
/// Preserve an explicit `PULSE_SERVER` and a working desktop configuration.
pub fn ensure_pulse_env() {
    if std::env::var_os("PULSE_SERVER").is_some_and(|v| !v.is_empty()) {
        return;
    }
    // The app's own runtime dir, when it has one, is what to try first - and it is what
    // `flipctl` gives a hosted app. It is not enough for the socket to *exist*: on this board
    // the app's `pulse/native` is a symlink to the session's socket, and `pactl` still fails
    // on it with `Failed to create secure directory (…): Too many levels of symbolic links`.
    // So ask the tools whether the directory they were handed actually works.
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from) {
        if dir.join("pulse").join("native").exists() && pulse_answers(&dir) {
            return;
        }
    }
    // The user's own runtime dir, found without a libc call: `XDG_RUNTIME_DIR` in the app's
    // environment is the *app's* fake one, but the same variable is set for the session and
    // that is the path the real server lives under.
    let real = std::path::PathBuf::from("/run/user")
        .join(session_uid())
        .join("pulse")
        .join("native");
    if real.exists() {
        // SAFETY: called once at startup, before audio worker threads are created.
        unsafe { std::env::set_var("PULSE_SERVER", format!("unix:{}", real.display())) };
    }
}

/// Whether the Pulse tools can actually reach a server through `dir`.
///
/// A socket file is not a server: the check has to be a round trip, which is what `pactl
/// info` is. It is one short-lived process at startup, before any audio is opened.
fn pulse_answers(dir: &std::path::Path) -> bool {
    std::process::Command::new("pactl")
        .arg("info")
        .env("XDG_RUNTIME_DIR", dir)
        .env_remove("PULSE_SERVER")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Find the session uid without a libc call.
fn session_uid() -> String {
    if let Some(uid) = std::env::var_os("UID") {
        return uid.to_string_lossy().into_owned();
    }
    // The directory the runtime lives in is named for the uid; take the one that has a pulse
    // socket, which is the session this app was started from.
    if let Ok(entries) = std::fs::read_dir("/run/user") {
        for entry in entries.flatten() {
            if entry.path().join("pulse").join("native").exists() {
                return entry.file_name().to_string_lossy().into_owned();
            }
        }
    }
    "0".to_owned()
}

/// The sinks a playback can go to, best first, with `default` always available.
///
/// `pactl` is the only tool on the device that can name them: ALSA has no notion of a
/// session-wide default, so a Pulse host that answers is the one worth asking.
pub fn sinks() -> Vec<Device> {
    let mut out = vec![Device::new("default", "System default")];
    out.extend(pactl_devices("sinks"));
    out
}

/// The sources a capture can come from, best first.
pub fn sources() -> Vec<Device> {
    // A monitor is a loopback of what is being played, never a microphone: offering it
    // as an input would let a person pick their own speaker as a mic and hear silence.
    let mut out = vec![Device::new("default", "System default")];
    out.extend(
        pactl_devices("sources")
            .into_iter()
            .filter(|d| !d.id.ends_with(".monitor")),
    );
    out
}

/// Return the host's human-readable description for a device id.
pub fn name_of(id: &str, input: bool) -> Option<String> {
    if id.is_empty() || id == "default" {
        return None;
    }
    let devices = if input { sources() } else { sinks() };
    devices.into_iter().find(|d| d.id == id).map(|d| d.name)
}

/// Parse `pactl -f json list sinks` / `sources`.
fn pactl_devices(kind: &str) -> Vec<Device> {
    let Ok(out) = std::process::Command::new("pactl")
        .args(["-f", "json", "list", kind])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_pactl_json(&out.stdout)
}

/// The part of [`pactl_devices`] that reads the JSON, so it can be tested without a server.
fn parse_pactl_json(raw: &[u8]) -> Vec<Device> {
    let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let id = item.get("name")?.as_str()?.trim();
            if id.is_empty() {
                return None;
            }
            // Hosts variously report missing descriptions as null, "(null)", or blank.
            let label = item
                .get("description")
                .and_then(|d| d.as_str())
                .map(str::trim)
                .filter(|d| !d.is_empty() && *d != "(null)")
                .unwrap_or(id);
            Some(Device::new(id, &shorten(label)))
        })
        .collect()
}

/// Bound unusually long descriptions before the UI applies its font-aware fit.
fn shorten(name: &str) -> String {
    let name = name.trim();
    if name.chars().count() <= MAX_DEVICE_CHARS {
        name.to_owned()
    } else {
        name.chars().take(MAX_DEVICE_CHARS - 2).collect::<String>() + ".."
    }
}

/// Character-count backstop; the UI performs the final pixel-width check.
const MAX_DEVICE_CHARS: usize = 30;

#[cfg(test)]
mod tests {
    use super::*;

    /// A socket file is not a server, and a symlink to one is not either.
    ///
    /// The app's runtime dir on this board has `pulse/native`, so "does the socket exist"
    /// answers yes - and `pactl` still fails on it, because `pulse` inside an app's dir is a
    /// link to the session's `pulse`, and the tools try to create a directory in it and hit
    /// `Too many levels of symbolic links`. The probe has to ask for a round trip.
    #[test]
    fn a_broken_socket_dir_is_not_mistaken_for_a_server() {
        let dir = std::env::temp_dir().join("ptt-pulse-probe-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("pulse")).unwrap();
        // A file where a socket should be: exists, answers nothing.
        std::fs::write(dir.join("pulse").join("native"), b"").unwrap();
        assert!(
            !pulse_answers(&dir),
            "a plain file was taken for a working Pulse server"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The panel names a device by its description, never by its state.
    ///
    /// `pactl list short sinks` has no description column: its fields are index, name,
    /// driver, format and *state*. Reading the last field as the name labelled every device
    /// `SUSPENDED` or `RUNNING`, so the Bluetooth headphones were listed but looked like a
    /// duplicate of the speaker. This is the JSON the parser is given now, trimmed to the
    /// fields it reads.
    #[test]
    fn a_device_is_named_by_its_description() {
        let json = br#"[
            {"name":"alsa_output.platform-dp0-sound.stereo-fallback",
             "description":"DisplayPort Digital Output","state":"SUSPENDED"},
            {"name":"bluez_output.54_55_D5_D4_41_F3.1",
             "description":"HUAWEI FreeBuds Pro 2","state":"RUNNING"}
        ]"#;
        let devices = parse_pactl_json(json);
        assert_eq!(devices.len(), 2, "both devices are listed: {devices:?}");
        assert_eq!(
            devices[0].id,
            "alsa_output.platform-dp0-sound.stereo-fallback"
        );
        assert_eq!(devices[0].name, "DisplayPort Digital Output");
        assert_eq!(devices[1].id, "bluez_output.54_55_D5_D4_41_F3.1");
        assert_eq!(
            devices[1].name, "HUAWEI FreeBuds Pro 2",
            "the headphones say what they are"
        );
        // And no device is ever named after its state.
        for d in &devices {
            assert!(
                !matches!(d.name.as_str(), "RUNNING" | "SUSPENDED" | "IDLE"),
                "{} is named after its state",
                d.id
            );
        }
    }

    /// A description the host reports as `null` is not a name.
    ///
    /// `pactl -f json` writes `"description": null` for a device it has no name for, and a
    /// host that stringifies its JSON can hand over the text `(null)` instead. Both reached
    /// the page as a device called `(null)`, and the fallback to the id never ran because the
    /// value was not empty - it was the word.
    #[test]
    fn a_null_description_falls_back_to_the_id() {
        let json = br#"[
            {"name":"a.sink","description":null},
            {"name":"b.sink","description":"(null)"},
            {"name":"c.sink","description":"  "}
        ]"#;
        let devices = parse_pactl_json(json);
        assert_eq!(devices.len(), 3, "every device is listed: {devices:?}");
        for d in &devices {
            assert!(
                !d.name.contains("null") && !d.name.trim().is_empty(),
                "{} was named {:?}",
                d.id,
                d.name
            );
        }
    }

    /// A description that is missing falls back to the id, not to an empty row.
    #[test]
    fn a_device_without_a_description_is_still_listed() {
        let json = br#"[{"name":"some.sink","state":"RUNNING"}]"#;
        let devices = parse_pactl_json(json);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "some.sink");
    }
}
