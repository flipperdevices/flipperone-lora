//! Everything the panel needs from one running link, in one place.
//!
//! `Session` owns the pieces the UI must not manage itself: the radio, the audio
//! backend, the link and its threads. The UI asks it for a snapshot and calls one
//! method per key.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use anyhow::{Context, Result};
use pttradio_core::audio::{self, AudioBackend};
use pttradio_core::{Limits, Link, LinkConfig, LinkStats, ModeSpec, ModeTable, Radio};

use crate::cli::Args;

/// What the panel is bound to.
pub struct Session {
    link: Link,
    table: ModeTable,
    port: String,
    firmware: String,
    frequency_hz: AtomicU32,
    power_dbm: AtomicU32,
    /// The transmit window the board reported at open, Hz and dBm.
    limits: Limits,
}

impl Session {
    /// Open the radio and build the link; nothing is transmitting yet.
    pub fn open(args: &Args) -> Result<Self> {
        let root = pttradio_core::config::load(args.config.as_deref())
            .context("loading config.json (use --config)")?;
        let table = ModeTable::from_config(&root).context("validating the mode table")?;

        let radio = Radio::connect(args.port.as_deref())
            .with_context(|| connection_hint(args.port.as_deref()))?;
        let port = radio.port().display().to_string();
        let firmware = radio.info().version_string().to_owned();
        // stderr, not stdout: stdout is the panel's, and anything printed there
        // before the first frame shows through the blank rows.
        eprintln!("connected to {port}: firmware {firmware}");

        let mode = match args.mode.as_deref() {
            Some(text) => resolve_mode(text, &table)?,
            None => table.default().clone(),
        };
        // A device that has never been configured reports 0 Hz; the config wins.
        let device_config = radio.config();
        let frequency_hz = args
            .freq
            .map(|mhz| (mhz * 1e6).round() as u32)
            .or_else(|| {
                device_config
                    .as_ref()
                    .map(|c| c.frequency)
                    .filter(|hz| *hz > 0)
            })
            .unwrap_or(root.radio_defaults.frequency_hz);
        let power_dbm = args
            .power
            .or_else(|| {
                device_config
                    .as_ref()
                    .map(|c| c.tx_power)
                    .filter(|dbm| *dbm != 0)
            })
            .unwrap_or(root.radio_defaults.tx_power_dbm);

        // The board's own window, not the chip's: what is outside it would be refused.
        let limits = radio.limits();
        let frequency_hz = limits.clamp_frequency(i64::from(frequency_hz));
        let power_dbm = limits.clamp_power(power_dbm);

        let audio_backend = build_audio(args);
        let link = Link::new(
            Arc::clone(&radio),
            audio_backend,
            mode,
            LinkConfig {
                mode_index: 0,
                frequency_hz,
                power_dbm,
                preprocess: !args.no_dsp,
                postprocess: !args.no_dsp,
                record_path: args.record.as_ref().map(|p| p.display().to_string()),
            },
        )
        .context("building the link")?;

        Ok(Self {
            link,
            table,
            port,
            firmware,
            frequency_hz: AtomicU32::new(frequency_hz),
            power_dbm: AtomicU32::new(power_dbm.max(0) as u32),
            limits,
        })
    }

    /// Apply the mode and start the audio threads.
    pub fn start(&mut self) -> Result<()> {
        self.link.start().context("starting the link")?;
        let (device_in, device_out) = self.link.audio_devices();
        eprintln!("audio in: {device_in}   out: {device_out}");
        Ok(())
    }

    /// Release PTT, drain, close the port and the audio devices.
    pub fn shutdown(&mut self) {
        self.link.stop();
    }

    pub fn stats(&self) -> LinkStats {
        self.link.snapshot()
    }

    pub fn table(&self) -> &ModeTable {
        &self.table
    }

    pub fn port_name(&self) -> &str {
        &self.port
    }

    pub fn firmware(&self) -> &str {
        &self.firmware
    }

