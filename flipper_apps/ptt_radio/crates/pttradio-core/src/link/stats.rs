//! The statistics a UI draws, and the jitter buffer they are measured from.

use std::sync::atomic::Ordering;

use crate::audio::Levels;
use crate::link::{Link, Shared};

/// A float sample queue with a bound: the jitter buffer.
#[derive(Default)]
pub struct PcmQueue {
    data: Vec<f32>,
}

impl PcmQueue {
    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn clear(&mut self) {
        self.data.clear();
    }

    pub fn push(&mut self, pcm: &[f32]) {
        self.data.extend_from_slice(pcm);
    }

    /// Take `n` samples, padding with silence if there are not that many.
    pub fn pop(&mut self, n: usize) -> (Vec<f32>, usize) {
        if n == 0 {
            return (Vec::new(), 0);
        }
        if self.data.len() >= n {
            let rest = self.data.split_off(n);
            let out = std::mem::replace(&mut self.data, rest);
            (out, 0)
        } else {
            let missing = n - self.data.len();
            let mut out = std::mem::take(&mut self.data);
            out.resize(n, 0.0);
            (out, missing)
        }
    }

    /// Keep at most `keep` samples from the tail; returns how many were dropped.
    pub fn trim_head(&mut self, keep: usize) -> usize {
        if self.data.len() > keep {
            let dropped = self.data.len() - keep;
            self.data.drain(..dropped);
            dropped
        } else {
            0
        }
    }
}

/// Everything a UI draws: flat and cheap to copy, taken once per frame.
#[derive(Debug, Clone, Default)]
pub struct LinkStats {
    pub connected: bool,
    pub mode_index: u8,
    pub mode_name: String,
    pub mode_description: String,
    pub frequency_hz: u32,
    pub power_dbm: i32,
    pub ptt: bool,
    pub draining: bool,
    pub radio_state: i32,
    pub tx_packets: u32,
    pub tx_audio_packets: u32,
    pub tx_bytes: u64,
    pub tx_airtime_ms: f64,
    pub tx_queue: u32,
    pub tx_queue_max: u32,
    pub tx_drops: u32,
    pub tx_errors: u32,
    pub rx_packets: u32,
    pub rx_audio_packets: u32,
    pub rx_raw_packets: u32,
    pub rx_invalid_packets: u32,
    pub rx_lost: u32,
    pub rx_crc: u32,
    pub rx_header_errors: u32,
    pub rssi: f32,
    pub snr: f32,
    /// Background noise the modem measured while idling, dBm; 0 until it has one.
    pub noise_floor_dbm: i32,
    pub freq_error_hz: i32,
    pub jitter_ms: f64,
    pub underruns: u32,
    pub usb_tx: u64,
    pub usb_rx: u64,
    pub usb_crc: u64,
    pub levels: Levels,
    pub last_error: String,
    pub logs: Vec<String>,
    pub codec_name: String,
    /// The modems's payload rate in bits per second, which is what tells two `codec2` modes
    /// apart: the codec's name alone is the same at 700 and at 3200.
    pub bitrate_bps: u32,
    /// Whether the radio is in LoRa rather than GFSK.
    ///
    /// The panel shows an SNR only for LoRa: GFSK has no spreading, so the firmware's SNR
    /// register reads whatever noise is on the channel and means nothing a person can use.
    pub lora: bool,
    pub audio_in: String,
    pub audio_out: String,
    pub record_path: String,
    pub dsp_enabled: bool,
    /// Playback volume, 0..=100.
    pub volume: u8,
    /// Packets of the device queue the host is still waiting on.
    pub inflight: u32,
}

impl LinkStats {
    /// The receive loss as a percentage, 0 when nothing arrived.
    pub fn loss_percent(&self) -> f64 {
        let total = self.rx_audio_packets + self.rx_lost;
        if total == 0 {
            0.0
        } else {
            100.0 * f64::from(self.rx_lost) / f64::from(total)
        }
    }

    /// A one-line state for a status row: `TX`, `drain`, `RX` or `offline`.
    pub fn path(&self) -> &'static str {
        if !self.connected {
            "offline"
        } else if self.ptt {
            "TX"
        } else if self.draining {
            "drain"
        } else {
            "RX"
        }
    }
}

