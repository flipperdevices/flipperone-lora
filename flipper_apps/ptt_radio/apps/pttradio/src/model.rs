//! What the app is made of: the rows it shows, the pages it has, and the numbers a
//! key press moves by.

use std::time::Duration;

/// How often the page is redrawn. The meters need it faster than the counters.
pub const TICK: Duration = Duration::from_millis(100);

/// How long after a packet a reception still counts as running.
///
/// The link's own silence threshold, taken from it rather than written down again: the
/// jitter buffer restarts on the same silence, so a page that said "receiving" longer
/// than the link does would outlive the audio it is drawing.
pub const RX_HOLD: Duration = pttradio_core::link::RX_SILENCE_RESET;

/// Where the tuning starts and stops when the device has not said: the transmitter's
/// own window. A live device reports its board's range in `DeviceInfo` and `Limits`
/// carries that instead - see [`crate::limits`].
pub use pttradio_core::Limits;

/// What Left and Right step the frequency by.
pub const FREQ_STEP: i64 = 25_000;

/// How many readings the level graph keeps: one per `TICK`, so the window is its
/// width in pixels and its depth in time.
pub const HISTORY: usize = 56;

/// How far the power moves per step, in dBm. The ends come from [`Limits`].
pub const POWER_STEP: i32 = 1;

/// How far the volume moves per press: the prototype's own fives.
pub const VOLUME_STEP: i32 = 5;

/// A row of either page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Frequency,
    Volume,
    Mode,
    Power,
    Dsp,
    AudioIn,
    AudioOut,
}

/// The radio page's rows: what a thumb reaches for, in the order they stack.
///
/// Power is here rather than in the menu: it is the setting a transmission is actually
/// made with, and walking into the menu for it puts a step between the two things a
/// handheld is for.
pub const MAIN_ROWS: [Row; 4] = [Row::Frequency, Row::Volume, Row::Power, Row::Mode];

/// The setup page's rows: what the radio page has no room for.
pub const SETTINGS: [Row; 3] = [Row::Dsp, Row::AudioIn, Row::AudioOut];

/// The name of a row, as the pages print it.
///
/// `Mode` reads as `Preset`: on the analogue handheld this page follows, a preset *is*
/// the modulation-and-codec pair, and that is what the mode table holds here.
pub fn row_name(row: Row) -> &'static str {
    match row {
        Row::Frequency => "Frequency",
        Row::Volume => "Volume",
        Row::Mode => "Preset",
        Row::Power => "Power",
        Row::Dsp => "Audio DSP",
        Row::AudioIn => "Audio in",
        Row::AudioOut => "Audio out",
    }
}

/// Which page is on the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Main,
    Menu,
}

/// What the transmitter is doing, which is what the frequency block's ink says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PttState {
    Idle,
    Keyed,
}
