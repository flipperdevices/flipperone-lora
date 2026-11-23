//! `config.json`: the single source of truth for the modes.
//!
//! Codec settings, frame sizes and the `radio` block that becomes the `RadioConfig`
//! protobuf. Validated on load so a bad file fails at startup, not at the first PTT.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Everything a config file can be wrong at.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config file not found: tried {0:?}")]
    NotFound(Vec<PathBuf>),
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot parse {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{0}")]
    Invalid(String),
}

/// The file as a whole.
#[derive(Debug, Clone, Deserialize)]
pub struct ConfigRoot {
    #[serde(default = "one")]
    pub config_version: u32,
    #[serde(default)]
    pub defaults: Defaults,
    #[serde(default)]
    pub radio_defaults: RadioDefaults,
    #[serde(default)]
    pub modes: Vec<RawMode>,
}

fn one() -> u32 {
    1
}

impl Default for ConfigRoot {
    fn default() -> Self {
        Self {
            config_version: 1,
            defaults: Defaults::default(),
            radio_defaults: RadioDefaults::default(),
            modes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Defaults {
    #[serde(default = "lowest")]
    pub start_mode: String,
}

fn lowest() -> String {
    "lowest".to_owned()
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            start_mode: lowest(),
        }
    }
}

/// The radio parameters a mode inherits unless it overrides them.
///
/// Only the keys the firmware's `RadioConfig` can express: TCXO, regulator, RF
/// switch and the PA configuration are board options and live in the firmware.
#[derive(Debug, Clone, Deserialize)]
pub struct RadioDefaults {
    #[serde(default)]
    pub modem: u32,
    #[serde(default = "default_frequency")]
    pub frequency_hz: u32,
    #[serde(default = "default_power")]
    pub tx_power_dbm: i32,
    #[serde(default)]
    pub tx_ramp: i32,
    #[serde(default)]
    pub rx_boosted_gain: bool,
    #[serde(default = "default_bw")]
    pub lora_bandwidth_khz10: u32,
    #[serde(default = "default_sf")]
    pub lora_sf: u32,
    #[serde(default = "default_cr")]
    pub lora_cr: u32,
    /// 0 = auto (the chip's symbol-length rule), 1 = on, 2 = off.
    #[serde(default)]
    pub lora_ldro: u32,
    #[serde(default = "default_preamble")]
    pub lora_preamble_sym: u32,
    #[serde(default = "default_sync")]
    pub lora_sync_word: u32,
    #[serde(default = "default_lora_crc")]
    pub lora_crc: u32,
    #[serde(default)]
    pub lora_implicit: u32,
    #[serde(default)]
    pub lora_iq_inverted: u32,
    #[serde(default)]
    pub lora_symb_timeout: u32,
    #[serde(default = "default_bitrate")]
    pub gfsk_bitrate_bps: u32,
    #[serde(default = "default_deviation")]
    pub gfsk_freq_dev_hz: u32,
    #[serde(default = "default_rx_bw")]
    pub gfsk_rx_bw_khz10: u32,
    #[serde(default = "default_preamble")]
    pub gfsk_preamble_bits: u32,
    #[serde(default = "default_sync_len")]
    pub gfsk_sync_len: u32,
    #[serde(default = "default_sync_bytes")]
    pub gfsk_sync: String,
    #[serde(default = "default_crc_len")]
    pub gfsk_crc_len: u32,
    #[serde(default = "default_crc_seed")]
    pub gfsk_crc_seed: u32,
    #[serde(default = "default_crc_poly")]
    pub gfsk_crc_poly: u32,
    /// Accepts `true`/`false` and `1`/`0`, which `config.json` may carry for it.
    #[serde(default = "default_true", deserialize_with = "boolish")]
    pub gfsk_whitening: bool,
    #[serde(default = "default_whitening_seed")]
    pub gfsk_whitening_seed: u32,
    #[serde(default = "default_shaping")]
    pub gfsk_shaping: i32,
    #[serde(default)]
    pub gfsk_preamble_detect: i32,
    #[serde(default)]
    pub payload_mode: u32,
    #[serde(default)]
    pub fixed_len: u32,
}

fn default_frequency() -> u32 {
    868_300_000
}
fn default_power() -> i32 {
    22
}
fn default_bw() -> u32 {
    1250
}
fn default_sf() -> u32 {
    9
}
fn default_cr() -> u32 {
    5
}
fn default_preamble() -> u32 {
    8
}
fn default_sync() -> u32 {
    0x12
}
fn default_lora_crc() -> u32 {
    2
}
fn default_bitrate() -> u32 {
    19_200
}
fn default_deviation() -> u32 {
    4_800
}
fn default_rx_bw() -> u32 {
    293
}
fn default_sync_len() -> u32 {
    4
}
fn default_sync_bytes() -> String {
    "93 0B 51 DE".to_owned()
}
fn default_crc_len() -> u32 {
    2
}
fn default_crc_seed() -> u32 {
    0x1D0F
}
fn default_crc_poly() -> u32 {
    0x1021
}
/// A boolean that also accepts 1 and 0, the way the shared `config.json` writes it.
fn boolish<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Visitor;

