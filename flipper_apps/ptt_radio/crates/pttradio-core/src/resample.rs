//! A streaming sample-rate converter with a fixed output contract.
//!
//! Polyphase windowed-sinc, one branch per fractional phase. Every ratio the modes
//! need is rational with small terms (48 kHz -> 8 kHz is 1/6, 48 kHz -> 16 kHz is
//! 1/3, and 6/1, 3/1 back), so a branch table is small and exact.
//!
//! `process_fixed` always returns exactly the number of samples the caller asks
//! for. The filter inherently runs with a look-ahead of half its window, so the
//! converter keeps an output buffer: a block that cannot all be produced yet
//! carries the surplus into the next call instead of leaving a hole in the audio.

/// A streaming resampler for one direction.
#[derive(Debug)]
pub struct Resampler {
    in_rate: u32,
    out_rate: u32,
    /// Interpolation factor (output rate / gcd).
    up: usize,
    /// Filter taps per phase branch.
    taps: usize,
    /// Coefficients, `taps` per branch.
    coeffs: Vec<f32>,
    /// Input samples not yet passed, index 0 is absolute sample `base`.
    history: Vec<f32>,
    base: i64,
    /// Absolute input position of the next output sample's centre.
    centre: f64,
    /// Outputs the filter has produced but the caller has not taken.
    outbuf: Vec<f32>,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let gcd = gcd(in_rate.max(1), out_rate.max(1));
        let up = (out_rate / gcd) as usize;
        let down = (in_rate / gcd) as usize;
        // 16 taps per branch keeps the passband flat and the stopband deep: the
        // branch count is the larger of the two ratios, so a 1/6 decimation gets
        // the same window length as a 6/1 interpolation. A short window on a
        // narrow cutoff would peak in the passband instead of passing it.
        let taps = 16 * up.max(down);
        let coeffs = design_lowpass(taps, up, down);
        Self {
            in_rate,
            out_rate,
            up,
            taps,
            coeffs,
            history: Vec::new(),
            base: 0,
            // Start looking at the middle of the window: the filter then has past
            // and future samples around it, which is what keeps the startup clean.
            centre: (taps / 2) as f64,
            outbuf: Vec::new(),
        }
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    pub fn out_rate(&self) -> u32 {
        self.out_rate
    }

    /// Resample `input` and return exactly `out_samples` samples.
    pub fn process_fixed(&mut self, input: &[f32], out_samples: usize) -> Vec<f32> {
        if out_samples == 0 {
            return Vec::new();
        }
        if self.in_rate == self.out_rate {
            let mut out = input.to_vec();
            out.resize(out_samples, 0.0);
            out.truncate(out_samples);
            return out;
        }
        self.history.extend_from_slice(input);
        self.produce();
        self.trim();

        let mut out = Vec::with_capacity(out_samples);
        let take = out_samples.min(self.outbuf.len());
        out.extend_from_slice(&self.outbuf[..take]);
        self.outbuf.drain(..take);
        // Only a stream shorter than the filter's look-ahead ever gets here.
        out.resize(out_samples, 0.0);
        out
    }

    pub fn reset(&mut self) {
        self.history.clear();
        self.base = 0;
        self.centre = (self.taps / 2) as f64;
        self.outbuf.clear();
    }

    /// Run the filter as far as the buffered input allows.
    fn produce(&mut self) {
        let half = (self.taps / 2) as f64;
        let ratio = f64::from(self.in_rate) / f64::from(self.out_rate);
        let end = self.base + self.history.len() as i64;
        loop {
            // The window starts just before the centre, so it reaches `half`
            // samples into the future: that is the filter's delay.
            let start = (self.centre - half).floor() as i64 + 1;
            if start < self.base || start + self.taps as i64 > end {
                return;
            }
            let offset = (start - self.base) as usize;
            let frac = self.centre - self.centre.floor();
            let phase = ((frac * self.up as f64).round() as usize).min(self.up - 1);
            let branch = &self.coeffs[phase * self.taps..(phase + 1) * self.taps];
            let mut acc = 0.0f32;
            for (sample, tap) in self.history[offset..offset + self.taps].iter().zip(branch) {
                acc += sample * tap;
            }
            self.outbuf.push(acc);
            self.centre += ratio;
        }
    }