impl Link {
    /// Read everything a UI needs without holding any lock for long.
    pub fn snapshot(&self) -> LinkStats {
        let shared: &Shared = &self.shared;
        let mode = shared.mode.lock().unwrap().clone();
        let fw = shared.fw_stats.lock().unwrap().clone();
        let (audio_in, audio_out) = self.audio_devices();
        let jitter = {
            let play = shared.play.lock().unwrap();
            if mode.sample_rate == 0 {
                0.0
            } else {
                1000.0 * play.len() as f64 / mode.sample_rate as f64
            }
        };
        let counters = self.radio.counters();
        let logs = shared.logs.lock().unwrap().clone();
        let last_error = shared.last_error.lock().unwrap().clone();
        let levels = self.audio.levels();
        LinkStats {
            connected: self.running.load(Ordering::SeqCst) && self.radio.is_healthy(),
            mode_index: mode.index,
            mode_name: mode.name.clone(),
            mode_description: mode.description.clone(),
            frequency_hz: self.frequency_hz(),
            power_dbm: self.power_dbm(),
            ptt: self.ptt(),
            draining: self.draining(),
            radio_state: fw.state,
            tx_packets: fw.tx_packets,
            tx_audio_packets: shared.tx_audio_packets.load(Ordering::SeqCst),
            tx_bytes: *shared.tx_bytes.lock().unwrap(),
            tx_airtime_ms: self.radio.last_airtime_ms(),
            tx_queue: fw.tx_queue_depth,
            tx_queue_max: crate::radio::TX_QUEUE_LEN,
            tx_drops: fw.tx_queue_drops,
            tx_errors: fw.tx_errors + self.radio.tx_errors(),
            rx_packets: fw.rx_packets,
            rx_audio_packets: shared.rx_audio_packets.load(Ordering::SeqCst),
            rx_raw_packets: shared.rx_raw_packets.load(Ordering::SeqCst),
            rx_invalid_packets: shared.rx_invalid_packets.load(Ordering::SeqCst),
            rx_lost: shared.rx_lost.load(Ordering::SeqCst),
            rx_crc: fw.rx_crc_errors,
            rx_header_errors: fw.rx_header_errors,
            rssi: fw.rssi,
            snr: fw.snr,
            noise_floor_dbm: fw.noise_floor_dbm,
            freq_error_hz: fw.frequency_error,
            jitter_ms: jitter,
            underruns: shared.underruns.load(Ordering::SeqCst),
            usb_tx: counters.tx_frames,
            usb_rx: counters.rx_frames,
            usb_crc: counters.crc_errors,
            levels,
            last_error,
            logs,
            codec_name: mode.codec.name().to_owned(),
            bitrate_bps: mode.bitrate_bps,
            lora: mode.radio.modem == crate::radio_config::MODEM_LORA,
            audio_in,
            audio_out,
            record_path: self.record_path.clone(),
            dsp_enabled: self.dsp_enabled.load(Ordering::SeqCst),
            volume: *self.shared.volume.lock().unwrap(),
            inflight: self.radio.inflight(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jitter_buffer_keeps_the_newest_samples() {
        let mut queue = PcmQueue::default();
        queue.push(&vec![0.5f32; 1000]);
        assert_eq!(queue.trim_head(400), 600);
        assert_eq!(queue.len(), 400);
        assert_eq!(queue.pop(1).0[0], 0.5);
    }

    #[test]
    fn a_short_pop_pads_with_silence_and_reports_the_gap() {
        let mut queue = PcmQueue::default();
        queue.push(&[1.0, 2.0]);
        let (out, missing) = queue.pop(5);
        assert_eq!(missing, 3);
        assert_eq!(out[..2], [1.0, 2.0]);
        assert_eq!(&out[2..], &[0.0, 0.0, 0.0]);
        assert!(queue.is_empty());
    }

    #[test]
    fn loss_percent_of_nothing_is_zero() {
        let stats = LinkStats::default();
        assert_eq!(stats.loss_percent(), 0.0);
    }

    #[test]
    fn loss_percent_counts_against_what_arrived() {
        let stats = LinkStats {
            rx_audio_packets: 90,
            rx_lost: 10,
            ..Default::default()
        };
        assert!((stats.loss_percent() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_path_says_what_the_radio_is_doing() {
        let mut stats = LinkStats {
            connected: true,
            ..Default::default()
        };
        assert_eq!(stats.path(), "RX");
        stats.ptt = true;
        assert_eq!(stats.path(), "TX");
        stats.ptt = false;
        stats.draining = true;
        assert_eq!(stats.path(), "drain");
        stats.connected = false;
        assert_eq!(stats.path(), "offline");
    }
}
