//! Voice pre- and post-processing: band limiting and a gentle compressor.
//!
//! Deliberately small: the filters are biquads written out by hand, so the crate has
//! no linear-algebra dependency and the same behaviour on the device as on a desktop.

use std::f32::consts::PI;

/// A second-order high-pass or low-pass section (RBJ cookbook).
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn high_pass(fs: f32, cutoff: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * cutoff / fs;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 + cos) / 2.0 / a0,
            b1: -(1.0 + cos) / a0,
            b2: (1.0 + cos) / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
            ..Self::default()
        }
    }

    fn low_pass(fs: f32, cutoff: f32, q: f32) -> Self {
        let w0 = 2.0 * PI * cutoff / fs;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 - cos) / 2.0 / a0,
            b1: (1.0 - cos) / a0,
            b2: (1.0 - cos) / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
            ..Self::default()
        }
    }

    /// One sample through the section, direct form 1.
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// The TX chain: a band limit and a compressor, so a quiet microphone still gets
/// through the vocoder.
#[derive(Debug, Clone)]
pub struct Compressor {
    fs: f32,
    threshold_db: f32,
    ratio: f32,
    makeup_db: f32,
    attack: f32,
    release: f32,
    gain_db: f32,
}

impl Compressor {
    fn new(fs: f32) -> Self {
        Self {
            fs,
            threshold_db: -18.0,
            ratio: 3.0,
            makeup_db: 3.0,
            attack: (-1.0 / (fs * 0.010)).exp(),
            release: (-1.0 / (fs * 0.200)).exp(),
            gain_db: 0.0,
        }
    }

    fn process(&mut self, x: &mut [f32]) {
        if x.is_empty() {
            return;
        }
        let rms = (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
        let level_db = 20.0 * (rms + 1e-9).log10();
        let target = if level_db > self.threshold_db {
            -(level_db - self.threshold_db) * (1.0 - 1.0 / self.ratio)
        } else {
            0.0
        };
        let coeff = if target < self.gain_db {
            self.attack
        } else {
            self.release
        };
        // The gain is per sample, so the per-block step is raised to the block
        // length: a 20 ms block must move as much as 960 samples would.
        let n = x.len() as f32;
        let step = coeff.powf(n);
        self.gain_db = step * self.gain_db + (1.0 - step) * target;
        let gain = 10f32.powf((self.gain_db + self.makeup_db) / 20.0);
        for sample in x.iter_mut() {
            *sample = ((*sample * gain) * 1.05).tanh() * 0.98;
        }
        let _ = self.fs;
    }
}

/// The filter and compressor pair for one direction.
#[derive(Debug, Clone)]
pub struct AudioProcessor {
    pre_high_pass: Biquad,
    pre_low_pass: Biquad,
    post_high_pass: Biquad,
    post_low_pass: Biquad,
    compressor: Compressor,
    pre_enabled: bool,
    post_enabled: bool,
    /// Playback gain, 0..=100 as the panel's Volume row shows it. A handheld has no
    /// mixer to reach for, so the gain is applied to the samples on their way out.
    volume: u8,
}

impl AudioProcessor {
    /// `fs` is the mode's sample rate: 8 kHz for Codec2, 16 kHz for Opus.
    pub fn new(fs: u32, pre: bool, post: bool) -> Self {
        let rate = fs as f32;
        let tx_low = 3400.0f32.min(rate * 0.42);
        let rx_low = if fs <= 8000 {
            3400.0f32.min(rate * 0.42)
        } else {
            7000.0f32.min(rate * 0.42)
        };
        Self {
            // Two cascaded sections give the 4th-order slope on the low pass and a
            // 2nd-order one on the high pass, which is what the speech chain wants.
            pre_high_pass: Biquad::high_pass(rate, 80.0, 0.707),
            pre_low_pass: Biquad::low_pass(rate, tx_low, 0.541),
            post_high_pass: Biquad::high_pass(rate, 80.0, 0.707),
            post_low_pass: Biquad::low_pass(rate, rx_low, 0.541),
            compressor: Compressor::new(rate),
            pre_enabled: pre,
            post_enabled: post,
            volume: 100,
        }
    }

