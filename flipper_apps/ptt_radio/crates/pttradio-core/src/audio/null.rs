use std::sync::Arc;
use std::time::Duration;

use super::{AudioBackend, AudioError, AudioState, Levels, BLOCK_MS, BLOCK_SAMPLES, DEVICE_RATE};

/// A backend with no hardware: a tone as the microphone, playback discarded.
///
/// Used by `--audio null`, by the tests, and by a host with no sound server that
/// still wants to exercise the whole stack.
pub struct NullBackend {
    tone_hz: f32,
    capture: bool,
    state: Arc<AudioState>,
}

impl NullBackend {
    pub fn new(tone_hz: f32) -> Self {
        Self {
            tone_hz,
            capture: true,
            state: Arc::new(AudioState::default()),
        }
    }

    /// A backend that produces nothing, for a test that feeds capture by hand.
    pub fn silent() -> Self {
        Self {
            tone_hz: 0.0,
            capture: false,
            state: Arc::new(AudioState::default()),
        }
    }

    /// Push a block as if it came from a microphone.
    pub fn feed(&self, pcm: Vec<i16>) {
        self.state.push_capture(pcm);
    }
}

impl AudioBackend for NullBackend {
    fn start(&self) -> Result<(), AudioError> {
        self.state.begin();
        let state = Arc::clone(&self.state);
        let tone = self.tone_hz;
        std::thread::Builder::new()
            .name("audio-null".into())
            .spawn(move || {
                let mut phase = 0.0f32;
                let step = 2.0 * std::f32::consts::PI * tone / DEVICE_RATE as f32;
                while !state.stopping() {
                    let block: Vec<i16> = (0..BLOCK_SAMPLES)
                        .map(|_| {
                            phase += step;
                            if phase > std::f32::consts::TAU {
                                phase -= std::f32::consts::TAU;
                            }
                            ((phase.sin() * 0.2) * 32767.0) as i16
                        })
                        .collect();
                    state.push_capture(block);
                    std::thread::sleep(Duration::from_millis(u64::from(BLOCK_MS)));
                }
            })
            .ok();
        Ok(())
    }

    fn stop(&self) {
        self.state.halt();
    }

    fn read_capture(&self, timeout: Duration) -> Option<Vec<i16>> {
        if !self.capture {
            // A host with no microphone must look exactly like one: the link then
            // encodes silence while PTT is held.
            std::thread::sleep(timeout.min(Duration::from_millis(30)));
            return None;
        }
        self.state.take_capture(timeout)
    }

    fn flush_capture(&self) {
        self.state.clear_queue();
    }

    fn write_playback(&self, pcm: &[i16]) {
        self.state.set_playback_levels(pcm);
    }

    fn levels(&self) -> Levels {
        self.state.levels()
    }

    fn device_in(&self) -> String {
        if self.capture {
            "none (test tone)".to_owned()
        } else {
            "none (no capture)".to_owned()
        }
    }

    fn device_out(&self) -> String {
        "none".to_owned()
    }

    fn capture_enabled(&self) -> bool {
        self.capture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_backend_reports_what_it_can_do() {
        assert!(NullBackend::new(440.0).capture_enabled());
        assert!(!NullBackend::silent().capture_enabled());
    }
}