    impl serde::de::Visitor<'_> for Visitor {
        type Value = bool;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a boolean or 0/1")
        }

        fn visit_bool<E>(self, value: bool) -> Result<bool, E> {
            Ok(value)
        }

        fn visit_u64<E>(self, value: u64) -> Result<bool, E> {
            Ok(value != 0)
        }

        fn visit_i64<E>(self, value: i64) -> Result<bool, E> {
            Ok(value != 0)
        }
    }

    deserializer.deserialize_any(Visitor)
}

fn default_true() -> bool {
    true
}
fn default_whitening_seed() -> u32 {
    0x01FF
}
fn default_shaping() -> i32 {
    5 - 3 // FSK_SHAPING_BT_0_5
}

impl Default for RadioDefaults {
    fn default() -> Self {
        Self {
            modem: 0,
            frequency_hz: default_frequency(),
            tx_power_dbm: default_power(),
            tx_ramp: 0,
            rx_boosted_gain: false,
            lora_bandwidth_khz10: default_bw(),
            lora_sf: default_sf(),
            lora_cr: default_cr(),
            lora_ldro: 0,
            lora_preamble_sym: default_preamble(),
            lora_sync_word: default_sync(),
            lora_crc: default_lora_crc(),
            lora_implicit: 0,
            lora_iq_inverted: 0,
            lora_symb_timeout: 0,
            gfsk_bitrate_bps: default_bitrate(),
            gfsk_freq_dev_hz: default_deviation(),
            gfsk_rx_bw_khz10: default_rx_bw(),
            gfsk_preamble_bits: default_preamble(),
            gfsk_sync_len: default_sync_len(),
            gfsk_sync: default_sync_bytes(),
            gfsk_crc_len: default_crc_len(),
            gfsk_crc_seed: default_crc_seed(),
            gfsk_crc_poly: default_crc_poly(),
            gfsk_whitening: true,
            gfsk_whitening_seed: default_whitening_seed(),
            gfsk_shaping: default_shaping(),
            gfsk_preamble_detect: 0,
            payload_mode: 0,
            fixed_len: 0,
        }
    }
}

/// One mode as the file spells it: only the keys it means to change.
#[derive(Debug, Clone, Deserialize)]
pub struct RawMode {
    pub index: u32,
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub codec: String,
    #[serde(default)]
    pub codec_mode: i32,
    pub sample_rate: u32,
    pub frame_ms: u32,
    pub frames_per_packet: u32,
    #[serde(default)]
    pub bitrate_bps: u32,
    #[serde(default)]
    pub length_prefixed: bool,
    pub codec_frame_bytes: u32,
    #[serde(default)]
    pub bit_packed: bool,
    #[serde(default)]
    pub codec_frame_bits: u32,
    #[serde(default)]
    pub radio: BTreeMap<String, serde_json::Value>,
}

/// Where `config.json` is looked for: next to the binary, the current directory,
/// then the repository's example directory. `PTTRADIO_CONFIG` wins.
pub fn resolve_config_path(explicit: Option<&Path>) -> Result<PathBuf, ConfigError> {
    if let Some(path) = explicit {
        return if path.is_file() {
            Ok(path.to_path_buf())
        } else {
            Err(ConfigError::NotFound(vec![path.to_path_buf()]))
        };
    }
    if let Some(env) = std::env::var_os("PTTRADIO_CONFIG") {
        let path = PathBuf::from(env);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(ConfigError::NotFound(vec![path]))
        };
    }
    let mut candidates = Vec::new();
    // An AppImage bundle: the runtime exports APPDIR, and the manifest, the icon and
    // the config sit at its root. A hosted app runs from an empty work directory of
    // flipctl's choosing, so nothing relative to the cwd can be relied on.
    if let Some(dir) = std::env::var_os("APPDIR") {
        candidates.push(PathBuf::from(dir).join("config.json"));
    }
    if let Some(dir) = std::env::var_os("HOME") {
        // A user's own copy wins over the one a bundle carries, which is how a
        // frequency or a mode table is changed without rebuilding the app.
        candidates.push(PathBuf::from(&dir).join(".config/pttradio/config.json"));
        candidates.push(PathBuf::from(&dir).join("pttradio.json"));
    }
    // The package directory: `CARGO_MANIFEST_DIR` covers tests and `cargo run`,
    // which is where a checked-out `config.json` sits.
    if let Some(dir) = std::env::var_os("CARGO_MANIFEST_DIR") {
        let dir = PathBuf::from(dir);
        candidates.push(dir.join("config.json"));
        // A crate inside a workspace keeps its config at the workspace root.
        for up in [1, 2, 3] {
            if let Some(root) = (0..up).try_fold(dir.as_path(), |acc, _| acc.parent()) {
                candidates.push(root.join("config.json"));
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // Beside the binary (an installed bundle), and the workspace root for
            // a binary in target/<profile> or target/<profile>/deps.
            candidates.push(dir.join("config.json"));
            for up in [1, 2, 3] {
                if let Some(root) = (0..up).try_fold(dir, |acc, _| acc.parent()) {
                    candidates.push(root.join("config.json"));
                }
            }
        }
    }
    candidates.push(PathBuf::from("config.json"));
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    Err(ConfigError::NotFound(candidates))
}

