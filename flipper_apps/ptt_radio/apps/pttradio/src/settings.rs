//! What the app remembers between runs.
//!
//! The page is a radio head: a frequency, a power, a volume, a preset and two audio
//! devices. Every one of them is something a person sets by hand, so every one of them is
//! worth keeping - an app that comes back on the default frequency after a restart asks the
//! person to tune it again.
//!
//! Kept apart from `config.json`, which is the image's own table of modes and anchors and
//! is read-only at runtime. This file is the app's, and a missing or unreadable one is not
//! an error: the app starts on the image's defaults exactly as it did before there was
//! anything to remember.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The settings one run leaves for the next.
///
/// Every field is an `Option` on purpose. A file written by an older build has fewer of
/// them, and a field that is absent has to mean "whatever the radio is on", not "zero":
/// a volume omitted by an older build must not come back as silence.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub frequency_hz: Option<u32>,
    pub power_dbm: Option<i32>,
    pub volume: Option<u8>,
    pub mode_index: Option<u8>,
    pub dsp_enabled: Option<bool>,
    pub audio_in: Option<String>,
    pub audio_out: Option<String>,
}

impl Settings {
    /// The place for the file: `$PTTRADIO_SETTINGS` if set, else `$XDG_CONFIG_HOME` or
    /// `~/.config`, under `pttradio/`.
    ///
    /// Deliberately *not* beside `config.json`. The bundle is a squashfs mounted read-only
    /// (`ro` on the mount, root-owned), so a file written next to its config cannot be
    /// created at all - the app asked to remember and lost every setting silently. What the
    /// image ships is read where it lies; what the app learns goes under the home directory,
    /// which is the only writable place it has.
    ///
    /// Read once, by [`crate::RadioApp::with_session`], and kept in the app after that: an
    /// app that resolved the path on every keypress would write each of them somewhere else
    /// as soon as an environment changed under it.
    pub fn path() -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("PTTRADIO_SETTINGS") {
            return Some(PathBuf::from(path));
        }
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(config.join("pttradio").join("settings.json"))
    }

    /// What the last run left, or the defaults when there is nothing to read.
    ///
    /// A file that cannot be parsed is reported and then ignored: refusing to start over a
    /// settings file would be worse than starting on the image's defaults.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str(&text) {
            Ok(settings) => settings,
            Err(err) => {
                crate::log(&format!(
                    "settings: {} is not readable: {err}",
                    path.display()
                ));
                Self::default()
            }
        }
    }

    /// Write the settings out. A failure is logged and otherwise ignored: the radio is
    /// running, and losing the memory of a keypress is not worth a dialog.
    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                crate::log(&format!(
                    "settings: cannot make {}: {err}",
                    parent.display()
                ));
                return;
            }
        }
        match serde_json::to_string_pretty(self) {
            Ok(text) => {
                if let Err(err) = std::fs::write(path, text + "\n") {
                    crate::log(&format!("settings: cannot write {}: {err}", path.display()));
                }
            }
            Err(err) => crate::log(&format!("settings: cannot encode: {err}")),
        }
    }
}
