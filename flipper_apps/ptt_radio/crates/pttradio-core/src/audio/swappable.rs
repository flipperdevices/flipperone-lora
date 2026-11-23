use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{create, AudioBackend, AudioError, BackendKind, Levels};

/// A backend that can be pointed at another device while the link runs.
///
/// The TX, RX and playback threads each hold an `Arc` to one of these for as long as the
/// link lives, so swapping the device cannot mean swapping the `Arc`: the wrapper stays,
/// and the backend behind it changes. Every call takes the lock for the length of that
/// call only - a blocking capture read is 20 ms, which is also the block the playback
/// thread writes, so one waits for the other and neither stalls the link.
pub struct Swappable {
    inner: Mutex<Arc<dyn AudioBackend>>,
    /// Backend kind retained for device replacement.
    kind: BackendKind,
    capture: bool,
}

impl Swappable {
    pub fn new(kind: BackendKind, backend: Box<dyn AudioBackend>, capture: bool) -> Self {
        Self {
            inner: Mutex::new(Arc::from(backend)),
            kind,
            capture,
        }
    }

    fn current(&self) -> Arc<dyn AudioBackend> {
        Arc::clone(&self.inner.lock().unwrap())
    }

    /// Point capture at another source, or playback at another sink.
    ///
    /// The old backend is stopped and the new one started, so a device that was playing
    /// does not keep the speaker open. Nothing is changed when the backend cannot be
    /// rebuilt: the caller hears why and the link keeps running on the old device.
    pub fn set_devices(
        &self,
        input: Option<&str>,
        output: Option<&str>,
    ) -> Result<(String, String), AudioError> {
        let old = self.current();
        let input = input
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| old.device_in());
        let output = output
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| old.device_out());
        let fresh = create(self.kind, &input, &output, self.capture);
        fresh.start()?;
        old.stop();
        let mut slot = self.inner.lock().unwrap();
        *slot = Arc::from(fresh);
        Ok((input, output))
    }
}

impl AudioBackend for Swappable {
    fn start(&self) -> Result<(), AudioError> {
        self.current().start()
    }
    fn stop(&self) {
        self.current().stop();
    }
    fn read_capture(&self, timeout: Duration) -> Option<Vec<i16>> {
        // Clone under the lock, then release it before the blocking read. A swap may
        // yield one final block from the old device, but cannot stall the UI.
        self.current().read_capture(timeout)
    }
    fn flush_capture(&self) {
        self.current().flush_capture();
    }
    fn write_playback(&self, pcm: &[i16]) {
        self.current().write_playback(pcm);
    }
    fn levels(&self) -> Levels {
        self.current().levels()
    }
    fn device_in(&self) -> String {
        self.current().device_in()
    }
    fn device_out(&self) -> String {
        self.current().device_out()
    }
    fn capture_enabled(&self) -> bool {
        self.current().capture_enabled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A backend whose capture read parks for as long as the test wants.
    ///
    /// The point is not the audio: it is that `Swappable` must answer its other calls
    /// while this read is in flight. `read_capture` runs on the TX worker in a tight
    /// loop and blocks for a whole block, so anything it holds that the UI thread also
    /// needs turns a 20 ms block into a frozen interface.
    struct BlockingCapture {
        /// The read announces itself here, so the test knows it is parked.
        entered: std::sync::Arc<std::sync::Barrier>,
        /// Where the read waits. Bounded on purpose: the read gives up on its own, so a
        /// broken `Swappable` fails the deadline assertion instead of deadlocking.
        gate: std::sync::Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    }

    impl AudioBackend for BlockingCapture {
        fn start(&self) -> Result<(), AudioError> {
            Ok(())
        }
        fn stop(&self) {}
        fn read_capture(&self, _timeout: Duration) -> Option<Vec<i16>> {
            self.entered.wait();
            let (lock, cv) = &*self.gate;
            let open = lock.lock().unwrap();
            let _ = cv.wait_timeout(open, BLOCKED_FOR);
            None
        }
        fn flush_capture(&self) {}
        fn write_playback(&self, _pcm: &[i16]) {}
        fn levels(&self) -> Levels {
            Levels::default()
        }
        fn device_in(&self) -> String {
            "blocked-in".to_owned()
        }
        fn device_out(&self) -> String {
            "blocked-out".to_owned()
        }
        fn capture_enabled(&self) -> bool {
            true
        }
    }

    /// How long a capture read stays parked while the test runs its other calls.
    const BLOCKED_FOR: Duration = Duration::from_secs(2);
    #[test]
    fn a_capture_read_in_flight_does_not_hold_up_the_other_calls() {
        use std::sync::Barrier;
        use std::thread;
        use std::time::Instant;

        let entered = Arc::new(Barrier::new(2));
        let gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let swappable = Arc::new(Swappable::new(
            BackendKind::Null,
            Box::new(BlockingCapture {
                entered: Arc::clone(&entered),
                gate: Arc::clone(&gate),
            }),
            true,
        ));

        let reader = {
            let audio = Arc::clone(&swappable);
            thread::spawn(move || audio.read_capture(Duration::from_secs(30)))
        };

        // The read is now parked inside `read_capture` and stays there for `BLOCKED_FOR`.
        entered.wait();

        // Every other call has to answer while that read is parked. If any of them took
        // the same lock the read holds, this would wait out the read and trip the
        // deadline below.
        let started = Instant::now();
        let (input, output) = (swappable.device_in(), swappable.device_out());
        swappable.levels();
        assert_eq!(input, "blocked-in");
        assert_eq!(output, "blocked-out");
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "the calls waited {:?} on a read that is still in flight",
            started.elapsed()
        );

        reader.join().expect("the reader thread");
    }
}
