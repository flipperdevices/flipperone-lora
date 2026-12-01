//! Command line for the terminal client.

use std::path::PathBuf;

use clap::{Parser, ValueEnum};

/// Which audio backend to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AudioChoice {
    /// Pulse/PipeWire when it is there, ALSA otherwise.
    Auto,
    Alsa,
    Pulse,
    /// Receive only: no capture device, e.g. a host without a microphone.
    Playback,
    /// Synthetic audio, no hardware.
    Null,
}

impl From<AudioChoice> for pttradio_core::BackendKind {
    fn from(value: AudioChoice) -> Self {
        match value {
            AudioChoice::Auto => Self::Auto,
            AudioChoice::Alsa => Self::Alsa,
            AudioChoice::Pulse => Self::Pulse,
            AudioChoice::Playback => Self::Playback,
            AudioChoice::Null => Self::Null,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "pttradio-tui",
    about = "Digital PTT radio host (SX1262 modem over USB RPC)",
    version
)]
pub struct Args {
    /// Serial port of the RPC interface (default: auto-detect)
    #[arg(long, value_name = "PORT")]
    pub port: Option<PathBuf>,

    /// List serial ports and exit
    #[arg(long)]
    pub list_ports: bool,

    /// Print the mode table and exit
    #[arg(long)]
    pub modes: bool,

    /// Initial mode: index or name
    #[arg(long, value_name = "MODE")]
    pub mode: Option<String>,

    /// Frequency in MHz; clamped to the range the device reports
    #[arg(long, value_name = "MHZ")]
    pub freq: Option<f64>,

    /// TX power in dBm; clamped to the range the device reports
    #[arg(long, value_name = "DBM")]
    pub power: Option<i32>,

    /// Audio backend
    #[arg(long, value_enum, default_value = "auto")]
    pub audio: AudioChoice,

    /// Capture device (arecord -D / parec --device)
    #[arg(long, default_value = "default")]
    pub input_device: String,

    /// Playback device
    #[arg(long, default_value = "default")]
    pub output_device: String,

    /// Shortcut for --audio null
    #[arg(long)]
    pub no_audio: bool,

    /// Write decoded RX audio to a 48 kHz mono WAV file
    #[arg(long, value_name = "FILE")]
    pub record: Option<PathBuf>,

    /// Start with the DSP chain disabled (D toggles it at runtime)
    #[arg(long)]
    pub no_dsp: bool,

    /// Path to config.json (default: found next to the binary or in the crate)
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,
}

impl Args {
    /// The backend this session should use.
    pub fn audio_kind(&self) -> pttradio_core::BackendKind {
        if self.no_audio {
            pttradio_core::BackendKind::Null
        } else {
            self.audio.into()
        }
    }
}
