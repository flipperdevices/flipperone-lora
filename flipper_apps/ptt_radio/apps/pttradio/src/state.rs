//! The app's own state: opening the radio, the snapshot tick, and the level history.

use std::sync::atomic::Ordering;

use crate::model::{HISTORY, RX_HOLD};
use crate::settings::Settings;
use crate::*;

/// How long the page waits before it tries the radio again.
const RETRY: std::time::Duration = std::time::Duration::from_secs(2);

/// The app as the Apps list names it, which the modem's other apps find it by.
const APP: &str = "PTT Radio";

/// What has the modem when the page cannot have it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Other {
    #[default]
    None,
    App(radio_apps::Peer),
    Mode(String),
}

/// What one attempt at the radio found.
pub(crate) enum Attempt {
    Open(anyhow::Result<Session>),
    /// No modem at all: the next one plugged in is switched over as at the start.
    Absent(anyhow::Error),
    OtherApp(radio_apps::Peer),
    OtherMode(String),
}

/// Try the radio: another app that has the modem is left to it, and a mesh mode is
/// switched over only when `switch` says so. Blocks for as long as the modem takes.
pub(crate) fn attempt(switch: bool) -> Attempt {
    if let Some(peer) = radio_apps::other_running(APP) {
        return Attempt::OtherApp(peer);
    }
    if radio_apps::modem::cli_port().is_none() && cfg!(target_os = "linux") {
        return match Session::open() {
            Ok(session) => Attempt::Open(Ok(session)),
            Err(err) => Attempt::Absent(err),
        };
    }
    match radio_apps::modem::run("mode", std::time::Duration::from_secs(3)) {
        Ok(mode) if radio_apps::modem::name(&mode) != radio_apps::modem::RAW => {
            if !switch {
                return Attempt::OtherMode(mode);
            }
            log(&format!("the modem runs {mode}: switching it to raw"));
            if let Err(err) = radio_apps::modem::run("mode raw", std::time::Duration::from_secs(20)) {
                log(&format!("mode raw: {err}"));
            }
        }
        Ok(_) => {}
        Err(err) => log(&format!("mode: {err}")),
    }
    Attempt::Open(Session::open())
}

impl RadioApp {
    /// Open the radio and start the link; a failure becomes the page's dialog.
    pub fn new() -> Self {
        match attempt(true) {
            Attempt::Open(Ok(session)) => Self::with_session(Some(session), String::new()),
            Attempt::Open(Err(err)) => {
                log(&format!("open failed: {err:#}"));
                Self::with_session(None, messages::open(&err))
            }
            Attempt::Absent(err) => {
                log(&format!("open failed: {err:#}"));
                let mut app = Self::with_session(None, messages::open(&err));
                app.switch_mode = true;
                app
            }
            Attempt::OtherApp(peer) => {
                let mut app = Self::with_session(None, messages::other_app(peer.name));
                app.other = Other::App(peer);
                app.switch_mode = true;
                app
            }
            Attempt::OtherMode(mode) => {
                let mut app = Self::with_session(None, messages::other_mode(&mode));
                app.other = Other::Mode(mode);
                app
            }
        }
    }

