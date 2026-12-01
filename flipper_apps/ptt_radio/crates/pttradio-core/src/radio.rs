//! One radio modem, driven with the vocabulary the voice link uses.
//!
//! The device has no PTT keying: a queued packet goes out as soon as the radio is
//! free. So `tx_send` queues and counts, `tx_stop` is a drain barrier over the
//! `TxDone` events, and `tx_abort` re-applies the configuration (which is what
//! clears the device's queue).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use radiomodem::proto::{event, Event, RadioConfig, RadioStats};
use radiomodem::{ports, timeouts, ClientError, RadioModemClient};

/// `RADIO_TX_QUEUE_LEN` in the firmware.
pub const TX_QUEUE_LEN: u32 = 8;
/// Keep the device queue shallow: it drops the *oldest* packet when full, and a
/// dropped packet is a hole in the middle of a word, not a late frame.
pub const TX_QUEUE_HIGH_WATER: u32 = 4;
/// One SX1262 payload.
pub const MAX_PAYLOAD: usize = 255;

/// Everything the radio adapter can fail at.
#[derive(Debug, thiserror::Error)]
pub enum RadioError {
    #[error("no radio modem found; pass a port or check USB")]
    NoDevice,
    #[error(transparent)]
    Rpc(#[from] ClientError),
    #[error("payload must be 1..={MAX_PAYLOAD} bytes, got {0}")]
    PayloadSize(usize),
}

/// What the device says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceInfo {
    pub protocol_version: u32,
    pub firmware_version: String,
    pub git_hash: String,
    pub target: u32,
    pub uid: Vec<u8>,
    pub max_payload: u32,
    pub capabilities: u32,
    pub uptime_ms: u32,
    /// Transmit window the board reports, Hz and dBm.
    pub limits: Limits,
}

impl DeviceInfo {
    pub fn uid_string(&self) -> String {
        self.uid.iter().map(|b| format!("{b:02X}")).collect()
    }

    pub fn version_string(&self) -> &str {
        if self.firmware_version.is_empty() {
            "?"
        } else {
            &self.firmware_version
        }
    }
}

impl From<radiomodem::proto::DeviceInfo> for DeviceInfo {
    fn from(info: radiomodem::proto::DeviceInfo) -> Self {
        let limits = Limits {
            freq_min_hz: info.freq_min_hz,
            freq_max_hz: info.freq_max_hz,
            power_min_dbm: info.power_min_dbm,
            power_max_dbm: info.power_max_dbm,
        };
        Self {
            protocol_version: info.protocol_version,
            firmware_version: info.firmware_version,
            git_hash: info.git_hash,
            target: info.target,
            uid: info.uid,
            max_payload: info.max_payload,
            capabilities: info.capabilities,
            uptime_ms: info.uptime,
            limits: if limits.is_sane() { limits } else { Limits::default() },
        }
    }
}

/// The transmit window a board reports: where it may tune to, and how hard it may
/// transmit.
///
/// It comes from the device, not from this crate: the firmware refuses anything
/// outside it with `STATUS_INVALID_PARAMETER`, so a UI that clamped to a range of
/// its own would offer values the device then rejects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub freq_min_hz: u32,
    pub freq_max_hz: u32,
    pub power_min_dbm: i32,
    pub power_max_dbm: i32,
}

impl Default for Limits {
    /// The SX1262's own window, for a device that did not say (older firmware) or
    /// answered with zeros. The device's answer replaces it.
    fn default() -> Self {
        Self {
            freq_min_hz: 150_000_000,
            freq_max_hz: 960_000_000,
            power_min_dbm: -9,
            power_max_dbm: 22,
        }
    }
}

impl Limits {
    /// Whether a report is usable: a range with ends, not an empty or inverted one.
    fn is_sane(&self) -> bool {
        self.freq_min_hz > 0
            && self.freq_min_hz < self.freq_max_hz
            && self.power_min_dbm <= self.power_max_dbm
    }

