//! The app's own state: opening the radio, the snapshot tick, and the level history.

use std::sync::atomic::Ordering;

use crate::model::{HISTORY, RX_HOLD};
use crate::settings::Settings;
use crate::*;

impl RadioApp {
    /// Open the radio and start the link; a failure becomes the page's dialog.
    pub fn new() -> Self {
        let (session, failure) = match Session::open() {
            Ok(session) => (Some(session), String::new()),
            Err(err) => {
                let text = format!("{err:#}");
                log(&format!("open failed: {text}"));
                (None, text)
            }
        };
        Self::with_session(session, failure)
    }

    /// An app with no radio behind it, for the tests and for the "no radio" page: the page
    /// is built from a snapshot, and a snapshot is all it needs.
    #[cfg(test)]
    pub fn headless(stats: LinkStats, failure: &str) -> Self {
        Self {
            stats,
            ..Self::with_session(None, failure.to_owned())
        }
    }

    fn with_session(session: Option<Session>, failure: String) -> Self {
        let settings_path = Settings::path();
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        let mut stats = session.as_ref().map(Session::stats).unwrap_or_default();
        // A page with no radio still starts on the settings the last run left: the rows are
        // drawn from a snapshot, and a frequency that snaps back to the image's default
        // every time the radio is missing would make the remembered value look wrong.
        if let Some(hz) = settings.frequency_hz {
            if !stats.connected {
                stats.frequency_hz = hz;
            }
        }
        if let Some(dbm) = settings.power_dbm {
            if !stats.connected {
                stats.power_dbm = dbm;
            }
        }
        if let Some(volume) = settings.volume {
            stats.volume = volume;
        }
        // The snapshot carries what the link was built with, and the link is now built from
        // this same file - so this is a fallback for the page with no radio behind it, not an
        // override. Without the guard a live link would win and the saved DSP state would be
        // shown as lost even though the link really is running with it.
        if let Some(enabled) = settings.dsp_enabled {
            if !stats.connected {
                stats.dsp_enabled = enabled;
            }
        }
        // The session reports the devices the link is running on, and the link was built
        // from this file - so the two agree by construction. A page with no radio has no
        // session to ask, and falls back to the file so its two rows name the saved devices.
        let (audio_in, audio_out) =
            session
                .as_ref()
                .map(Session::audio_devices)
                .unwrap_or_else(|| {
                    (
                        settings
                            .audio_in
                            .clone()
                            .unwrap_or_else(|| "default".to_owned()),
                        settings
                            .audio_out
                            .clone()
                            .unwrap_or_else(|| "default".to_owned()),
                    )
                });
        let table = session
            .as_ref()
            .map(|session| session.table().clone())
            .unwrap_or_else(load_table);
        // The device's own transmit window; the chip's when nothing answered.
        let limits = session.as_ref().map(Session::limits).unwrap_or_default();
        Self {
            session,
            table,
            failure,
            limits,
            screen: Screen::Main,
            stats,
            note: String::new(),
            note_failed: false,
            ptt: Arc::new(AtomicBool::new(false)),
            selected: 0,
            picking: None,
            keyed_at: None,
            audio_in,
            audio_out,
            level_history: VecDeque::with_capacity(HISTORY),
            rx_seen: 0,
            last_rx: None,
            #[cfg(test)]
            pretend_alive: false,
            wanted_frequency: None,
            wanted_power: None,
            settings,
            settings_path,
        }
    }

    /// Whether a radio is behind the page at all.
    ///
    /// A test can say yes without a radio: the pages that show a live link - the block's
    /// level line and graph - are otherwise unreachable, because a headless app has no
    /// session and the branch they live in never runs.
    pub fn session_alive(&self) -> bool {
        #[cfg(test)]
        if self.pretend_alive {
            return true;
        }
        self.session.is_some()
    }

    /// Say why an action did nothing. A silent return here is what makes a panel look
    /// broken: the key arrives, the page does not change, and nothing records that the
    /// radio was never open.
    pub(crate) fn need_session(&mut self) -> bool {
        if self.session.is_some() {
            return true;
        }
        self.note = if self.failure.is_empty() {
            "no radio".to_owned()
        } else {
            format!("no radio: {}", self.failure)
        };
        self.note_failed = true;
        false
    }

    pub fn ptt_state(&self) -> PttState {
        if self.ptt.load(Ordering::SeqCst) {
            PttState::Keyed
        } else {
            PttState::Idle
        }
    }