    /// OK on the dialog: close the app that has the modem, or switch the modem back to
    /// the radio. The next attempt, made at once, takes it from there.
    pub(crate) fn resolve_other(&mut self) {
        match &self.other {
            Other::App(peer) => {
                log(&format!("asking {} to close", peer.name));
                radio_apps::ask_to_close(peer);
                self.failure = format!("Closing {}…", peer.name);
                self.switch_mode = true;
            }
            Other::Mode(_) => {
                self.failure = "Switching the modem…".to_owned();
                self.switch_mode = true;
            }
            Other::None => return,
        }
        self.other = Other::None;
        self.next_attempt = Some(Instant::now() + std::time::Duration::from_millis(500));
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
        // A page that failed to open keeps trying: the modem is usually a cable away. A page
        // built for a test must not, or the test would open a real port.
        let reconnect = !cfg!(test);
        let next_attempt = (reconnect && session.is_none() && !failure.is_empty())
            .then(|| Instant::now() + RETRY);
        Self {
            session,
            table,
            last_error: failure.clone(),
            lost: false,
            failure,
            next_attempt,
            reconnect,
            attempting: None,
            other: Other::None,
            switch_mode: false,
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
        self.note = "No radio.".to_owned();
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
        self.poll_radio();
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

    /// Keep the link alive: notice a modem that went away, and keep trying to reach one that
    /// is not there yet.
    ///
    /// A modem unplugged mid-run takes the link with it - the transport reports the failure
    /// and the snapshot stops saying it is connected - so the page says what happened and
    /// blocks. Both that case and a page that never opened try again every [`RETRY`]: the
    /// modem is usually a cable away, and the page comes back on its own when it returns.
    ///
    /// Nothing here blocks the page: the teardown and each attempt run on their own thread,
    /// because a port that answers nothing can take seconds to give up on.
    pub(crate) fn poll_radio(&mut self) {
        if !self.reconnect {
            return;
        }
        // Two signs of a modem that went away: the transport saw the port fail, and the
        // device node is gone. The second one covers a port whose reader has not noticed
        // yet - a tty that returns nothing rather than an error.
        let lost = self.session.as_ref().is_some_and(|session| {
            !session.stats().connected || !session.port().exists()
        });
        if lost {
            log("the radio modem disconnected");
            if let Some(session) = self.session.take() {
                std::thread::spawn(move || session.shutdown());
            }
            self.ptt.store(false, Ordering::SeqCst);
            self.keyed_at = None;
            self.picking = None;
            self.wanted_frequency = None;
            self.wanted_power = None;
            self.failure = "Radio modem lost.".to_owned();
            self.lost = true;
            self.next_attempt = Some(Instant::now() + RETRY);
            return;
        }
        // What the attempt in flight came back with.
        if let Some(maybe) = self.attempting.as_ref().map(|rx| rx.try_recv()) {
            match maybe {
                Ok(Attempt::Open(Ok(session))) => {
                    self.attempting = None;
                    self.adopt(session);
                }
                Ok(Attempt::Open(Err(err))) => {
                    self.attempting = None;
                    self.retry_failed(&err);
                }
                Ok(Attempt::Absent(err)) => {
                    self.attempting = None;
                    self.switch_mode = true;
                    self.retry_failed(&err);
                }
                Ok(Attempt::OtherApp(peer)) => {
                    self.attempting = None;
                    self.failure = messages::other_app(peer.name);
                    self.other = Other::App(peer);
                    self.switch_mode = true;
                }
                Ok(Attempt::OtherMode(mode)) => {
                    self.attempting = None;
                    self.failure = messages::other_mode(&mode);
                    self.other = Other::Mode(mode);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.attempting = None;
                }
            }
            return;
        }
        if !self.next_attempt.is_some_and(|at| Instant::now() >= at) {
            return;
        }
        self.next_attempt = Some(Instant::now() + RETRY);
        let (tx, rx) = std::sync::mpsc::channel();
        let switch = std::mem::take(&mut self.switch_mode);
        std::thread::spawn(move || {
            let _ = tx.send(attempt(switch));
        });
        self.attempting = Some(rx);
    }

    /// Take a link that came back: the page goes live on it where it was.
    fn adopt(&mut self, session: Session) {
        // The new link is built from the settings file, and every change writes it, so the
        // page and the link agree. The volume is the one thing the link takes from the app
        // rather than the file.
        session.set_volume(self.stats.volume);
        self.stats = session.stats();
        self.limits = session.limits();
        let (audio_in, audio_out) = session.audio_devices();
        self.audio_in = audio_in;
        self.audio_out = audio_out;
        self.failure.clear();
        self.other = Other::None;
        self.note.clear();
        self.note_failed = false;
        self.last_error.clear();
        self.lost = false;
        self.next_attempt = None;
        self.session = Some(session);
        log("the radio modem is back");
    }

    /// An attempt that found nothing: the page says why, and keeps the same text while it
    /// keeps trying.
    fn retry_failed(&mut self, err: &anyhow::Error) {
        self.other = Other::None;
        let text = messages::open(err);
        if text != self.last_error {
            log(&format!("reconnect failed: {err:#}"));
            self.last_error = text.clone();
        }
        // After a link that was live the page keeps the sentence it lost it with: the open
        // error is the same every two seconds, and swapping it in would make the dialog
        // read like a log. A page that never opened says what is wrong right now.
        if !self.lost {
            self.failure = text;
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

    /// A failure that carries a chain: the log gets the whole of it, the page the sentence.
    pub(crate) fn fail_at(&mut self, what: &str, err: &anyhow::Error) {
        log(&format!("{what}: {err:#}"));
        self.note = messages::setting(what, err);
        self.note_failed = true;
    }

    /// The dialog the page is showing, if any.
    ///
    /// A failed open blocks the page: without a radio there is nothing a key could do, so
    /// the reason stays on screen until the app is closed and restarted with one. A failure
    /// the live link reported is different - the page under it still works - and is
    /// acknowledged by the next press.
    pub(crate) fn dialog_text(&self) -> Option<&str> {
        if !self.failure.is_empty() {
            Some(&self.failure)
        } else if self.note_failed {
            Some(&self.note)
        } else {
            None
        }
    }

    /// Put a note's dialog away. The reason there is no radio is not one of these: it goes
    /// only when the app does.
    pub(crate) fn dismiss_dialog(&mut self) {
        self.note_failed = false;
        self.note.clear();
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
