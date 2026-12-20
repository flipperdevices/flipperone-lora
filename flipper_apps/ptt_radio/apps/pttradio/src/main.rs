//! PTT Radio: the PTT radio as an app on the Flipper One panel.
//!
//! The terminal client (`pttradio-tui`) is for a desk; this is the handheld. It takes the
//! same core - the same modes, codecs, packets and link - and draws a portrait page, 144
//! across and 256 down, read with the device turned. flipctl turns the finished frame onto
//! the 256x144 panel in the renderer's inner loop, so the text on the glass is rasterised
//! at the orientation it is read in rather than resampled from a landscape picture.
//!
//! Two pages, switched with the right soft key:
//!
//! * **Radio** - what a listener watches: the frequency block, the meters, the rows a
//!   thumb reaches for, and the statistics.
//! * **Setup** - what a caller changes and the radio page has no room for: the DSP, the
//!   two audio devices, and the readings that diagnose a link under them.
//!
//! **This app does not paint.** Every number on the page is worked out in [`view`] and
//! every shape is a Slint component - flipctl's own `DropLine`, `SelectorFrame` and
//! `DropPicker`, plus a layer of positioned boxes, labels and readout cells.
//!
//! The push-to-talk key is the panel's own PTT button. The framework delivers only the
//! press (it drops every release), so the key is keyed / not-keyed: press to transmit,
//! press again to stop.

mod actions;
mod error_text;
mod input;
mod labels;
mod logging;
mod messages;
mod model;
mod render;
mod session;
mod settings;
mod state;
mod view;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub use flipctl_app::Key;
use pttradio_core::{audio, LinkStats, ModeTable};
use session::Session;

slint::include_modules!();
pub(crate) use logging::log;
pub use model::{
    row_name, Limits, PttState, Row, Screen, FREQ_STEP, HISTORY, MAIN_ROWS, POWER_STEP, RX_HOLD,
    SETTINGS, TICK, VOLUME_STEP,
};

pub struct RadioApp {
    /// `None` when the radio would not open, which the page then says.
    session: Option<Session>,
    /// The modes, owned by the app rather than borrowed from the session: the Setup page
    /// must draw whether or not a radio is there.
    table: ModeTable,
    /// Why there is no session, empty when there is one.
    pub(crate) failure: String,
    /// When the next attempt to reach the radio is due; `None` when there is nothing to
    /// retry, which is a live session or a page that never had one.
    pub(crate) next_attempt: Option<Instant>,
    /// Whether the page keeps trying the radio. Off in tests: a unit test about the page
    /// must not open a real port.
    pub(crate) reconnect: bool,
    /// The attempt in flight, if any. Opening a port can take seconds on a modem that
    /// answers nothing, and the page has to keep drawing while it does.
    pub(crate) attempting: Option<std::sync::mpsc::Receiver<state::Attempt>>,
    /// What has the modem when the page cannot have it: another of its apps, or another
    /// mode. OK on the dialog closes that app, or switches the modem back.
    pub(crate) other: state::Other,
    /// Whether the next attempt puts the modem in radio mode first. It does as the app
    /// starts and when the modem comes back; after that a mode another app set is left
    /// until OK asks.
    pub(crate) switch_mode: bool,
    /// The last open error, so a retry that fails the same way is not logged again.
    pub(crate) last_error: String,
    /// Whether the page lost a link that was working, as opposed to never having one. A
    /// lost link keeps the sentence it was lost with; a page that never opened shows the
    /// error of the moment.
    pub(crate) lost: bool,
    /// The transmit window the device reported: the frequency row clamps to it and the
    /// power row wraps inside it. The chip's own range when there is no device.
    pub limits: Limits,
    pub screen: Screen,
    /// The last snapshot: drawing reads it and never blocks on the link.
    pub stats: LinkStats,
    /// What the last action had to say. Only a failure is raised as a dialog; a note that
    /// repeats the row that just moved is noise, because the chip already shows it.
    pub note: String,
    pub note_failed: bool,
    pub(crate) ptt: Arc<AtomicBool>,
    /// The row under the selector on the current page.
    pub selected: usize,
    /// The option highlighted in an open picker.
    pub picking: Option<usize>,
    /// When the transmitter was keyed, for the time on air.
    keyed_at: Option<Instant>,
    /// The devices the link is running on, as the backend names them.
    pub audio_in: String,
    pub audio_out: String,
    /// The audio level over the last few seconds, oldest first.
    ///
    /// `None` is "nothing arrived", which is not the same as a level of zero: silence
    /// inside a transmission is a reading, and drawing it as a hole would make a pause in
    /// speech look like a dropped link.
    pub level_history: VecDeque<Option<i32>>,
    /// `rx_audio_packets` as of the last tick, to see whether a packet arrived since.
    rx_seen: u32,
    /// When the last packet arrived, so a reception is a stretch of time and not a tick.
    ///
    /// A packet is not an instantaneous event: `Lowest` sends one every 800 ms and the
    /// audio in it plays for that long.
    last_rx: Option<Instant>,
    /// Set by a test to draw the page as though a link were up. Compiled only for tests,
    /// so it cannot be switched on in a build that runs on the panel.
    #[cfg(test)]
    pub pretend_alive: bool,
    /// What the page has been asked for and the link has not yet confirmed.
    ///
    /// The link is the source of truth and `tick` replaces `stats` with its snapshot every
    /// 100 ms, so a value written only into `stats` is gone before it is drawn.
    /// `Link::set_frequency` also waits for the transmitter to go idle, which on a busy
    /// link is seconds. These hold the intent across both, and are dropped once the
    /// snapshot agrees or the attempt fails.
    wanted_frequency: Option<u32>,
    wanted_power: Option<i32>,
    /// What the last run left, as it was read at startup. Written back by [`Self::remember`].
    ///
    /// A field that is `None` here is one the person never changed, and is left out of the
    /// file: the image's `config.json` stays the source of truth for a value nobody touched.
    pub(crate) settings: settings::Settings,
    /// Where `settings` came from and goes back to. Resolved once, at startup.
    pub(crate) settings_path: Option<std::path::PathBuf>,
}

