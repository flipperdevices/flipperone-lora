//! Full-duplex audio link: packetisation, PTT, jitter buffering and statistics.
//!
//! TX, RX and playback run on separate threads. Releasing PTT sends the final
//! partial packet and drains the modem queue without blocking the audio worker.

mod control;
mod lifecycle;
pub mod rx;
mod shared;
pub mod stats;
pub mod tx;

use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::audio::{AudioBackend, AudioError, BackendKind, Swappable};
use crate::codec::CodecError;
use crate::modes::ModeSpec;
use crate::radio::Radio;
use crate::recorder::WavRecorder;

pub(crate) use shared::{Codecs, Shared};
pub use stats::{LinkStats, PcmQueue};
pub(crate) use tx::DeviceFrame;

/// Playback block, matching every audio backend.
pub const PLAYBACK_BLOCK_MS: u32 = 20;
/// Extra buffered audio before playback starts, so the next packet has a real
/// safety margin instead of arriving exactly as the buffer drains.
pub const PLAYBACK_START_MARGIN_MS: u32 = 80;
/// Device rate; every backend runs at 48 kHz mono.
pub const DEVICE_RATE: u32 = 48_000;
/// A gap larger than this is a new transmission, not packet loss.
pub const MAX_LOSS_GAP: u8 = 4;
/// Silence longer than this restarts the jitter buffer.
pub const RX_SILENCE_RESET: Duration = Duration::from_secs(2);
/// Stop playing once the buffer has been empty for this long.
pub const PLAYBACK_EMPTY_RESET: Duration = Duration::from_millis(500);
/// How long the release tail may take before it is given up on.
pub const DRAIN_TIMEOUT: Duration = Duration::from_secs(6);
/// Samples per playback block at the device rate.
pub const DEVICE_BLOCK_SAMPLES: usize = (DEVICE_RATE * PLAYBACK_BLOCK_MS / 1000) as usize;
/// How many log lines the UI keeps.
pub const LOG_LINES: usize = 12;

/// Everything the link needs to start.
#[derive(Debug, Clone)]
pub struct LinkConfig {
    pub mode_index: u8,
    pub frequency_hz: u32,
    pub power_dbm: i32,
    pub preprocess: bool,
    pub postprocess: bool,
    pub record_path: Option<String>,
}

/// What the link can fail at.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("unknown mode {0}")]
    UnknownMode(u8),
    #[error(transparent)]
    Radio(#[from] crate::radio::RadioError),
    #[error(transparent)]
    Codec(#[from] CodecError),
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error("cannot write {path}: {source}")]
    Recorder {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

/// One voice link over one radio.
pub struct Link {
    pub radio: Arc<Radio>,
    pub(crate) audio: Arc<dyn AudioBackend>,
    /// The same object as `audio`, kept concretely: swapping a device is a call the
    /// wrapper has and the trait does not.
    devices: Arc<Swappable>,
    pub(crate) shared: Arc<Shared>,
    pub(crate) recorder: Arc<Mutex<Option<WavRecorder>>>,
    pub record_path: String,
    pub dsp_enabled: AtomicBool,
    pub running: AtomicBool,
    pub capture_enabled: bool,
    pub frequency_hz: AtomicU32,
    pub power_dbm: AtomicU32,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl Link {
    /// Build the link and its codecs; nothing is started yet.
    pub fn new(
        radio: Arc<Radio>,
        audio: Box<dyn AudioBackend>,
        mode: ModeSpec,
        config: LinkConfig,
    ) -> Result<Self, LinkError> {
        Self::with_kind(radio, audio, BackendKind::Auto, mode, config)
    }

    /// The same, with the backend kind kept so the devices can be swapped later.
    pub fn with_kind(
        radio: Arc<Radio>,
        audio: Box<dyn AudioBackend>,
        kind: BackendKind,
        mode: ModeSpec,
        config: LinkConfig,
    ) -> Result<Self, LinkError> {
        let codecs = Codecs::build(&mode)?;
        let dsp_enabled = config.preprocess && config.postprocess;
        let capture_enabled = audio.capture_enabled();
        let record_path = config.record_path.clone().unwrap_or_default();
        let recorder = match config.record_path.as_deref() {
            Some(path) if !path.is_empty() => {
                Some(WavRecorder::create(path, DEVICE_RATE).map_err(|source| {
                    LinkError::Recorder {
                        path: path.to_owned(),
                        source,
                    }
                })?)
            }
            _ => None,
        };

        let devices = Arc::new(Swappable::new(kind, audio, capture_enabled));
        let audio: Arc<dyn AudioBackend> = devices.clone();

        Ok(Self {
            radio,
            audio,
            devices,
            shared: Arc::new(Shared::new(mode, dsp_enabled, codecs)),
            recorder: Arc::new(Mutex::new(recorder)),
            record_path,
            dsp_enabled: AtomicBool::new(dsp_enabled),
            running: AtomicBool::new(false),
            capture_enabled,
            frequency_hz: AtomicU32::new(config.frequency_hz),
            power_dbm: AtomicU32::new(config.power_dbm.max(0) as u32),
            threads: Mutex::new(Vec::new()),
        })
    }
}

/// int16 to float in [-1, 1).
pub fn int16_to_float(pcm: &[i16]) -> Vec<f32> {
    pcm.iter().map(|&s| s as f32 / 32768.0).collect()
}

/// float to int16, clipped.
pub fn float_to_int16(pcm: &[f32]) -> Vec<i16> {
    pcm.iter()
        .map(|&s| {
            let clipped = s.clamp(-1.0, 1.0);
            (clipped * 32767.0 + 0.5) as i16
        })
        .collect()
}