    /// Take a fresh snapshot from the link, if there is one.
    ///
    /// The intent wins over the snapshot until the link confirms it: a step that only lived
    /// in `stats` would be replaced by the next tick, which is a page whose frequency snaps
    /// back a tenth of a second after the key is pressed.
    pub(crate) fn tick(&mut self) {
        if let Some(session) = &self.session {
            self.stats = session.stats();
        }
        self.sample_level();
        // The intent is applied whether or not there is a link: a page with no radio still
        // has to show the value its keys set, which is what makes the rows work at all
        // without one.
        match self.wanted_frequency {
            Some(hz) if self.stats.frequency_hz == hz => self.wanted_frequency = None,
            Some(hz) => self.stats.frequency_hz = hz,
            None => {}
        }
        match self.wanted_power {
            Some(dbm) if self.stats.power_dbm == dbm => self.wanted_power = None,
            Some(dbm) => self.stats.power_dbm = dbm,
            None => {}
        }
    }

    /// Take one reading for the level graph.
    ///
    /// A reading is added whether or not there is a link: the graph then scrolls at a steady
    /// speed and empties, which reads as silence rather than as a frozen picture.
    pub(crate) fn sample_level(&mut self) {
        let keyed = self.ptt_state() == PttState::Keyed;
        // The arrival is noted *before* asking whether a reception is running: updating the
        // count first made `receiving()` false for the whole of the tick that had just
        // received a packet, which is why `rx` never appeared on the page.
        if self.stats.rx_audio_packets != self.rx_seen {
            self.rx_seen = self.stats.rx_audio_packets;
            self.last_rx = Some(Instant::now());
        }
        let received = self.receiving();
        // Transmitting and receiving both give a level; between them there is nothing to
        // draw, and that hole is what keeps the window moving while the radio is quiet.
        let reading = if keyed {
            Some(self.stats.levels.capture_percent())
        } else if received {
            Some(self.stats.levels.playback_percent())
        } else {
            None
        };
        self.level_history.push_back(reading);
        while self.level_history.len() > HISTORY {
            self.level_history.pop_front();
        }
    }

    /// Whether a reception is in progress.
    ///
    /// A packet arrived within [`RX_HOLD`], which is the link's own notion of when a
    /// reception has ended. Tying the page to the same number keeps the two from
    /// disagreeing, and it makes the state the same in every mode: a mode with 800 ms
    /// packets and a mode with 80 ms packets both read as "receiving" continuously while
    /// the stream lasts, so the graph has no gaps in either and the word does not flash.
    pub fn receiving(&self) -> bool {
        self.last_rx.is_some_and(|at| at.elapsed() < RX_HOLD)
    }

    /// Record a failure, which is what earns a dialog.
    pub(crate) fn fail(&mut self, note: String) {
        log(&format!("failed: {note}"));
        self.note = note;
        self.note_failed = true;
    }

    pub(crate) fn close(&mut self) {
        // The last state is written here as well as on every change: a run that ends without
        // a change still leaves the values it started with, so the file is never missing
        // while the app has run at least once.
        self.remember();
        if let Some(session) = &self.session {
            session.shutdown();
        }
    }

    /// Take down what a person has set, and write it out.
    ///
    /// Called from every action that changes a remembered value: a settings file written
    /// only at exit is a file an app that is killed - the panel's own way of closing a
    /// window - never writes at all.
    ///
    /// Every field is taken from the page, and none of them is gated on the session being
    /// live. A row changes without a radio on purpose - that is what keeps it from reading as
    /// broken - so a value gated on `session.is_some()` would be shown as changed and then
    /// silently dropped, which is exactly what happened to the DSP and the two audio rows.
    /// The preset is the one exception: it is an index into the mode table and means nothing
    /// unless a link is running on it.
    pub(crate) fn remember(&mut self) {
        self.settings.frequency_hz = Some(self.stats.frequency_hz);
        self.settings.power_dbm = Some(self.stats.power_dbm);
        self.settings.volume = Some(self.stats.volume);
        self.settings.dsp_enabled = Some(self.stats.dsp_enabled);
        self.settings.audio_in = Some(self.audio_in.clone());
        self.settings.audio_out = Some(self.audio_out.clone());
        if self.session.is_some() {
            self.settings.mode_index = Some(self.stats.mode_index);
        }
        if let Some(path) = &self.settings_path {
            self.settings.save(path);
        }
    }
}
