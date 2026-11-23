//! Where everything goes on the page, and what it says.
//!
//! The page is portrait: 144 across, 256 down, read with the device turned. flipctl paints
//! its status bar along the page's top edge and turns the finished frame onto the panel, so
//! nothing here is in panel coordinates and nothing here turns anything.
//!
//! Every number is worked out here and `ui/app.slint` draws what this returns. That is the
//! framework's division of labour and it is not a style choice: Slint cannot measure a
//! string it is about to draw, and a page built in markup cannot be tested without a
//! window. A list of positioned shapes is something a test reads as numbers *and* pixels.
//!
//! The grammar is the analogue handheld's, fitted to this radio:
//!
//! * **the frequency block** - a chamfered box with a drop shadow spanning the page, the
//!   modulation and the codec on its top line, the frequency large under them, and the
//!   audio level's graph on its last line. Outlined while there is signal, inverted while
//!   transmitting: the two states a glance has to catch without reading a number;
//! * **the meters** - a name on the left, its reading on the right, a tick scale under
//!   them, one row per meter;
//! * **the settings** - flipctl's own dropdown rows, so a chip here and a chip on the
//!   voice recorder are the same pixels. Volume is a level rather than a value: its chip
//!   fills to the percentage with the number over the boundary;
//! * **the statistics** - what the panel can say but not set, one column under a rule.

mod layout;
mod level;
mod pages;
mod shapes;

pub use layout::*;
pub use level::*;
pub use shapes::*;

use flipctl_app::portrait::STRIP;

/// The status strip flipctl paints is `metric::STATUS_BAR_H` rows of the page, so the page
/// starts under it. Asserted rather than assumed: `portrait::STRIP` is the number the
/// layout is built on, and a bar that grew would silently overlap the block.
const _: () = assert!(STRIP == flipctl_app::theme::metric::STATUS_BAR_H as i32);

#[cfg(test)]
mod tests;
