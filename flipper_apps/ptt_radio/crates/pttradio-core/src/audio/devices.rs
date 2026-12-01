//! Pulse/PipeWire discovery and device labels.

use super::tool::tool_present;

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
/// The names have to be the ones the backend will be handed: Pulse sink names when the
/// Pulse tools are installed, ALSA device names otherwise. A host with PipeWire but no
/// `pulseaudio-utils` - which is how the board's image ships - has no `pactl` to ask, and
/// asking it anyway left the list with nothing but `System default`.
pub fn sinks() -> Vec<Device> {
    let mut out = vec![Device::new("default", "System default")];
    out.extend(if pulse_backend() {
        pactl_devices("sinks")
    } else {
        alsa_devices("aplay")
    });
    out
}

/// The sources a capture can come from, best first.
pub fn sources() -> Vec<Device> {
    // A monitor is a loopback of what is being played, never a microphone: offering it
    // as an input would let a person pick their own speaker as a mic and hear silence.
    let mut out = vec![Device::new("default", "System default")];
    let rest = if pulse_backend() {
        pactl_devices("sources")
            .into_iter()
            .filter(|d| !d.id.ends_with(".monitor"))
            .collect()
    } else {
        alsa_devices("arecord")
    };
    out.extend(rest);
    out
}

/// Whether the backend runs the Pulse tools, which is what decides the kind of name to
/// list.
///
/// It mirrors `create(Auto)`: `pacat` and `parec` present means Pulse, and without them the
/// backend falls back to `aplay`/`arecord`. Answered once: discovery runs on every render,
/// and `command -v` is a process.
fn pulse_backend() -> bool {
    static PULSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PULSE.get_or_init(|| tool_present("pacat") && tool_present("parec"))
}

/// The devices `aplay -L` / `arecord -L` name.
///
/// Each device is a line of its own and the indented lines under it describe it, the first
/// of them being the name. `null` is not a device - it discards samples - and `default` is
/// already the first entry.
fn alsa_devices(tool: &str) -> Vec<Device> {
    let Ok(out) = std::process::Command::new(tool).arg("-L").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_alsa_list(&String::from_utf8_lossy(&out.stdout))
}

/// The part of [`alsa_devices`] that reads the listing, so it can be tested without a card.
///
/// ALSA names one card several ways - `hw:`, `plughw:`, `sysdefault:`, `dmix:`/`dsnoop:` -
/// and each of them is the same physical device: listing them all put every card on the
/// page four times. One entry is kept per card and device, the `plughw` one when there is
/// one, because it converts rate and channels, which is what the link's fixed 48 kHz mono
/// asks of cards that would rather do something else.
fn parse_alsa_list(text: &str) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if line.starts_with(|c: char| c.is_whitespace()) {
            if let Some(last) = devices.last_mut() {
                if last.name.is_empty() {
                    last.name = shorten(trimmed);
                }
            }
            continue;
        }
        if matches!(trimmed, "null" | "default") {
            continue;
        }
        devices.push(Device::new(trimmed, ""));
    }

    // Fold the variants of one card into a single entry, keeping the first position and
    // letting a better variant take the place of a worse one.
    let mut out: Vec<Device> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for device in devices {
        let Some(key) = alsa_card_key(&device.id) else {
            out.push(device);
            continue;
        };
        match at.get(&key) {
            None => {
                at.insert(key, out.len());
                out.push(device);
            }
            Some(&index) => {
                if alsa_variant_rank(&device.id) < alsa_variant_rank(&out[index].id) {
                    out[index] = device;
                }
            }
        }
    }
    for device in &mut out {
        if device.name.is_empty() {
            device.name = shorten(&device.id);
        }
    }
    out
}

