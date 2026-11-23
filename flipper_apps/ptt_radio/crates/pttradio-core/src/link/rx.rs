//! The receive half: packet handling, the jitter buffer and playback.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audio::AudioBackend;
use crate::link::{
    float_to_int16, Codecs, PcmQueue, Shared, DEVICE_BLOCK_SAMPLES, MAX_LOSS_GAP,
    PLAYBACK_BLOCK_MS, PLAYBACK_EMPTY_RESET, PLAYBACK_START_MARGIN_MS, RX_SILENCE_RESET,
};
use crate::modes::Codec;
use crate::packet::PACKET_MAGIC;
use crate::radio::{RadioEvent, RxPacket};
use crate::recorder::WavRecorder;

/// Where received packets wait for the RX worker.
///
/// The radio's event listener runs on the transport thread and must not block, so
/// it drops the packet here; the worker decodes at its own pace.
static RX_QUEUE: Mutex<Vec<RxPacket>> = Mutex::new(Vec::new());

/// Handle one device event: statistics, a completed transmission, a packet.
pub(crate) fn on_radio_event(shared: &Arc<Shared>, event: RadioEvent) {
    match event {
        RadioEvent::Stats(stats) => {
            *shared.fw_stats.lock().unwrap() = stats;
        }
        RadioEvent::TxDone(done) => {
            if !done.ok {
                shared.fail(format!("TX failed (tx_id {})", done.tx_id));
            }
        }
        RadioEvent::RxPacket(packet) => {
            let mut queue = RX_QUEUE.lock().unwrap();
            if queue.len() >= 32 {
                queue.remove(0);
            }
            queue.push(packet);
        }
    }
}

