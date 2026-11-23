use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{rx, tx, DeviceFrame, Link, LinkError};

impl Link {
    /// Apply the mode, arm reception, start the audio backend and the threads.
    pub fn start(&self) -> Result<(), LinkError> {
        let mode = self.shared.mode.lock().unwrap().clone();
        self.radio
            .set_config(mode.radio_config(Some(self.frequency_hz()), Some(self.power_dbm())))?;
        self.radio.set_stats_period(250)?;
        if let Some(recorder) = self.recorder.lock().unwrap().as_mut() {
            recorder.start();
        }
        self.audio.start()?;

        self.shared.stop.store(false, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);

        let weak = Arc::downgrade(&self.shared);
        self.radio.set_event_sink(Some(Arc::new(move |event| {
            let Some(shared) = weak.upgrade() else { return };
            rx::on_radio_event(&shared, event);
        })));

        let mut threads = self.threads.lock().unwrap();
        threads.push(spawn("ptt-tx", {
            let shared = Arc::clone(&self.shared);
            let radio = Arc::clone(&self.radio);
            let audio = Arc::clone(&self.audio);
            let capture_enabled = self.capture_enabled;
            move || tx::run(shared, radio, audio, DeviceFrame::new(capture_enabled))
        }));
        threads.push(spawn("ptt-rx", {
            let shared = Arc::clone(&self.shared);
            move || rx::run(shared)
        }));
        threads.push(spawn("ptt-play", {
            let shared = Arc::clone(&self.shared);
            let audio = Arc::clone(&self.audio);
            let recorder = Arc::clone(&self.recorder);
            move || rx::play(shared, audio, recorder)
        }));
        drop(threads);

        self.shared.log("link started");
        Ok(())
    }

    /// Release PTT, let the tail leave the radio, close everything.
    pub fn stop(&self) {
        self.set_ptt(false);
        // Wait for the release to drain before tearing the port down, or the last
        // packet never leaves.
        let deadline = Instant::now() + Duration::from_millis(1500);
        while self.draining() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.radio.tx_abort();

        self.shared.stop.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        {
            let mut threads = self.threads.lock().unwrap();
            for handle in threads.drain(..) {
                let _ = handle.join();
            }
        }
        self.radio.set_event_sink(None);
        if let Some(recorder) = self.recorder.lock().unwrap().as_mut() {
            recorder.close();
        }
        self.audio.stop();
    }

    pub(crate) fn wait_tx_idle(&self, limit: Duration) {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            let (state, depth) = {
                let stats = self.shared.fw_stats.lock().unwrap();
                (stats.state, stats.tx_queue_depth)
            };
            if !self.draining() && state != 2 && depth == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(body)
        .expect("spawn audio thread")
}
