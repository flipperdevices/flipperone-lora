//! Opening the radio for the panel app.
//!
//! The device has one radio and one sound path, so this is deliberately small: find
//! the RPC port, read the mode table, build the link and keep it running for as
//! long as the app does. Anything that fails is reported as a sentence the panel
//! can show, not as a panic: an app that dies leaves the user looking at a frozen
//! screen.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use pttradio_core::audio;
use pttradio_core::{
    config, CodecSupport, Limits, Link, LinkConfig, LinkStats, ModeSpec, ModeTable, Radio,
};

use crate::settings::Settings;

/// The radio, its link and the mode table, as the app holds them.
pub struct Session {
    link: Link,
    table: ModeTable,
    /// What the board said it may transmit on, read once when the radio opened.
    limits: Limits,
}

impl Session {
    /// Open the radio and start the link. `PTTRADIO_CONFIG` overrides the config,
    /// and `PTTRADIO_PORT` the port; both are useful on a desk.
    pub fn open() -> Result<Self> {
        let config_path = std::env::var_os("PTTRADIO_CONFIG").map(PathBuf::from);
        let root = config::load(config_path.as_deref()).context("loading config.json")?;
        let table = ModeTable::from_config(&root).context("validating the mode table")?;

        let port = std::env::var_os("PTTRADIO_PORT").map(PathBuf::from);
        let radio = Radio::connect(port.as_deref()).context("opening the radio modem")?;

        // The default mode is the first the codecs on this image can actually run.
        // A stock Debian libcodec2 has no 450 bit/s mode, so taking `default()` as
        // gospel bricks the app on a board whose Codec2 is the packaged one: the
        // link cannot be built and the panel reports "no radio" while the modem is
        // sitting right there.
        let support = CodecSupport::probe();
        let mode = table
            .modes
            .iter()
            .find(|mode| support.supports(mode.codec, mode.codec_mode))
            .cloned()
            .with_context(|| {
                let wanted: Vec<String> = table
                    .modes
                    .iter()
                    .map(|mode| format!("{} ({})", mode.name, mode.codec.name()))
                    .collect();
                crate::log(&format!(
                    "no mode can run here: need {}; codec2 {}, codec2-450 {}, opus {}",
                    wanted.join(", "),
                    yes_no(support.codec2),
                    yes_no(support.codec2_450),
                    yes_no(support.opus)
                ));
                "no mode can run here"
            })?;

        let device = radio.config();
        let frequency_hz = device
            .as_ref()
            .map(|cfg| cfg.frequency)
            .filter(|hz| *hz > 0)
            .unwrap_or(root.radio_defaults.frequency_hz);
        let power_dbm = device
            .as_ref()
            .map(|cfg| cfg.tx_power)
            .filter(|dbm| *dbm != 0)
            .unwrap_or(root.radio_defaults.tx_power_dbm);

        // What the last run left wins over both the radio and the image: a person who
        // tuned the frequency expects it back. The bundle's `config.json` and the firmware's
        // own config stay the defaults, for the values nobody has ever set.
        let saved = Settings::path()
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        let frequency_hz = saved.frequency_hz.unwrap_or(frequency_hz);
        let power_dbm = saved.power_dbm.unwrap_or(power_dbm);
        // The board's own window, read at open: a saved or configured value outside it
        // would be refused by the device, so it is brought inside instead.
        let limits = radio.limits();
        let frequency_hz = limits.clamp_frequency(i64::from(frequency_hz));
        let power_dbm = limits.clamp_power(power_dbm);
        let mode = saved
            .mode_index
            .and_then(|index| table.modes.iter().find(|mode| mode.index == index).cloned())
            .filter(|mode| support.supports(mode.codec, mode.codec_mode))
            .unwrap_or(mode);

        // The handheld has a speaker and a microphone, both through PipeWire:
        // `auto` picks them up, and a missing sound server leaves the link running
        // silently rather than refusing to start.
        let kind = pttradio_core::BackendKind::Auto;
        // A device that has since been unplugged must not keep the link from starting, so
        // the saved id is used as a preference and `auto` remains the fallback.
        let audio_in = saved.audio_in.as_deref().unwrap_or("default");
        let audio_out = saved.audio_out.as_deref().unwrap_or("default");
        let backend = audio::create(kind, audio_in, audio_out, true);
        // The panel can show this as a dialog, so it has to be a sentence a person
        // can act on: a refusal from the modem is either a wedged chip (reset it over
        // the CLI port) or a config the firmware does not accept.
        // The DSP is built into the link rather than switched on afterwards: `LinkConfig`
        // carries it, so a link that starts with the saved setting never opens with the
        // processor running in the state the person turned off.
        let dsp = saved.dsp_enabled.unwrap_or(true);
        let link = Link::with_kind(
            Arc::clone(&radio),
            backend,
            kind,
            mode.clone(),
            LinkConfig {
                mode_index: mode.index,
                frequency_hz,
                power_dbm,
                preprocess: dsp,
                postprocess: dsp,
                record_path: None,
            },
        )
        .context("building the link")?;
        // The panel can only show one line, so the exact values the link was built
        // with go to the log: a refusal from the device names a parameter, and this
        // is what says which parameter that was.
        eprintln!(
            "pttradio: link {} mode={} freq={frequency_hz} power={power_dbm}",
            mode.codec.name(),
            mode.name
        );
        crate::log(&format!(
            "link: mode={} codec={} freq={frequency_hz} power={power_dbm}",
            mode.name,
            mode.codec.name()
        ));
        link.start().map_err(|err| {
            // The hint is for the log: `radio reset` is a command line, and the page has no
            // room for one.
            crate::log(&format!(
                "link start failed: {err:#}; if it worked before, `radio reset` on the CLI port"
            ));
            err
        })?;

        Ok(Self { link, table, limits })
    }