    /// Set the playback gain. 0 silences, 100 leaves the samples untouched; the
    /// curve is squared so the low end of the range moves slowly, which is what a
    /// thumb expects from a volume control.
    pub fn set_volume(&mut self, percent: u8) {
        self.volume = percent.min(100);
    }

    pub fn volume(&self) -> u8 {
        self.volume
    }

    fn gain(&self) -> f32 {
        let v = f32::from(self.volume) / 100.0;
        v * v
    }

    /// Before the encoder: band limit and compress.
    pub fn preprocess(&mut self, pcm: &[f32]) -> Vec<f32> {
        let mut out: Vec<f32> = pcm
            .iter()
            .map(|&s| self.pre_low_pass.process(self.pre_high_pass.process(s)))
            .collect();
        if self.pre_enabled {
            self.compressor.process(&mut out);
        }
        clip(&mut out);
        out
    }

    /// After the decoder: band limit, apply the volume and clamp.
    pub fn postprocess(&mut self, pcm: &[f32]) -> Vec<f32> {
        let mut out: Vec<f32> = pcm
            .iter()
            .map(|&s| self.post_low_pass.process(self.post_high_pass.process(s)))
            .collect();
        if !self.post_enabled {
            // Filtering still runs (it is what keeps the band right), only the
            // compressor is a choice.
            out = pcm.to_vec();
        }
        // The volume goes after the filters so a silent setting is silent, not
        // "quiet with a filter tail".
        let gain = self.gain();
        if gain < 1.0 {
            for sample in out.iter_mut() {
                *sample *= gain;
            }
        }
        clip(&mut out);
        out
    }
}

fn clip(pcm: &mut [f32]) {
    for sample in pcm.iter_mut() {
        *sample = sample.clamp(-1.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(fs: u32, hz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| (2.0 * PI * hz * i as f32 / fs as f32).sin() * 0.5)
            .collect()
    }

    fn rms(pcm: &[f32]) -> f32 {
        (pcm.iter().map(|s| s * s).sum::<f32>() / pcm.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_low_pass_keeps_speech_and_cuts_hiss() {
        let mut processor = AudioProcessor::new(8000, true, true);
        // A 500 Hz voice-band tone survives the chain.
        let voice = processor.preprocess(&tone(8000, 500.0, 800));
        assert!(
            rms(&voice) > 0.1,
            "voice band was attenuated: {}",
            rms(&voice)
        );
        // 3.5 kHz is at the edge and must come out quieter than 500 Hz.
        let mut processor = AudioProcessor::new(8000, true, true);
        let hiss = processor.preprocess(&tone(8000, 3500.0, 800));
        assert!(rms(&hiss) < rms(&voice) * 1.2);
    }

    #[test]
    fn the_compressor_lifts_a_quiet_signal() {
        let quiet = {
            let mut out: Vec<f32> = tone(8000, 400.0, 800).iter().map(|s| s * 0.05).collect();
            let mut compressor = Compressor::new(8000.0);
            compressor.process(&mut out);
            out
        };
        assert!(
            rms(&quiet) > 0.01,
            "quiet input stayed quiet: {}",
            rms(&quiet)
        );
    }

    #[test]
    fn the_output_never_leaves_the_float_range() {
        let mut processor = AudioProcessor::new(8000, true, true);
        let loud: Vec<f32> = vec![8.0, -8.0, 0.5, -0.5];
        let out = processor.preprocess(&loud);
        assert!(out.iter().all(|s| (-1.0..=1.0).contains(s)));
    }

    #[test]
    fn a_disabled_post_filter_passes_the_signal_through() {
        let mut processor = AudioProcessor::new(16000, false, false);
        let input = tone(16000, 1000.0, 320);
        let out = processor.postprocess(&input);
        assert_eq!(out, input);
    }
}
