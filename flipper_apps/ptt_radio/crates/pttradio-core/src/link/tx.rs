//! The transmit half: capture, resample, encode, queue, and the drain barrier.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio::AudioBackend;
use crate::link::{
    float_to_int16, int16_to_float, Codecs, Shared, DEVICE_RATE, DRAIN_TIMEOUT, PLAYBACK_BLOCK_MS,
};
use crate::modes::ModeSpec;
use crate::radio::Radio;

/// What the capture side needs to know about the host.
pub(crate) struct DeviceFrame {
    capture_enabled: bool,
}

impl DeviceFrame {
    pub(crate) fn new(capture_enabled: bool) -> Self {
        Self { capture_enabled }
    }
}

/// The TX worker: called on its own thread until the link stops.
pub(crate) fn run(
    shared: Arc<Shared>,
    radio: Arc<Radio>,
    audio: Arc<dyn AudioBackend>,
    device: DeviceFrame,
) {
    while !shared.stop.load(Ordering::SeqCst) {
        let block = audio.read_capture(Duration::from_millis(30));
        let want = shared.ptt_want.load(Ordering::SeqCst);
        let active = shared.ptt_active.load(Ordering::SeqCst);

        if active && !want {
            flush(&shared, &radio);
            continue;
        }

        let pcm16 = match block {
            // A host with no capture device (a speaker-only handheld) still keys
            // the radio: encode silence while PTT is held so the transmission
            // matches the button. A capture device merely idling is left alone.
            Some(block) => Some(block),
            None if active && !device.capture_enabled => Some(vec![
                0i16;
                (DEVICE_RATE * PLAYBACK_BLOCK_MS / 1000)
                    as usize
            ]),
            None => None,
        };
        let Some(pcm16) = pcm16 else { continue };
        if !active {
            continue;
        }

        let mode = shared.mode.lock().unwrap().clone();
        let expected =
            (pcm16.len() as u64 * u64::from(mode.sample_rate)) as usize / DEVICE_RATE as usize;
        let pcm = {
            let mut resampler = shared.tx_resampler.lock().unwrap();
            resampler.process_fixed(&int16_to_float(&pcm16), expected)
        };
        let pcm = shared.processor.lock().unwrap().preprocess(&pcm);
        shared.tx_pcm.lock().unwrap().extend_from_slice(&pcm);
        drain_packets(&shared, &radio);
    }
    flush(&shared, &radio);
}

/// Cut complete packets out of the sample buffer and send them.
fn drain_packets(shared: &Shared, radio: &Radio) {
    if !shared.ptt_active.load(Ordering::SeqCst) {
        return;
    }
    let mode = shared.mode.lock().unwrap().clone();
    let needed = mode.samples_per_packet();
    loop {
        let chunk = {
            let mut buffer = shared.tx_pcm.lock().unwrap();
            if buffer.len() < needed {
                return;
            }
            buffer.drain(..needed).collect::<Vec<f32>>()
        };
        if !send_packet(shared, radio, &mode, &chunk, None, false) {
            return;
        }
    }
}

/// Encode and queue one packet.
///
/// `frames` overrides how many codec frames the chunk holds: the final packet of
/// a transmission carries only the complete frames that are there, which shortens
/// the PTT tail by up to one packet period.
fn send_packet(
    shared: &Shared,
    radio: &Radio,
    mode: &ModeSpec,
    chunk: &[f32],
    frames: Option<usize>,
    last: bool,
) -> bool {
    let frame_samples = mode.frame_samples();
    let count = frames.unwrap_or(mode.frames_per_packet);
    let seq = (shared.tx_seq.load(Ordering::SeqCst) & 0xFF) as u8;

    let packet = {
        let mut codecs = shared.codecs.lock().unwrap();
        let mut encoded: Vec<Vec<u8>> = Vec::with_capacity(count);
        for index in 0..count {
            let start = index * frame_samples;
            let end = (start + frame_samples).min(chunk.len());
            let mut frame = chunk[start..end].to_vec();
            frame.resize(frame_samples, 0.0);
            let pcm16 = float_to_int16(&frame);
            let result = match &mut *codecs {
                Codecs::Codec2 { encoder, .. } => encoder.encode(&pcm16).map_err(|e| e.to_string()),
                Codecs::Opus { encoder, .. } => encoder.encode(&pcm16).map_err(|e| e.to_string()),
            };
            match result {
                Ok(bytes) => encoded.push(bytes),
                Err(err) => {
                    shared.fail(format!("encode: {err}"));
                    return false;
                }
            }
        }
        match mode.format().encode(seq, &encoded, last) {
            Ok(packet) => packet,
            Err(err) => {
                shared.fail(format!("packet: {err}"));
                return false;
            }
        }
    };

    if let Err(err) = radio.tx_send(&packet) {
        shared.fail(format!("tx_data: {err}"));
        // A dead radio ends the transmission rather than spinning on it.
        shared.ptt_want.store(false, Ordering::SeqCst);
        shared.ptt_active.store(false, Ordering::SeqCst);
        return false;
    }

    shared.tx_seq.fetch_add(1, Ordering::SeqCst);
    shared.tx_audio_packets.fetch_add(1, Ordering::SeqCst);
    *shared.tx_bytes.lock().unwrap() += packet.len() as u64;
    true
}