    /// The serial port the link is on: the second half of "is the modem still there".
    pub fn port(&self) -> &std::path::Path {
        self.link.radio.port()
    }

    pub fn stats(&self) -> LinkStats {
        self.link.snapshot()
    }

    pub fn table(&self) -> &ModeTable {
        &self.table
    }

    /// The transmit window the board reported at open.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Switch modes, refusing one whose codec is not installed instead of letting
    /// the link fail with a codec error the user cannot act on.
    pub fn set_mode(&self, mode: ModeSpec) -> Result<()> {
        let support = CodecSupport::probe();
        anyhow::ensure!(
            support.supports(mode.codec, mode.codec_mode),
            "{} needs {}, which this image does not have",
            mode.name,
            match mode.codec {
                pttradio_core::Codec::Codec2
                    if mode.codec_mode == pttradio_core::CODEC2_MODE_450 =>
                    "Codec2 with the 450 bit/s mode",
                pttradio_core::Codec::Codec2 => "Codec2",
                pttradio_core::Codec::Opus => "Opus",
            }
        );
        self.link.set_mode(mode).context("switching mode")
    }

    pub fn set_frequency(&self, hz: u32) -> Result<()> {
        self.link.set_frequency(hz).context("setting frequency")
    }

    pub fn set_power(&self, dbm: i32) -> Result<()> {
        self.link.set_power(dbm).context("setting power")
    }

    /// The devices the link is running on.
    pub fn audio_devices(&self) -> (String, String) {
        self.link.audio_devices()
    }

    /// Point the running link at another source or sink.
    pub fn set_audio(&self, input: Option<&str>, output: Option<&str>) -> Result<()> {
        self.link
            .set_audio_devices(input, output)
            .context("switching the audio device")?;
        Ok(())
    }

    pub fn set_volume(&self, percent: u8) -> u8 {
        self.link.set_volume(percent)
    }

    pub fn toggle_dsp(&self) -> bool {
        self.link.toggle_dsp()
    }

    pub fn set_ptt(&self, on: bool) {
        self.link.set_ptt(on);
    }

    pub fn shutdown(&self) {
        self.link.stop();
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}
