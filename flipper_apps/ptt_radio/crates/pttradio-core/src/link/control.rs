use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::audio::AudioError;
use crate::dsp::AudioProcessor;
use crate::modes::ModeSpec;
use crate::resample::Resampler;

use super::{Codecs, Link, LinkError, DEVICE_RATE};

impl Link {
    // ------------------------------------------------------------------ control

    /// Hold or release the key.
    pub fn set_ptt(&self, on: bool) {
        let shared = &self.shared;
        if on {
            if shared.ptt_active.load(Ordering::SeqCst) {
                return;
            }
            self.audio.flush_capture();
            shared.tx_pcm.lock().unwrap().clear();
            shared.tx_seq.store(0, Ordering::SeqCst);
            shared.ptt_want.store(true, Ordering::SeqCst);
            shared.ptt_active.store(true, Ordering::SeqCst);
            shared.draining.store(false, Ordering::SeqCst);
            shared.log("PTT on");
        } else {
            if !shared.ptt_active.load(Ordering::SeqCst) {
                shared.ptt_want.store(false, Ordering::SeqCst);
                return;
            }
            shared.ptt_want.store(false, Ordering::SeqCst);
            shared.log("PTT release, draining");
        }
    }

    pub fn toggle_ptt(&self) -> bool {
        let on = !self.ptt();
        self.set_ptt(on);
        on
    }

    pub fn ptt(&self) -> bool {
        self.shared.ptt_want.load(Ordering::SeqCst)
    }

    pub fn draining(&self) -> bool {
        self.shared.draining.load(Ordering::SeqCst)
            || (self.shared.ptt_active.load(Ordering::SeqCst)
                && !self.shared.ptt_want.load(Ordering::SeqCst))
    }

    /// Drop everything queued and stop transmitting now.
    pub fn abort(&self) {
        let _ = self.radio.tx_abort();
        self.shared.ptt_active.store(false, Ordering::SeqCst);
        self.shared.ptt_want.store(false, Ordering::SeqCst);
        self.shared.draining.store(false, Ordering::SeqCst);
        self.shared.tx_pcm.lock().unwrap().clear();
        self.shared.log("PTT aborted");
    }

    /// Switch mode: reconfigure the device and rebuild the codecs.
    pub fn set_mode(&self, mode: ModeSpec) -> Result<(), LinkError> {
        self.set_ptt(false);
        self.wait_tx_idle(Duration::from_secs(4));
        // set_config re-arms reception as well.
        self.radio
            .set_config(mode.radio_config(Some(self.frequency_hz()), Some(self.power_dbm())))?;
        let codecs = Codecs::build(&mode)?;
        *self.shared.codecs.lock().unwrap() = codecs;
        *self.shared.tx_resampler.lock().unwrap() = Resampler::new(DEVICE_RATE, mode.sample_rate);
        *self.shared.rx_resampler.lock().unwrap() = Resampler::new(mode.sample_rate, DEVICE_RATE);
        let dsp = self.dsp_enabled.load(Ordering::SeqCst);
        *self.shared.processor.lock().unwrap() = AudioProcessor::new(mode.sample_rate, dsp, dsp);
        self.shared.tx_pcm.lock().unwrap().clear();
        self.shared.play.lock().unwrap().clear();
        self.shared.play_started.store(false, Ordering::SeqCst);
        let name = mode.name.clone();
        *self.shared.mode.lock().unwrap() = mode;
        self.shared.log(format!("mode -> {name}"));
        Ok(())
    }

    pub fn set_frequency(&self, hz: u32) -> Result<(), LinkError> {
        self.set_ptt(false);
        self.wait_tx_idle(Duration::from_secs(4));
        let mode = self.shared.mode.lock().unwrap().clone();
        self.radio
            .set_config(mode.radio_config(Some(hz), Some(self.power_dbm())))?;
        self.frequency_hz.store(hz, Ordering::SeqCst);
        self.shared
            .log(format!("frequency {:.4} MHz", hz as f64 / 1e6));
        Ok(())
    }

    pub fn set_power(&self, dbm: i32) -> Result<(), LinkError> {
        self.set_ptt(false);
        self.wait_tx_idle(Duration::from_secs(4));
        let mode = self.shared.mode.lock().unwrap().clone();
        self.radio
            .set_config(mode.radio_config(Some(self.frequency_hz()), Some(dbm)))?;
        self.power_dbm.store(dbm.max(0) as u32, Ordering::SeqCst);
        self.shared.log(format!("power {dbm} dBm"));
        Ok(())
    }

    /// The playback volume, 0..=100. Applied to the samples on their way to the
    /// device, because a handheld's speaker has no mixer to reach for.
    pub fn set_volume(&self, percent: u8) -> u8 {
        let volume = percent.min(100);
        self.shared.processor.lock().unwrap().set_volume(volume);
        *self.shared.volume.lock().unwrap() = volume;
        self.shared.log(format!("volume {volume}%"));
        volume
    }

    pub fn volume(&self) -> u8 {
        *self.shared.volume.lock().unwrap()
    }

    pub fn set_dsp(&self, enabled: bool) -> bool {
        self.dsp_enabled.store(enabled, Ordering::SeqCst);
        let mode = self.shared.mode.lock().unwrap().clone();
        *self.shared.processor.lock().unwrap() =
            AudioProcessor::new(mode.sample_rate, enabled, enabled);
        self.shared.log(if enabled { "DSP on" } else { "DSP off" });
        enabled
    }

    pub fn toggle_dsp(&self) -> bool {
        let next = !self.dsp_enabled.load(Ordering::SeqCst);
        self.set_dsp(next)
    }

    pub fn reset_stats(&self) {
        let _ = self.radio.reset_stats();
        let shared = &self.shared;
        shared.tx_audio_packets.store(0, Ordering::SeqCst);
        *shared.tx_bytes.lock().unwrap() = 0;
        shared.rx_audio_packets.store(0, Ordering::SeqCst);
        shared.rx_raw_packets.store(0, Ordering::SeqCst);
        shared.rx_invalid_packets.store(0, Ordering::SeqCst);
        shared.rx_lost.store(0, Ordering::SeqCst);
        shared.underruns.store(0, Ordering::SeqCst);
        *shared.last_error.lock().unwrap() = String::new();
        shared.log("statistics reset");
    }

    /// The devices the link is running on.
    pub fn audio_devices(&self) -> (String, String) {
        (self.audio.device_in(), self.audio.device_out())
    }

    /// Point the running link at another source or sink.
    ///
    /// The backend behind the wrapper is rebuilt and restarted, so a swap costs the
    /// 20 ms block in flight and nothing else: the radio, the mode and the queue are
    /// untouched.
    pub fn set_audio_devices(
        &self,
        input: Option<&str>,
        output: Option<&str>,
    ) -> Result<(String, String), AudioError> {
        let devices = self.devices.set_devices(input, output)?;
        self.shared
            .log(format!("audio {} -> {}", devices.0, devices.1));
        Ok(devices)
    }

    pub fn mode(&self) -> ModeSpec {
        self.shared.mode.lock().unwrap().clone()
    }

    pub fn frequency_hz(&self) -> u32 {
        self.frequency_hz.load(Ordering::SeqCst)
    }

    pub fn power_dbm(&self) -> i32 {
        self.power_dbm.load(Ordering::SeqCst) as i32
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.shared.logs.lock().unwrap().clone()
    }
}