/// Send the tail and let the queue drain in the background.
///
/// `tx_stop` is a barrier on the device queue and the slowest mode holds a packet
/// for 800 ms, so it runs on its own thread: the TX worker must stay responsive
/// and the UI shows "draining" until it returns.
fn flush(shared: &Arc<Shared>, radio: &Arc<Radio>) {
    if !shared.ptt_active.load(Ordering::SeqCst) {
        return;
    }
    if shared.draining.load(Ordering::SeqCst) {
        return;
    }
    let mode = shared.mode.lock().unwrap().clone();
    let pending = std::mem::take(&mut *shared.tx_pcm.lock().unwrap());
    shared.ptt_active.store(false, Ordering::SeqCst);
    shared.ptt_want.store(false, Ordering::SeqCst);
    shared.draining.store(true, Ordering::SeqCst);

    let frame_samples = mode.frame_samples();
    let complete = pending.len() / frame_samples;
    let count = complete.min(mode.frames_per_packet);
    if count > 0 {
        let chunk = &pending[..count * frame_samples];
        send_packet(shared, radio, &mode, chunk, Some(count), true);
    }
    shared.log("PTT off, draining");

    let shared = Arc::clone(shared);
    let radio = Arc::clone(radio);
    std::thread::Builder::new()
        .name("ptt-drain".to_owned())
        .spawn(move || {
            let started = Instant::now();
            let finished = radio.tx_stop(DRAIN_TIMEOUT);
            if !finished {
                shared.fail(format!(
                    "tx_stop: the device queue did not empty within {} s",
                    DRAIN_TIMEOUT.as_secs()
                ));
            }
            shared.draining.store(false, Ordering::SeqCst);
            shared.drain_done.notify_all();
            shared.log(format!(
                "TX queue empty after {} ms",
                started.elapsed().as_millis()
            ));
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use crate::codec::CodecSupport;
    use crate::config;
    use crate::link::Codecs;
    use crate::modes::ModeTable;
    use crate::packet::PACKET_MAGIC;

    #[test]
    fn a_packet_starts_with_the_magic_byte() {
        let root = config::load(None).unwrap();
        let table = ModeTable::from_config(&root).unwrap();
        let support = CodecSupport::probe();
        for mode in &table.modes {
            if !support.supports(mode.codec, mode.codec_mode) {
                continue;
            }
            let mut codecs = Codecs::build(mode).unwrap();
            let mut frames = Vec::new();
            for _ in 0..mode.frames_per_packet {
                let pcm: Vec<i16> = (0..mode.frame_samples())
                    .map(|i| ((i as f32 * 0.05).sin() * 3000.0) as i16)
                    .collect();
                let bytes = match &mut codecs {
                    Codecs::Codec2 { encoder, .. } => encoder.encode(&pcm).unwrap(),
                    Codecs::Opus { encoder, .. } => encoder.encode(&pcm).unwrap(),
                };
                frames.push(bytes);
            }
            let packet = mode.format().encode(0, &frames, false).unwrap();
            assert_eq!(packet[0], PACKET_MAGIC, "{}", mode.key);
            assert!(
                packet.len() <= crate::packet::RADIO_MAX_PAYLOAD,
                "{}: {} bytes does not fit a radio payload",
                mode.key,
                packet.len()
            );
            // A fixed or bit-packed codec fills its frames to the byte, so the
            // packet length is exactly what the airtime table promises. Opus is
            // variable and only has to stay inside it.
            if mode.packing.is_fixed_size() {
                assert_eq!(
                    packet.len(),
                    mode.payload_bytes(),
                    "{}: encoded length must match the table",
                    mode.key
                );
            }
        }
    }
}