/// Read and validate the file.
pub fn load(path: Option<&Path>) -> Result<ConfigRoot, ConfigError> {
    let source = resolve_config_path(path)?;
    let text = std::fs::read_to_string(&source).map_err(|source_err| ConfigError::Read {
        path: source.clone(),
        source: source_err,
    })?;
    let root: ConfigRoot =
        serde_json::from_str(&text).map_err(|source_err| ConfigError::Parse {
            path: source.clone(),
            source: source_err,
        })?;
    if root.config_version != 1 {
        return Err(ConfigError::Invalid(format!(
            "{}: unsupported config_version {}",
            source.display(),
            root.config_version
        )));
    }
    if root.modes.is_empty() {
        return Err(ConfigError::Invalid(format!(
            "{}: 'modes' must be non-empty",
            source.display()
        )));
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests that resolve a config path share this. `APPDIR` is process-wide and the
    /// harness runs tests on parallel threads, so a test that sets it for its own
    /// fixture is indistinguishable from the environment to a test running beside it.
    /// One test's one-mode fixture was being read as the shipped config by another.
    static CONFIG_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_shipped_config_loads() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config.json");
        let root = load(Some(&path)).expect("config.json next to the crate");
        assert_eq!(root.modes.len(), 5);
        assert_eq!(root.defaults.start_mode, "lowest");
        assert_eq!(root.radio_defaults.frequency_hz, 868_300_000);
        let keys: Vec<_> = root.modes.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(keys, ["lowest", "low", "medium", "high", "highest"]);
    }

    #[test]
    fn a_bundle_finds_the_config_it_carries() {
        // A hosted app has no useful work directory: its cwd is an empty folder of
        // flipctl's choosing and the binary sits inside a read-only mount, so the
        // only place its config can be is beside the manifest, named by APPDIR.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.json"),
            r#"{"config_version":1,"defaults":{"start_mode":"lowest"},
                 "radio_defaults":{"frequency_hz":868300000},
                 "modes":[{"index":0,"key":"lowest","name":"Lowest","codec":"codec2",
                           "codec_mode":10,"sample_rate":8000,"frame_ms":40,
                           "frames_per_packet":20,"codec_frame_bytes":3,
                           "bit_packed":true,"codec_frame_bits":18}]}"#,
        )
        .unwrap();
        // SAFETY: the guard above serialises every test that resolves a config path,
        // so no other test can read this variable while it is set. `APPDIR` is
        // process-wide and a test beside this one resolves paths the same way.
        let _guard = CONFIG_ENV.lock().unwrap();
        unsafe { std::env::set_var("APPDIR", dir.path()) };
        let found = resolve_config_path(None);
        unsafe { std::env::remove_var("APPDIR") };
        let found = found.expect("APPDIR/config.json");
        assert_eq!(found, dir.path().join("config.json"));
    }

    #[test]
    fn an_unsupported_version_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(
            &path,
            r#"{"config_version": 2, "modes": [{"index":0,"key":"a","codec":"opus",
                "sample_rate":16000,"frame_ms":20,"frames_per_packet":1,"codec_frame_bytes":8}]}"#,
        )
        .unwrap();
        assert!(matches!(load(Some(&path)), Err(ConfigError::Invalid(_))));
    }

    #[test]
    fn missing_radio_keys_fall_back_to_the_defaults() {
        let defaults = RadioDefaults::default();
        assert_eq!(defaults.lora_bandwidth_khz10, 1250);
        assert_eq!(defaults.gfsk_sync, "93 0B 51 DE");
        assert!(defaults.gfsk_whitening);
    }
}