impl RadioApp {
    /// The rows the page under the cursor shows. Both pages are walked the same way: Up
    /// and Down pick a row, Left and Right change the one picked.
    pub fn rows(&self) -> &'static [Row] {
        match self.screen {
            Screen::Main => &MAIN_ROWS,
            Screen::Menu => &SETTINGS,
        }
    }

    /// The row the selector is on.
    pub fn selected_row(&self) -> Row {
        let rows = self.rows();
        rows.get(self.selected.min(rows.len().saturating_sub(1)))
            .copied()
            .unwrap_or(Row::Frequency)
    }

    /// The row the cursor is on, if the page has one.
    pub fn row_at_cursor(&self) -> Option<Row> {
        self.rows().get(self.selected).copied()
    }

    /// The options an open picker offers for the row under the cursor.
    pub fn picker_options(&self) -> Vec<String> {
        self.row_at_cursor()
            .map(|row| self.options(row))
            .unwrap_or_default()
    }
}

/// The shipped mode table, for a page that must draw without a radio.
fn load_table() -> ModeTable {
    pttradio_core::config::load(None)
        .and_then(|root| ModeTable::from_config(&root))
        .unwrap_or(ModeTable {
            modes: Vec::new(),
            default_index: 0,
        })
}

/// A device id as the page shows it.
///
/// The lookup behind this shells out to `pactl`, and a row asks for its label on every
/// redraw - so a name the host reports is kept, keyed by the id it belongs to. Only a
/// successful lookup is cached: a device the host has not listed yet keeps asking, so a
/// `pactl` that was slow to come up is not remembered as "no such device" forever.
fn device_name(id: &str, input: bool) -> String {
    static CACHE: OnceLock<Mutex<HashMap<(String, bool), String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (id.to_owned(), input);
    if let Some(label) = cache.lock().unwrap().get(&key) {
        return label.clone();
    }
    let name = audio::name_of(id, input);
    if let Some(found) = name {
        let label = view::device_label(id, Some(found));
        cache.lock().unwrap().insert(key, label.clone());
        return label;
    }
    view::device_label(id, None)
}

fn main() -> Result<(), slint::PlatformError> {
    render::run()
}

#[cfg(test)]
mod tests;