/// What a name like `plughw:CARD=HDMI,DEV=0` identifies: the card and the device on it.
///
/// `sysdefault:CARD=HDMI` names no device, and on these cards it is device 0.
fn alsa_card_key(id: &str) -> Option<String> {
    let (_, rest) = id.split_once("CARD=")?;
    let mut parts = rest.split(',');
    let card = parts.next().unwrap_or_default();
    let dev = parts
        .find_map(|part| part.strip_prefix("DEV="))
        .unwrap_or("0");
    Some(format!("{card}/{dev}"))
}

/// How well a name serves as *the* name of its card: lower is better.
fn alsa_variant_rank(id: &str) -> u8 {
    match id.split(':').next().unwrap_or_default() {
        "plughw" => 0,
        "hw" => 1,
        "sysdefault" => 2,
        "default" => 3,
        "dmix" | "dsnoop" => 4,
        _ => 5,
    }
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

    /// Without the Pulse tools the backend runs `aplay`/`arecord`, so the ids have to be
    /// the ones those take: the ALSA device names, named by the description under them.
    ///
    /// One card arrives under four names - `hw`, `plughw`, `sysdefault`, `dmix`/`dsnoop` -
    /// and the page must show it once. This is the board's own listing.
    #[test]
    fn alsa_devices_are_read_from_the_list_one_entry_per_card() {
        let text = "\
null
    Discard all samples (playback) or generate zero samples (capture)
pipewire
    PipeWire Sound Server
default
    Default ALSA Output (currently PipeWire Media Server)
hw:CARD=HDMI,DEV=0
    RK3576 HDMI, 27d50000.sai-i2s-hifi i2s-hifi-0
    Direct hardware device without any conversions
plughw:CARD=HDMI,DEV=0
    RK3576 HDMI, 27d50000.sai-i2s-hifi i2s-hifi-0
    Hardware device with all software conversions
sysdefault:CARD=HDMI
    RK3576 HDMI, 27d50000.sai-i2s-hifi i2s-hifi-0
    Default Audio Device
dmix:CARD=HDMI,DEV=0
    RK3576 HDMI, 27d50000.sai-i2s-hifi i2s-hifi-0
    Direct sample mixing device
hw:CARD=NAU8822,DEV=0
    On-board Analog NAU8822
plughw:CARD=NAU8822,DEV=0
    On-board Analog NAU8822
sysdefault:CARD=NAU8822
    On-board Analog NAU8822
dsnoop:CARD=NAU8822,DEV=0
    On-board Analog NAU8822
";
        let devices = parse_alsa_list(text);
        let ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "pipewire",
                "plughw:CARD=HDMI,DEV=0",
                "plughw:CARD=NAU8822,DEV=0"
            ],
            "one entry per card, the plug variant where there is one: {devices:?}"
        );
        assert_eq!(devices[0].name, "PipeWire Sound Server");
        assert!(
            devices[1].name.starts_with("RK3576 HDMI"),
            "the device is named by the line under it, not by the driver: {:?}",
            devices[1].name
        );
        assert_eq!(devices[2].name, "On-board Analog NAU8822");
    }

    /// A card that names no `plughw` keeps the best name it does offer, and is listed once.
    #[test]
    fn a_card_without_a_plug_variant_is_listed_once() {
        let text = "\
hw:CARD=X,DEV=0
    Card X
sysdefault:CARD=X
    Card X
";
        let devices = parse_alsa_list(text);
        let ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["hw:CARD=X,DEV=0"], "{devices:?}");
    }

    /// Two devices on one card are two devices, not one.
    #[test]
    fn two_devices_on_one_card_are_both_listed() {
        let text = "\
hw:CARD=X,DEV=0
    Card X, first
hw:CARD=X,DEV=1
    Card X, second
";
        let devices = parse_alsa_list(text);
        assert_eq!(devices.len(), 2, "{devices:?}");
    }

    /// An ALSA device with no description is still listed, under its id.
    #[test]
    fn an_alsa_device_without_a_description_is_named_by_its_id() {
        let devices = parse_alsa_list("plughw:CARD=X\n");
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "plughw:CARD=X");
        assert_eq!(devices[0].name, "plughw:CARD=X");
    }
}
