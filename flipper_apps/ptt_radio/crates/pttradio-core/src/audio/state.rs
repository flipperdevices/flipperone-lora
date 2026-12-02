use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::Levels;

/// What every backend shares: the capture queue, the levels, the stop flag.
#[derive(Default)]
pub struct AudioState {
    queue: Mutex<std::collections::VecDeque<Vec<i16>>>,
    levels: Mutex<Levels>,
    stop: AtomicBool,
}

impl AudioState {
    /// Queue one captured block, dropping the oldest when the queue is full.
    pub fn push_capture(&self, block: Vec<i16>) {
        {
            let mut levels = self.levels.lock().unwrap();
            levels.capture_rms = block_rms(&block);
            levels.capture_peak = block_peak(&block);
        }
        let mut queue = self.queue.lock().unwrap();
        if queue.len() >= 100 {
            queue.pop_front();
        }
        queue.push_back(block);
    }

    pub fn set_playback_levels(&self, pcm: &[i16]) {
        let mut levels = self.levels.lock().unwrap();
        levels.playback_rms = block_rms(pcm);
        levels.playback_peak = block_peak(pcm);
    }

    pub fn levels(&self) -> Levels {
        *self.levels.lock().unwrap()
    }

    pub fn take_capture(&self, timeout: Duration) -> Option<Vec<i16>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(block) = self.queue.lock().unwrap().pop_front() {
                return Some(block);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn clear_queue(&self) {
        self.queue.lock().unwrap().clear();
    }

    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn begin(&self) {
        self.stop.store(false, Ordering::SeqCst);
    }

    pub fn halt(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

pub fn block_rms(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let sum: f64 = pcm
        .iter()
        .map(|&s| {
            let f = f64::from(s) / 32768.0;
            f * f
        })
        .sum();
    (sum / pcm.len() as f64).sqrt() as f32
}

pub fn block_peak(pcm: &[i16]) -> f32 {
    pcm.iter()
        .map(|s| i32::from(*s).unsigned_abs())
        .max()
        .map(|v| v as f32 / 32768.0)
        .unwrap_or(0.0)
}

pub fn pcm_bytes(pcm: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pcm.len() * 2);
    for sample in pcm {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_come_out_of_the_samples() {
        let block: Vec<i16> = vec![16384, -16384, 0, 16384, -16384];
        assert!((block_peak(&block) - 0.5).abs() < 1e-6);
        assert!(block_rms(&block) > 0.0);
    }

    #[test]
    fn an_empty_block_has_no_level() {
        assert_eq!(block_rms(&[]), 0.0);
        assert_eq!(block_peak(&[]), 0.0);
    }

    #[test]
    fn levels_map_onto_percentages() {
        let levels = Levels {
            capture_peak: 0.01,
            playback_peak: 1.7,
            ..Default::default()
        };
        // 0.01 is -40 dBFS: a third of a bar that spans 60 dB.
        assert_eq!(levels.capture_percent(), 33);
        assert_eq!(levels.playback_percent(), 100);
        // Silence is nothing on the scale, not the middle of it.
        assert_eq!(Levels::default().capture_percent(), 0);
    }
    #[test]
    fn pcm_bytes_are_little_endian() {
        assert_eq!(pcm_bytes(&[1i16, -1i16]), vec![1, 0, 0xFF, 0xFF]);
    }
}