    /// Switch to the mode at `index`, returning its name.
    pub fn set_mode(&self, index: u8) -> Result<String> {
        let mode = self
            .table
            .by_index(index)
            .with_context(|| format!("no mode with index {index}"))?
            .clone();
        let name = mode.name.clone();
        self.link.set_mode(mode)?;
        Ok(name)
    }

    pub fn toggle_ptt(&self) -> bool {
        self.link.toggle_ptt()
    }

    pub fn abort(&self) {
        self.link.abort();
    }

    pub fn toggle_dsp(&self) -> bool {
        self.link.toggle_dsp()
    }

    pub fn reset_stats(&self) {
        self.link.reset_stats();
    }

    /// Step the frequency by `steps` of 25 kHz, returning the note for the footer.
    pub fn frequency_step(&self, steps: i32) -> String {
        let current = self.frequency_hz.load(Ordering::SeqCst);
        let next = self
            .limits
            .clamp_frequency(i64::from(current) + i64::from(steps) * 25_000);
        match self.link.set_frequency(next) {
            Ok(()) => {
                self.frequency_hz.store(next, Ordering::SeqCst);
                format!("frequency {:.4} MHz", f64::from(next) / 1e6)
            }
            Err(err) => format!("frequency change failed: {err}"),
        }
    }

    /// Step the TX power by 1 dBm inside the window the board reported.
    pub fn power_step(&self, steps: i32) -> String {
        let current = self.power_dbm.load(Ordering::SeqCst) as i32;
        let next = self.limits.clamp_power(current + steps);
        match self.link.set_power(next) {
            Ok(()) => {
                self.power_dbm.store(next.max(0) as u32, Ordering::SeqCst);
                format!("power {next} dBm")
            }
            Err(err) => format!("power change failed: {err}"),
        }
    }
}

/// Resolve `--mode` as an index or a name.
fn resolve_mode(text: &str, table: &ModeTable) -> Result<ModeSpec> {
    let trimmed = text.trim();
    if let Ok(index) = trimmed.parse::<u8>() {
        return table
            .by_index(index)
            .cloned()
            .with_context(|| format!("no mode with index {index}"));
    }
    table
        .by_key(&trimmed.to_lowercase())
        .cloned()
        .with_context(|| {
            let keys: Vec<&str> = table.modes.iter().map(|m| m.key.as_str()).collect();
            format!("no mode named {trimmed}; known: {}", keys.join(", "))
        })
}

/// Build the audio backend, falling back to synthetic audio when it cannot start.
fn build_audio(args: &Args) -> Box<dyn AudioBackend> {
    let kind = args.audio_kind();
    let backend = audio::create(kind, &args.input_device, &args.output_device, true);
    // Probe before the link starts threads: a missing tool is a warning, not a
    // failed session.
    match backend.start() {
        Ok(()) => {
            backend.stop();
            backend
        }
        Err(err) => {
            eprintln!("audio backend failed ({err}); falling back to synthetic audio");
            audio::create(pttradio_core::BackendKind::Null, "default", "default", true)
        }
    }
}

fn connection_hint(port: Option<&Path>) -> String {
    match port {
        Some(path) => format!("opening {}", path.display()),
        None => "opening the radio modem (use --port, --list-ports, or check the cable)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pttradio_core::config;

    fn table() -> ModeTable {
        ModeTable::from_config(&config::load(None).unwrap()).unwrap()
    }

    #[test]
    fn a_mode_resolves_by_index_and_by_name() {
        let table = table();
        assert_eq!(resolve_mode("2", &table).unwrap().key, "medium");
        assert_eq!(resolve_mode("highest", &table).unwrap().index, 4);
        assert_eq!(resolve_mode(" LOW ", &table).unwrap().key, "low");
    }

    #[test]
    fn an_unknown_mode_lists_the_ones_that_exist() {
        let table = table();
        let err = resolve_mode("turbo", &table).unwrap_err().to_string();
        assert!(err.contains("lowest"), "{err}");
    }

    #[test]
    fn an_unknown_index_names_the_number() {
        let table = table();
        assert!(resolve_mode("9", &table)
            .unwrap_err()
            .to_string()
            .contains('9'));
    }
}