    /// Keep a frequency inside the window.
    pub fn clamp_frequency(&self, hz: i64) -> u32 {
        hz.clamp(i64::from(self.freq_min_hz), i64::from(self.freq_max_hz)) as u32
    }

    /// Keep a power inside the window.
    pub fn clamp_power(&self, dbm: i32) -> i32 {
        dbm.clamp(self.power_min_dbm, self.power_max_dbm)
    }

    /// Walk a value round the window, the way a row that picks one of a set wraps.
    pub fn wrap_power(&self, dbm: i32, steps: i32) -> i32 {
        let span = self.power_max_dbm - self.power_min_dbm + 1;
        if span <= 0 {
            return self.clamp_power(dbm);
        }
        let at = self.clamp_power(dbm) - self.power_min_dbm;
        self.power_min_dbm + (at + steps).rem_euclid(span)
    }
}

/// Counters the UI shows beside the link's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransportCounters {
    pub tx_frames: u64,
    pub rx_frames: u64,
    pub crc_errors: u64,
}

/// An event as the rest of the application sees it.
#[derive(Debug, Clone)]
pub enum RadioEvent {
    RxPacket(RxPacket),
    TxDone(TxDone),
    Stats(RadioStats),
}

/// One received payload with its metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct RxPacket {
    pub data: Vec<u8>,
    pub rssi: f32,
    pub snr: f32,
    pub frequency_error: i32,
    pub timestamp_ms: u32,
    pub crc_ok: bool,
    pub sequence: u32,
    pub channel: u8,
    pub frequency: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TxDone {
    pub tx_id: u32,
    pub timestamp_ms: u32,
    pub airtime_us: u32,
    pub ok: bool,
    pub queue_depth: u32,
}

/// The state the reader thread and the callers share.
///
/// Kept apart from `Radio` so the event listener can hold it directly: a closure
/// that captured the whole `Radio` would make the struct self-referential.
#[derive(Default)]
struct Shared {
    inflight: Mutex<u32>,
    cond: Condvar,
    last_airtime_us: AtomicU32,
    tx_errors: AtomicU32,
    sink: Mutex<Option<EventSink>>,
}

type EventSink = Arc<dyn Fn(RadioEvent) + Send + Sync>;

/// One modem on the RPC interface.
pub struct Radio {
    client: Arc<RadioModemClient>,
    port: PathBuf,
    info: DeviceInfo,
    /// The last configuration applied, for `tx_abort`.
    config: Mutex<Option<RadioConfig>>,
    shared: Arc<Shared>,
    next_tx_id: AtomicU32,
}

impl Radio {
    /// Open the given port, or discover the RPC interface of the only board, and
    /// read its identity.
    pub fn connect(port: Option<&Path>) -> Result<Arc<Self>, RadioError> {
        let path = match port {
            Some(path) => path.to_path_buf(),
            None => ports::find_port(ports::PortKind::Rpc).ok_or(RadioError::NoDevice)?,
        };
        let client = Arc::new(RadioModemClient::open(&path)?);
        let info = DeviceInfo::from(client.get_device_info(timeouts::INFO)?);
        let config = client.get_radio_config(timeouts::CONFIG).ok();

        let shared = Arc::new(Shared::default());
        let listener_shared = Arc::clone(&shared);
        client.set_listener(Some(Box::new(move |event: &Event| {
            on_event(&listener_shared, event);
        })));

        Ok(Arc::new(Self {
            client,
            port: path,
            info,
            config: Mutex::new(config),
            shared,
            next_tx_id: AtomicU32::new(0),
        }))
    }

    /// Install the callback every event is delivered to (on the reader thread).
    pub fn set_event_sink(&self, sink: Option<EventSink>) {
        *self.shared.sink.lock().unwrap() = sink;
    }

    pub fn info(&self) -> &DeviceInfo {
        &self.info
    }

    /// The transmit window the board reported, with the chip's own as a fallback.
    pub fn limits(&self) -> Limits {
        self.info.limits
    }

