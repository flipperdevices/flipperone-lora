//! Audio backends: ALSA and Pulse/PipeWire subprocesses, plus a synthetic backend.
//!
//! All backends exchange 48 kHz mono int16 blocks. Resampling to the mode's rate
//! happens in the link.

mod devices;
mod null;
mod state;
mod swappable;
mod tool;

pub use devices::{ensure_pulse_env, name_of, sinks, sources, Device};
pub use null::NullBackend;
pub use state::{block_peak, block_rms, pcm_bytes, AudioState};
pub use swappable::Swappable;
use tool::{resolve_pulse, tool_present};
pub use tool::{ToolBackend, ToolKind};

use std::time::Duration;

pub const DEVICE_RATE: u32 = 48_000;
pub const BLOCK_MS: u32 = 20;
pub const BLOCK_SAMPLES: usize = (DEVICE_RATE * BLOCK_MS / 1000) as usize;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("{tool} is not installed")]
    MissingTool { tool: &'static str },
    #[error("cannot start {tool}: {source}")]
    Spawn {
        tool: &'static str,
        #[source]
        source: std::io::Error,
    },
}

/// Capture and playback levels for UI meters.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Levels {
    pub capture_rms: f32,
    pub capture_peak: f32,
    pub playback_rms: f32,
    pub playback_peak: f32,
}

impl Levels {
    pub fn capture_percent(&self) -> i32 {
        percent(self.capture_peak)
    }

    pub fn playback_percent(&self) -> i32 {
        percent(self.playback_peak)
    }

    pub fn capture_dbfs(&self) -> f64 {
        20.0 * f64::from(self.capture_rms + 1e-9).log10()
    }

    pub fn playback_dbfs(&self) -> f64 {
        20.0 * f64::from(self.playback_rms + 1e-9).log10()
    }
}

/// A peak as a percentage of the bar, on a dB scale.
///
/// Linear peak made the microphone unreadable: room noise sits near -50 dBFS and a voice
/// near -25, which is 2% and 10% of a linear bar - a meter that never moves. Sixty
/// decibels across the bar is the usual audio meter, and silence is zero.
fn percent(peak: f32) -> i32 {
    if peak <= 0.0 {
        return 0;
    }
    let db = 20.0 * peak.log10();
    ((db + 60.0) / 60.0 * 100.0).clamp(0.0, 100.0).round() as i32
}

/// Capture and playback at 48 kHz mono.
///
/// Implementations must allow a blocking capture read to run concurrently with
/// playback and level queries.
pub trait AudioBackend: Send + Sync {
    fn start(&self) -> Result<(), AudioError>;
    fn stop(&self);
    /// Return one captured block, or `None` when `timeout` expires.
    fn read_capture(&self, timeout: Duration) -> Option<Vec<i16>>;
    /// Discard buffered audio before starting a transmission.
    fn flush_capture(&self);
    fn write_playback(&self, pcm: &[i16]);
    fn levels(&self) -> Levels;
    fn device_in(&self) -> String;
    fn device_out(&self) -> String;
    fn capture_enabled(&self) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Auto,
    Alsa,
    Pulse,
    Playback,
    Null,
}

impl BackendKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "auto" => Some(Self::Auto),
            "alsa" => Some(Self::Alsa),
            "pulse" => Some(Self::Pulse),
            "playback" => Some(Self::Playback),
            "null" => Some(Self::Null),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BackendKind::Auto => "auto",
            BackendKind::Alsa => "alsa",
            BackendKind::Pulse => "pulse",
            BackendKind::Playback => "playback",
            BackendKind::Null => "null",
        }
    }
}

/// Build a backend. `capture = false` selects receive-only operation.
pub fn create(
    kind: BackendKind,
    input_device: &str,
    output_device: &str,
    capture: bool,
) -> Box<dyn AudioBackend> {
    match kind {
        BackendKind::Null => Box::new(NullBackend::new(440.0)),
        BackendKind::Alsa => Box::new(ToolBackend::new(
            ToolKind::Alsa,
            input_device,
            output_device,
            capture,
        )),
        BackendKind::Pulse => Box::new(ToolBackend::new(
            ToolKind::Pulse,
            &resolve_pulse(input_device, "source"),
            &resolve_pulse(output_device, "sink"),
            capture,
        )),
        BackendKind::Playback => Box::new(ToolBackend::new(
            ToolKind::Pulse,
            &resolve_pulse(input_device, "source"),
            &resolve_pulse(output_device, "sink"),
            false,
        )),
        BackendKind::Auto => {
            if tool_present("parec") && tool_present("pacat") {
                Box::new(ToolBackend::new(
                    ToolKind::Pulse,
                    &resolve_pulse(input_device, "source"),
                    &resolve_pulse(output_device, "sink"),
                    capture,
                ))
            } else if tool_present("arecord") && tool_present("aplay") {
                Box::new(ToolBackend::new(
                    ToolKind::Alsa,
                    input_device,
                    output_device,
                    capture,
                ))
            } else {
                Box::new(NullBackend::new(440.0))
            }
        }
    }
}