/// The RX worker: decode whatever the listener queued.
pub(crate) fn run(shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        let packet = {
            let mut queue = RX_QUEUE.lock().unwrap();
            if queue.is_empty() {
                None
            } else {
                Some(queue.remove(0))
            }
        };
        match packet {
            Some(packet) => handle_packet(&shared, &packet),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn handle_packet(shared: &Shared, packet: &RxPacket) {
    if packet.data.is_empty() {
        return;
    }
    let now = Instant::now();
    {
        let mut last_rx = shared.last_rx_time.lock().unwrap();
        if let Some(previous) = *last_rx {
            if now.duration_since(previous) > RX_SILENCE_RESET {
                *shared.last_seq.lock().unwrap() = None;
                shared.play_started.store(false, Ordering::SeqCst);
            }
        }
        *last_rx = Some(now);
    }
    if packet.data[0] != PACKET_MAGIC {
        shared.rx_raw_packets.fetch_add(1, Ordering::SeqCst);
        return;
    }

    let mode = shared.mode.lock().unwrap().clone();
    let decoded = mode.format().decode(&packet.data);
    let (seq, frames, last) = match decoded {
        Ok(packet) => packet,
        Err(_) => {
            shared.rx_invalid_packets.fetch_add(1, Ordering::SeqCst);
            return;
        }
    };

    let mut codecs = shared.codecs.lock().unwrap();
    let mut play = shared.play.lock().unwrap();

    let mut fec_recovery = false;
    let previous = *shared.last_seq.lock().unwrap();
    if let Some(previous) = previous {
        let gap = seq.wrapping_sub(previous).wrapping_sub(1);
        if (1..=MAX_LOSS_GAP).contains(&gap) {
            shared.rx_lost.fetch_add(u32::from(gap), Ordering::SeqCst);
            let missing_frames = usize::from(gap) * mode.frames_per_packet;
            if mode.codec == Codec::Opus {
                // PLC for every missing frame but the last: the in-band FEC copy
                // in this packet's first frame can recover that one.
                for _ in 0..missing_frames.saturating_sub(1) {
                    if let Codecs::Opus { decoder, .. } = &mut *codecs {
                        if let Ok(pcm) = decoder.decode(None, false) {
                            play.push(&crate::link::int16_to_float(&pcm));
                        }
                    }
                }
                fec_recovery = true;
            } else {
                append_plc(&mode, &mut play, missing_frames);
            }
        } else if gap > MAX_LOSS_GAP {
            // A new transmission or a long dropout: do not count hundreds of
            // phantom losses, just restart the buffer.
            shared.rx_lost.fetch_add(1, Ordering::SeqCst);
            play.clear();
            shared.play_started.store(false, Ordering::SeqCst);
        }
    }
    *shared.last_seq.lock().unwrap() = Some(seq);

    for (index, frame) in frames.iter().enumerate() {
        let result = match &mut *codecs {
            Codecs::Codec2 { decoder, .. } => {
                if index == 0 && fec_recovery {
                    // Codec2 has no in-band FEC: conceal instead.
                    decoder.decode(frame)
                } else {
                    decoder.decode(frame)
                }
            }
            Codecs::Opus { decoder, .. } => {
                if index == 0 && fec_recovery {
                    // decode(fec=1) returns the *previous* (lost) frame.
                    match decoder.decode(Some(frame), true) {
                        Ok(pcm) => {
                            play.push(&crate::link::int16_to_float(&pcm));
                            decoder.decode(Some(frame), false)
                        }
                        Err(err) => Err(err),
                    }
                } else {
                    decoder.decode(Some(frame), false)
                }
            }
        };
        match result {
            Ok(pcm) => play.push(&crate::link::int16_to_float(&pcm)),
            Err(err) => {
                shared.fail(format!("decode: {err}"));
                continue;
            }
        }
    }
    shared.rx_audio_packets.fetch_add(1, Ordering::SeqCst);
    if last {
        *shared.last_seq.lock().unwrap() = None;
    }

    // Bound the jitter buffer: keep at most ~2.5 packets.
    let max_samples = (mode.sample_rate as f64 * (mode.packet_ms() as f64 * 2.5 / 1000.0)) as usize;
    if play.len() > max_samples {
        let dropped = play.trim_head(max_samples);
        shared.underruns.fetch_add(1, Ordering::SeqCst);
        let ms = dropped as f64 / mode.sample_rate as f64 * 1000.0;
        shared.log(format!("jitter overflow, dropped {ms:.0} ms"));
    }
}

fn append_plc(mode: &crate::modes::ModeSpec, play: &mut PcmQueue, frames: usize) {
    // Codec2 has no useful PLC state on this path: muting is safer than repeating
    // a stale frame through the vocoder.
    let silence = vec![0.0f32; mode.frame_samples()];
    for _ in 0..frames {
        play.push(&silence);
    }
}

/// The playback worker: drain the jitter buffer at the audio clock.
pub(crate) fn play(
    shared: Arc<Shared>,
    audio: Arc<dyn AudioBackend>,
    recorder: Arc<Mutex<Option<WavRecorder>>>,
) {
    let mut next_t = Instant::now();
    while !shared.stop.load(Ordering::SeqCst) {
        let pcm_mode = next_block(&shared);
        let processed = shared.processor.lock().unwrap().postprocess(&pcm_mode);
        let pcm48 = {
            let mut resampler = shared.rx_resampler.lock().unwrap();
            resampler.process_fixed(&processed, DEVICE_BLOCK_SAMPLES)
        };
        let pcm16 = float_to_int16(&pcm48);
        audio.write_playback(&pcm16);
        if let Some(recorder) = recorder.lock().unwrap().as_mut() {
            recorder.write(&pcm16);
        }

        next_t += Duration::from_millis(u64::from(PLAYBACK_BLOCK_MS));
        let now = Instant::now();
        if next_t > now {
            std::thread::sleep(next_t - now);
        } else {
            next_t = now;
        }
    }
}

/// One playback block, resampled to the mode's rate.
fn next_block(shared: &Shared) -> Vec<f32> {
    let mode = shared.mode.lock().unwrap().clone();
    let block = (mode.sample_rate as usize * PLAYBACK_BLOCK_MS as usize) / 1000;
    // Playback starts only once there is a whole packet plus a margin: with the
    // packet alone the buffer hits zero exactly as the next packet arrives, and
    // any jitter at all is an audible gap.
    let start_at = (mode.sample_rate as f64 * (mode.packet_ms() + PLAYBACK_START_MARGIN_MS) as f64
        / 1000.0) as usize;
    let mut play = shared.play.lock().unwrap();
    let now = Instant::now();

    if !shared.play_started.load(Ordering::SeqCst) && play.len() >= start_at {
        shared.play_started.store(true, Ordering::SeqCst);
        *shared.play_start_at.lock().unwrap() = None;
    }
    if !shared.play_started.load(Ordering::SeqCst) {
        *shared.empty_since.lock().unwrap() = Some(now);
        return vec![0.0; block];
    }

    let was_empty = play.is_empty();
    let (pcm, missing) = play.pop(block);
    if missing > 0 {
        // An underrun is a gap *inside* a transmission. Once the sender has
        // stopped, the buffer emptying is the end of the message, not a fault,
        // and counting every trailing block would drown the real number.
        let recent = shared
            .last_rx_time
            .lock()
            .unwrap()
            .map(|at| now.duration_since(at) < PLAYBACK_EMPTY_RESET)
            .unwrap_or(false);
        if !was_empty || recent {
            shared.underruns.fetch_add(1, Ordering::SeqCst);
        }
    }
    if play.is_empty() {
        let mut empty = shared.empty_since.lock().unwrap();
        match *empty {
            None => *empty = Some(now),
            Some(since) if now.duration_since(since) > PLAYBACK_EMPTY_RESET => {
                shared.play_started.store(false, Ordering::SeqCst);
                *shared.play_start_at.lock().unwrap() = None;
                *empty = None;
            }
            Some(_) => {}
        }
    } else {
        *shared.empty_since.lock().unwrap() = None;
    }
    pcm
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketFormat;

    #[test]
    fn the_jitter_buffer_never_grows_past_its_bound() {
        let mut queue = PcmQueue::default();
        queue.push(&vec![0.5f32; 1000]);
        assert_eq!(queue.len(), 1000);
        let dropped = queue.trim_head(400);
        assert_eq!(dropped, 600);
        assert_eq!(queue.len(), 400);
        // The head is what survives: the newest samples.
        assert!(queue.pop(1).0[0] == 0.5);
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
    fn a_gap_of_one_packet_mutes_the_codec2_modes() {
        let mode = crate::modes::ModeSpec {
            index: 0,
            key: "test".into(),
            name: "Test".into(),
            description: String::new(),
            codec: Codec::Codec2,
            codec_mode: 0,
            sample_rate: 8000,
            frame_ms: 20,
            frames_per_packet: 16,
            bitrate_bps: 3200,
            codec_frame_bytes: 8,
            packing: crate::packet::Packing::Fixed {
                codec_frame_bytes: 8,
            },
            radio: crate::radio_config::RadioSettings::resolve(
                &crate::config::RadioDefaults::default(),
                &Default::default(),
                "test",
            )
            .unwrap(),
        };
        let mut play = PcmQueue::default();
        append_plc(&mode, &mut play, 2);
        assert_eq!(play.len(), mode.frame_samples() * 2);
        assert!(play.pop(play.len()).0.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn a_packet_of_another_mode_counts_as_invalid() {
        let format = PacketFormat {
            mode_index: 1,
            frames_per_packet: 2,
            packing: crate::packet::Packing::Fixed {
                codec_frame_bytes: 4,
            },
        };
        let packet = format.encode(0, &[vec![0; 4]], false).unwrap();
        let other = PacketFormat {
            mode_index: 2,
            ..format
        };
        assert!(other.decode(&packet).is_err());
    }
}