    pub fn port(&self) -> &Path {
        &self.port
    }

    pub fn client(&self) -> &Arc<RadioModemClient> {
        &self.client
    }

    pub fn counters(&self) -> TransportCounters {
        let (tx_frames, rx_frames, crc_errors) = self.client.counters();
        TransportCounters {
            tx_frames,
            rx_frames,
            crc_errors,
        }
    }

    pub fn is_healthy(&self) -> bool {
        self.client.is_healthy()
    }

    pub fn tx_errors(&self) -> u32 {
        self.shared.tx_errors.load(Ordering::Relaxed)
    }

    pub fn last_airtime_ms(&self) -> f64 {
        f64::from(self.shared.last_airtime_us.load(Ordering::Relaxed)) / 1000.0
    }

    // ------------------------------------------------------------------ control

    /// Apply a configuration and re-arm reception.
    ///
    /// `SetRadioConfig` clears the TX queue and stops reception on the device, so
    /// every caller would otherwise have to remember `rx_start`; a voice link
    /// always wants to be listening afterwards.
    pub fn set_config(&self, config: RadioConfig) -> Result<RadioConfig, RadioError> {
        let applied = self.client.set_radio_config(config, timeouts::CONFIG)?;
        *self.config.lock().unwrap() = Some(applied.clone());
        self.client.rx_start(0, false, timeouts::CONFIG)?;
        Ok(applied)
    }

    pub fn config(&self) -> Option<RadioConfig> {
        self.config.lock().unwrap().clone()
    }

    pub fn rx_start(&self, timeout_ms: u32, single: bool) -> Result<(), RadioError> {
        Ok(self.client.rx_start(timeout_ms, single, timeouts::CONFIG)?)
    }

    pub fn rx_stop(&self) -> Result<(), RadioError> {
        Ok(self.client.rx_stop(timeouts::CONFIG)?)
    }

    pub fn get_stats(&self) -> Result<RadioStats, RadioError> {
        Ok(self.client.get_stats(timeouts::STATS)?)
    }

    pub fn set_stats_period(&self, period_ms: u32) -> Result<u32, RadioError> {
        Ok(self.client.set_stats_period(period_ms, timeouts::STATS)?)
    }

    pub fn reset_stats(&self) -> Result<(), RadioError> {
        self.shared.tx_errors.store(0, Ordering::Relaxed);
        Ok(self.client.reset_stats(timeouts::STATS)?)
    }

    pub fn radio_reset(&self) -> Result<(), RadioError> {
        self.client.reset_radio(timeouts::RESET)?;
        self.client.rx_start(0, false, timeouts::CONFIG)?;
        Ok(())
    }

    pub fn bootloader(&self) -> Result<(), RadioError> {
        Ok(self.client.bootloader(timeouts::INFO)?)
    }

    // ----------------------------------------------------------------------- tx

    /// Queue one payload, waiting for room in the device queue first.
    pub fn tx_send(&self, payload: &[u8]) -> Result<u32, RadioError> {
        if payload.is_empty() || payload.len() > MAX_PAYLOAD {
            return Err(RadioError::PayloadSize(payload.len()));
        }
        self.wait_for_tx_slot(Duration::from_secs(3));
        let tx_id = self
            .next_tx_id
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        {
            let mut inflight = self.shared.inflight.lock().unwrap();
            *inflight += 1;
        }
        match self.client.send_packet(payload, tx_id, 0, timeouts::SEND) {
            Ok(depth) => Ok(depth),
            Err(err) => {
                let mut inflight = self.shared.inflight.lock().unwrap();
                *inflight = inflight.saturating_sub(1);
                drop(inflight);
                self.shared.cond.notify_all();
                Err(RadioError::Rpc(err))
            }
        }
    }