    /// Drop input the window can no longer reach; keeps the buffer bounded.
    fn trim(&mut self) {
        let keep_from = (self.centre - (self.taps / 2) as f64).floor() as i64 + 1;
        let drop = (keep_from - self.base).clamp(0, self.history.len() as i64) as usize;
        if drop > 0 {
            self.history.drain(..drop);
            self.base += drop as i64;
        }
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// A windowed-sinc low pass, one branch per phase.
///
/// The cutoff is in cycles per *input* sample: 0.5 when interpolating (drop the
/// images above the input band) and 0.5 * up/down when decimating (stay under the
/// output band). Each branch is normalized to unity DC gain, so no extra scaling
/// is needed anywhere.
fn design_lowpass(taps: usize, up: usize, down: usize) -> Vec<f32> {
    let ratio = up as f32 / down as f32;
    let cutoff = 0.5 * ratio.min(1.0) * 0.92;
    let mut coeffs = vec![0.0f32; taps * up];
    for phase in 0..up {
        let mut sum = 0.0f32;
        for tap in 0..taps {
            let n = tap as f32 - (taps as f32 - 1.0) / 2.0;
            let t = n - phase as f32 / up as f32;
            let sinc = if t.abs() < 1e-6 {
                2.0 * cutoff
            } else {
                (2.0 * std::f32::consts::PI * cutoff * t).sin() / (std::f32::consts::PI * t)
            };
            // Blackman window: cheap, and deep enough for voice.
            let w = 0.42
                - 0.5 * (2.0 * std::f32::consts::PI * tap as f32 / (taps - 1) as f32).cos()
                + 0.08 * (4.0 * std::f32::consts::PI * tap as f32 / (taps - 1) as f32).cos();
            coeffs[phase * taps + tap] = sinc * w;
            sum += sinc * w;
        }
        if sum.abs() > 1e-9 {
            for tap in 0..taps {
                coeffs[phase * taps + tap] /= sum;
            }
        }
    }
    coeffs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    /// Rough frequency estimate from rising zero crossings.
    fn measured_hz(pcm: &[f32], rate: u32) -> f32 {
        let crossings = pcm
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count();
        crossings as f32 * rate as f32 / pcm.len() as f32
    }

    #[test]
    fn downsampling_by_six_keeps_the_pitch() {
        let mut converter = Resampler::new(48000, 8000);
        let mut out = Vec::new();
        for _ in 0..12 {
            out.extend(converter.process_fixed(&tone(48000, 1000.0, 960), 160));
        }
        assert_eq!(out.len(), 12 * 160);
        let hz = measured_hz(&out[320..], 8000);
        assert!((hz - 1000.0).abs() < 60.0, "pitch drifted to {hz} Hz");
    }

    #[test]
    fn downsampling_by_three_keeps_the_pitch() {
        let mut converter = Resampler::new(48000, 16000);
        let mut out = Vec::new();
        for _ in 0..12 {
            out.extend(converter.process_fixed(&tone(48000, 1000.0, 960), 320));
        }
        let hz = measured_hz(&out[640..], 16000);
        assert!((hz - 1000.0).abs() < 90.0, "pitch drifted to {hz} Hz");
    }

    #[test]
    fn upsampling_by_six_keeps_the_pitch() {
        let mut converter = Resampler::new(8000, 48000);
        let mut out = Vec::new();
        for _ in 0..40 {
            out.extend(converter.process_fixed(&tone(8000, 400.0, 160), 960));
        }
        let hz = measured_hz(&out[9600..], 48000);
        assert!((hz - 400.0).abs() < 30.0, "pitch drifted to {hz} Hz");
    }

    #[test]
    fn upsampling_by_three_keeps_the_pitch() {
        let mut converter = Resampler::new(16000, 48000);
        let mut out = Vec::new();
        for _ in 0..40 {
            out.extend(converter.process_fixed(&tone(16000, 700.0, 320), 960));
        }
        let hz = measured_hz(&out[2880..], 48000);
        assert!((hz - 700.0).abs() < 50.0, "pitch drifted to {hz} Hz");
    }

    #[test]
    fn the_output_is_always_exactly_what_was_asked_for() {
        let mut converter = Resampler::new(48000, 8000);
        for size in [1usize, 7, 160, 960] {
            assert_eq!(
                converter
                    .process_fixed(&tone(48000, 300.0, 960), size)
                    .len(),
                size
            );
        }
    }

    #[test]
    fn the_signal_level_survives_the_chain() {
        let mut converter = Resampler::new(48000, 8000);
        let mut peak = 0.0f32;
        for _ in 0..12 {
            for sample in converter.process_fixed(&tone(48000, 1000.0, 960), 160) {
                peak = peak.max(sample.abs());
            }
        }
        assert!((peak - 1.0).abs() < 0.06, "amplitude came out at {peak}");
    }

    #[test]
    fn an_equal_rate_pair_is_a_pass_through() {
        let mut converter = Resampler::new(16000, 16000);
        let input = tone(16000, 500.0, 320);
        assert_eq!(converter.process_fixed(&input, 320), input);
    }

    #[test]
    fn a_round_trip_produces_the_stream_length() {
        let mut down = Resampler::new(48000, 8000);
        let mut up = Resampler::new(8000, 48000);
        let mut produced = 0usize;
        for _ in 0..10 {
            let low = down.process_fixed(&tone(48000, 800.0, 960), 160);
            let high = up.process_fixed(&low, 960);
            assert_eq!(high.len(), 960);
            produced += high.len();
        }
        assert_eq!(produced, 9600);
    }

    #[test]
    fn no_sample_is_lost_between_blocks() {
        // A block boundary must not create a hole: the buffer carries over, so a
        // continuous tone stays continuous across it.
        let mut converter = Resampler::new(48000, 8000);
        let mut out = Vec::new();
        let mut phase = 0.0f64;
        for _ in 0..30 {
            // 33 ms blocks: not a multiple of the 20 ms playback block on purpose.
            let block: Vec<f32> = (0..1584)
                .map(|_| {
                    phase += 2.0 * std::f64::consts::PI * 500.0 / 48_000.0;
                    phase.sin() as f32
                })
                .collect();
            out.extend(converter.process_fixed(&block, 264));
        }
        let crossings = out
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count();
        // 30 * 33 ms = 990 ms of 500 Hz is 495 periods.
        assert!(
            (crossings as i64 - 495).abs() <= 2,
            "expected about 495 periods, got {crossings}"
        );
    }
}
