use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use crate::codec::{Codec2, CodecError, OpusDecoder, OpusEncoder};
use crate::dsp::AudioProcessor;
use crate::modes::{Codec, ModeSpec};
use crate::resample::Resampler;

use super::stats::PcmQueue;
use super::{DEVICE_RATE, LOG_LINES};

/// The encoder/decoder pair of the current mode.
pub(crate) enum Codecs {
    Codec2 {
        encoder: Codec2,
        decoder: Codec2,
    },
    Opus {
        encoder: OpusEncoder,
        decoder: OpusDecoder,
    },
}

impl Codecs {
    pub(crate) fn build(mode: &ModeSpec) -> Result<Self, CodecError> {
        match mode.codec {
            Codec::Codec2 => Ok(Self::Codec2 {
                encoder: Codec2::new(mode.codec_mode)?,
                decoder: Codec2::new(mode.codec_mode)?,
            }),
            Codec::Opus => Ok(Self::Opus {
                encoder: OpusEncoder::new(mode.bitrate_bps, mode.sample_rate, mode.frame_ms)?,
                decoder: OpusDecoder::new(mode.sample_rate, mode.frame_ms)?,
            }),
        }
    }
}

/// The state the threads share.
pub(crate) struct Shared {
    pub mode: Mutex<ModeSpec>,
    pub codecs: Mutex<Codecs>,
    pub tx_resampler: Mutex<Resampler>,
    pub rx_resampler: Mutex<Resampler>,
    pub processor: Mutex<AudioProcessor>,
    /// Playback gain, 0..=100, shared so the reader thread and the page agree.
    pub volume: Mutex<u8>,

    pub ptt_want: AtomicBool,
    pub ptt_active: AtomicBool,
    pub draining: AtomicBool,

    pub tx_pcm: Mutex<Vec<f32>>,
    pub tx_seq: AtomicU32,
    pub tx_audio_packets: AtomicU32,
    pub tx_bytes: Mutex<u64>,

    pub play: Mutex<PcmQueue>,
    pub play_started: AtomicBool,
    pub play_start_at: Mutex<Option<Instant>>,
    pub empty_since: Mutex<Option<Instant>>,
    pub last_seq: Mutex<Option<u8>>,
    pub last_rx_time: Mutex<Option<Instant>>,

    pub rx_audio_packets: AtomicU32,
    pub rx_raw_packets: AtomicU32,
    pub rx_invalid_packets: AtomicU32,
    pub rx_lost: AtomicU32,
    pub underruns: AtomicU32,

    pub fw_stats: Mutex<radiomodem::proto::RadioStats>,
    pub last_error: Mutex<String>,
    pub logs: Mutex<Vec<String>>,

    pub stop: AtomicBool,
    /// Signalled when the drain thread finishes, so a stop can wait for it.
    pub drain_done: Condvar,
}

impl Shared {
    pub(crate) fn new(mode: ModeSpec, dsp: bool, codecs: Codecs) -> Self {
        Self {
            tx_resampler: Mutex::new(Resampler::new(DEVICE_RATE, mode.sample_rate)),
            rx_resampler: Mutex::new(Resampler::new(mode.sample_rate, DEVICE_RATE)),
            processor: Mutex::new(AudioProcessor::new(mode.sample_rate, dsp, dsp)),
            volume: Mutex::new(100),
            mode: Mutex::new(mode),
            codecs: Mutex::new(codecs),
            tx_pcm: Mutex::new(Vec::new()),
            play: Mutex::new(PcmQueue::default()),
            ptt_want: AtomicBool::new(false),
            ptt_active: AtomicBool::new(false),
            draining: AtomicBool::new(false),
            tx_seq: AtomicU32::new(0),
            tx_audio_packets: AtomicU32::new(0),
            tx_bytes: Mutex::new(0),
            play_started: AtomicBool::new(false),
            play_start_at: Mutex::new(None),
            empty_since: Mutex::new(None),
            last_seq: Mutex::new(None),
            last_rx_time: Mutex::new(None),
            rx_audio_packets: AtomicU32::new(0),
            rx_raw_packets: AtomicU32::new(0),
            rx_invalid_packets: AtomicU32::new(0),
            rx_lost: AtomicU32::new(0),
            underruns: AtomicU32::new(0),
            fw_stats: Mutex::new(radiomodem::proto::RadioStats::default()),
            last_error: Mutex::new(String::new()),
            logs: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
            drain_done: Condvar::new(),
        }
    }

    pub(crate) fn log(&self, text: impl AsRef<str>) {
        let stamp = timestamp();
        let mut logs = self.logs.lock().unwrap();
        logs.push(format!("{stamp} {}", text.as_ref()));
        if logs.len() > LOG_LINES {
            let drop = logs.len() - LOG_LINES;
            logs.drain(..drop);
        }
    }

    pub(crate) fn fail(&self, text: impl Into<String>) {
        let text = text.into();
        *self.last_error.lock().unwrap() = text.clone();
        self.log(text);
    }
}

fn timestamp() -> String {
    // HH:MM:SS without a date crate: the wall clock in seconds since the epoch is
    // all the log needs, and the panel shows it beside the message.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let day = secs % 86_400;
    format!("{:02}:{:02}:{:02}", day / 3600, (day % 3600) / 60, day % 60)
}