    /// Block until the device queue has room, but never longer than `limit`.
    ///
    /// A transient stall must not hang the audio worker: sending anyway is better
    /// than dropping the packet here, and the device drops the oldest one only if
    /// its queue really is full.
    fn wait_for_tx_slot(&self, limit: Duration) {
        let deadline = Instant::now() + limit;
        let mut inflight = self.shared.inflight.lock().unwrap();
        while *inflight >= TX_QUEUE_HIGH_WATER {
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            let (guard, _) = self
                .shared
                .cond
                .wait_timeout(inflight, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            inflight = guard;
        }
    }

    /// Drain barrier: wait until every queued packet reported `TxDone`.
    pub fn tx_stop(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut inflight = self.shared.inflight.lock().unwrap();
        while *inflight > 0 {
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (guard, _) = self
                .shared
                .cond
                .wait_timeout(inflight, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            inflight = guard;
        }
        true
    }

    /// Drop everything still queued on the device.
    ///
    /// The RPC has no abort request; re-applying the configuration clears the
    /// queue and stops the radio, and `set_config` arms reception again. An idle
    /// radio has nothing to drop, so the round trip is skipped.
    pub fn tx_abort(&self) -> Result<(), RadioError> {
        let pending = {
            let mut inflight = self.shared.inflight.lock().unwrap();
            let pending = *inflight > 0;
            *inflight = 0;
            drop(inflight);
            self.shared.cond.notify_all();
            pending
        };
        if pending {
            if let Some(config) = self.config() {
                self.set_config(config)?;
            }
        }
        Ok(())
    }

    pub fn tx_idle(&self) -> bool {
        *self.shared.inflight.lock().unwrap() == 0
    }

    pub fn inflight(&self) -> u32 {
        *self.shared.inflight.lock().unwrap()
    }
}

/// Route one device event to the counters and then to the application's sink.
fn on_event(shared: &Arc<Shared>, event: &Event) {
    let sink = shared.sink.lock().ok().and_then(|s| s.clone());
    match event.event.as_ref() {
        Some(event::Event::TxDone(done)) => {
            shared
                .last_airtime_us
                .store(done.airtime, Ordering::Relaxed);
            if done.status != radiomodem::proto::STATUS_OK {
                shared.tx_errors.fetch_add(1, Ordering::Relaxed);
            }
            {
                // One packet finished. The device's queue depth is a lower bound
                // on what is still pending: the host may have queued more that
                // USB has not delivered yet.
                let mut inflight = shared.inflight.lock().unwrap();
                *inflight = inflight.saturating_sub(1).max(done.queue_depth);
            }
            shared.cond.notify_all();
            if let Some(sink) = sink {
                sink(RadioEvent::TxDone(TxDone {
                    tx_id: done.tx_id,
                    timestamp_ms: done.timestamp,
                    airtime_us: done.airtime,
                    ok: done.status == radiomodem::proto::STATUS_OK,
                    queue_depth: done.queue_depth,
                }));
            }
        }
        Some(event::Event::RxPacket(rx)) => {
            shared.cond.notify_all();
            if let Some(sink) = sink {
                sink(RadioEvent::RxPacket(RxPacket {
                    data: rx.data.clone(),
                    rssi: rx.rssi,
                    snr: rx.snr,
                    frequency_error: rx.frequency_error,
                    timestamp_ms: rx.timestamp,
                    crc_ok: rx.crc_ok,
                    sequence: rx.sequence,
                    channel: rx.channel as u8,
                    frequency: rx.frequency,
                }));
            }
        }
        Some(event::Event::Stats(stats)) => {
            if let Some(sink) = sink {
                sink(RadioEvent::Stats(stats.clone()));
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uid_prints_as_uppercase_hex() {
        let info = DeviceInfo {
            uid: vec![0x15, 0x91, 0xd7, 0xb0],
            firmware_version: "r5".to_owned(),
            ..DeviceInfo::default()
        };
        assert_eq!(info.uid_string(), "1591D7B0");
        assert_eq!(info.version_string(), "r5");
    }

    #[test]
    fn an_empty_firmware_string_reads_as_a_question_mark() {
        assert_eq!(DeviceInfo::default().version_string(), "?");
    }

    /// The board's window arrives in `DeviceInfo`, and a firmware that predates it
    /// answers zeros - that is not a window of nothing, it is "not reported".
    #[test]
    fn a_window_the_device_did_not_report_falls_back_to_the_chip_range() {
        let silent = DeviceInfo::from(radiomodem::proto::DeviceInfo::default());
        assert_eq!(silent.limits, Limits::default());

        // An inverted range is no more usable than an empty one.
        let inverted = radiomodem::proto::DeviceInfo {
            freq_min_hz: 960_000_000,
            freq_max_hz: 150_000_000,
            power_min_dbm: 22,
            power_max_dbm: -9,
            ..Default::default()
        };
        assert_eq!(DeviceInfo::from(inverted).limits, Limits::default());

        // A reported one is taken as it is.
        let reported = radiomodem::proto::DeviceInfo {
            freq_min_hz: 863_000_000,
            freq_max_hz: 870_000_000,
            power_min_dbm: 2,
            power_max_dbm: 14,
            ..Default::default()
        };
        assert_eq!(
            DeviceInfo::from(reported).limits,
            Limits {
                freq_min_hz: 863_000_000,
                freq_max_hz: 870_000_000,
                power_min_dbm: 2,
                power_max_dbm: 14,
            }
        );
    }

    #[test]
    fn the_window_keeps_values_inside_it() {
        let limits = Limits {
            freq_min_hz: 863_000_000,
            freq_max_hz: 870_000_000,
            power_min_dbm: 2,
            power_max_dbm: 14,
        };
        assert_eq!(limits.clamp_frequency(862_000_000), 863_000_000);
        assert_eq!(limits.clamp_frequency(871_000_000), 870_000_000);
        assert_eq!(limits.clamp_frequency(868_000_000), 868_000_000);
        assert_eq!(limits.clamp_power(0), 2);
        assert_eq!(limits.clamp_power(20), 14);
        // and the wrap the panel's power row uses
        assert_eq!(limits.wrap_power(14, 1), 2);
        assert_eq!(limits.wrap_power(2, -1), 14);
        assert_eq!(limits.wrap_power(7, 1), 8);
    }

    /// The queue accounting is the part that silently loses packets when it is
    /// wrong, so it is exercised without a device.
    #[test]
    fn inflight_never_drops_below_the_device_queue_depth() {
        let shared = Arc::new(Shared::default());
        *shared.inflight.lock().unwrap() = 3;
        let done = Event {
            event: Some(event::Event::TxDone(radiomodem::proto::TxDone {
                tx_id: 1,
                timestamp: 0,
                airtime: 1000,
                status: radiomodem::proto::STATUS_OK,
                queue_depth: 2,
            })),
        };
        on_event(&shared, &done);
        // 3 - 1 = 2, and the device says 2 is still queued: consistent.
        assert_eq!(*shared.inflight.lock().unwrap(), 2);

        // A stale event claiming an empty queue must not zero a host-side count
        // that is higher than the device's own.
        let stale = Event {
            event: Some(event::Event::TxDone(radiomodem::proto::TxDone {
                tx_id: 2,
                timestamp: 0,
                airtime: 1000,
                status: radiomodem::proto::STATUS_OK,
                queue_depth: 0,
            })),
        };
        on_event(&shared, &stale);
        assert_eq!(*shared.inflight.lock().unwrap(), 1);
    }

    #[test]
    fn a_failed_txdone_is_counted_as_an_error() {
        let shared = Arc::new(Shared::default());
        let failed = Event {
            event: Some(event::Event::TxDone(radiomodem::proto::TxDone {
                tx_id: 9,
                timestamp: 0,
                airtime: 0,
                status: radiomodem::proto::Status::Timeout as i32,
                queue_depth: 0,
            })),
        };
        on_event(&shared, &failed);
        assert_eq!(shared.tx_errors.load(Ordering::Relaxed), 1);
    }
}
