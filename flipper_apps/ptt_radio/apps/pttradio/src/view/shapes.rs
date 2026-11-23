//! The shapes a page is made of, and the measuring that places them.
//!
//! These are plain lists of numbers: `ui/app.slint` draws what this returns and nothing
//! here touches a pixel. That is what lets a test read a layout as numbers *and* as pixels.

use flipctl_app::font::{self, fit};

use crate::view::layout::READOUT_SCALE;

/// Inks a shape or a label can be drawn in, by number, so nothing has to carry a colour
/// across the boundary. Slint maps these to the theme's tokens.
///
/// 0 black, 1 white, 2 dim grey.
pub const BLACK: i32 = 0;
pub const WHITE: i32 = 1;
pub const DIM: i32 = 2;

/// A chamfered box: filled, outlined or both. `fill` of -1 is no fill.
///
/// The page draws these with the framework's `SelectorFrame`, which is the only thing that
/// can: the corner is a 45-degree stair rather than a border radius, and the drop shadow
/// falls outside the shape's own bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub radius: i32,
    pub fill: i32,
    pub stroke: bool,
    pub shadow: bool,
}

/// Text at a place. `face` 0 is the title face (HaxrCorp), 1 the row face (Busy9px);
/// `size` 16 is a row's, 32 an enlarged readout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Label {
    pub x: i32,
    pub y: i32,
    pub text: String,
    pub face: i32,
    pub size: i32,
    pub ink: i32,
}

/// One character of the frequency readout, on its own monospace cell.
///
/// The readout is not one `Text`: the face's `1` is half the width of its `0`, so a single
/// string ripples as the frequency changes. Every character gets a cell the width of the
/// widest digit, which is what makes a readout read as a readout. Slint still draws the
/// glyph - this is a position, not a bitmap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glyph {
    pub x: i32,
    pub y: i32,
    pub text: String,
    pub ink: i32,
}

/// One column of the level graph: a bar from the graph's floor up to its reading.
///
/// A bar per reading rather than a polyline: the panel is one bit deep, and a staircase of
/// single columns reads as a level over time where a thin line would break up into dashes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub x: i32,
    /// The bar's top - its floor less the reading.
    pub y: i32,
    pub h: i32,
    /// The ink, so a bar inside the block turns white with the block.
    pub ink: i32,
}

/// One tick scale: the bar the level is drawn as, filled from the left.
///
/// `ink` is carried rather than assumed: the block inverts when the link keys up, so a
/// scale inside it is white-on-black for the length of the transmission. Hard-coding black
/// there leaves a scale that is drawn, counted by every test, and invisible on the glass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scale {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    /// The ink the filled part is drawn in: the block's own ink when the scale is inside it.
    pub ink: i32,
    /// How many pixels of the bar are filled, from the left. Everything from here to `w`
    /// is the bar's dim rest, drawn to the same length so the scale always reaches the end
    /// of its row.
    pub filled: i32,
}

/// A read-only reading in the statistics half: a name and its value, in one column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stat {
    pub x: i32,
    pub y: i32,
    /// The column's width, so the value can be right-aligned inside it. Passed rather than
    /// left to the markup: a `width: 50%` column is 72 on a 144-wide page while two columns
    /// start 67 apart, so the left half's right-aligned value ran into the right half's name.
    pub w: i32,
    pub name: String,
    pub value: String,
}

/// One frame's worth of the page.
#[derive(Debug, Default)]
pub struct View {
    /// 0 Radio, 1 Setup.
    pub page: i32,
    pub frames: Vec<Frame>,
    pub labels: Vec<Label>,
    pub glyphs: Vec<Glyph>,
    pub scales: Vec<Scale>,
    /// The level graph's columns, oldest on the left.
    pub bars: Vec<Bar>,
    pub stats: Vec<Stat>,
    /// The settings rows, as flipctl's dropdown takes them.
    pub rows: Vec<flipctl_app::dropdown::Line>,
    /// The chip every row's value sits in. One width for the whole page, so two rows do
    /// not read as two designs.
    pub chip_w: i32,
    /// The row under the cursor, or -1 while a picker is open over it.
    pub selected: i32,
    /// The frame around the picked row, in page coordinates.
    pub selector: Option<Frame>,
    /// The picker over a row, when one is open: laid out by the framework, which is where
    /// the option positions are worked out.
    pub picker: Option<flipctl_app::dropdown::Picker>,
    /// What the dialog says, when there is one.
    pub dialog: Vec<String>,
    /// The dialog's frame: where it sits on the page and how wide it is.
    pub dialog_x: i32,
    pub dialog_y: i32,
    pub dialog_w: i32,
    /// Whether the page draws the arrow that names the key opening the setup page.
    pub menu_hint: bool,
}

/// Width of `text` in the title face, which is what a label is drawn in.
pub fn tw(text: &str) -> i32 {
    i32::from(font::TITLE.text_width(text))
}

/// The readout's cell: the widest digit's advance, plus a one-pixel gap.
///
/// Measured from the face rather than written down, so a change of face changes the cell
/// with it. The widest character of the whole readout alphabet is what every character
/// gets, which is what makes `111` as wide as `888`.
pub fn cell() -> i32 {
    let widest = "0123456789.-"
        .chars()
        .map(|c| i32::from(font::TITLE.glyph(c).advance))
        .max();
    widest.unwrap_or(6) * READOUT_SCALE + 1
}

/// Width of a readout string on its cells.
pub fn readout_w(text: &str) -> i32 {
    let n = text.chars().count() as i32;
    if n == 0 {
        0
    } else {
        n * cell() - 1
    }
}

/// Lay a readout out centred in the block, one glyph per cell.
pub fn readout(x0: i32, w: i32, y: i32, text: &str, ink: i32) -> Vec<Glyph> {
    let cell = cell();
    let left = x0 + (w - readout_w(text)) / 2;
    text.chars()
        .enumerate()
        .map(|(i, c)| Glyph {
            x: left + i as i32 * cell,
            y,
            text: c.to_string(),
            ink,
        })
        .collect()
}

/// A tick scale from `x` to `x + w`, filled to `fill`.
pub fn scale(s: &mut View, x: i32, y: i32, w: i32, fill: f32, ink: i32) {
    if w <= 0 {
        return;
    }
    let fill = if fill.is_finite() {
        fill.clamp(0.0, 1.0)
    } else {
        0.0
    };
    // At least two pixels of a filled bar whenever there is a reading: on a 135-pixel row a
    // level near zero rounds to nothing, and a level that is measurable but invisible reads
    // as a dead meter.
    let filled = ((fill * w as f32).round() as i32).clamp(if fill > 0.0 { 2 } else { 0 }, w);
    s.scales.push(Scale {
        x,
        y,
        w,
        ink,
        filled,
    });
}

/// The level graph: one bar per reading, newest on the right.
///
/// The readings are drawn oldest-first from `x`, so a reading that arrives pushes the rest
/// one column left and the picture moves right to left without anything being scrolled: the
/// history is only as long as the graph is wide, so column `i` is reading `i`.
///
/// Two pixels of ink with one of air between columns: on a one-bit panel a solid block of
/// bars reads as a filled rectangle rather than as a series, and the gap is what makes the
/// heights legible at all.
pub fn level_graph(
    s: &mut View,
    x: i32,
    y: i32,
    w: i32,
    history: &std::collections::VecDeque<Option<i32>>,
    ink: i32,
) {
    const COLUMN: i32 = 2;
    const GAP: i32 = 1;
    const HEIGHT: i32 = 9;
    if w <= 0 {
        return;
    }
    let pitch = COLUMN + GAP;
    // `n` columns of ink and `n - 1` gaps take `n * COLUMN + (n - 1) * GAP`, which is
    // `n * pitch - GAP`: so the width plus one gap, floored by the pitch, is how many fit.
    // Dividing the width alone undercounts by one at every multiple.
    let columns = (w + GAP) / pitch;
    if columns <= 0 {
        return;
    }
    let floor = y + HEIGHT;
    // The newest reading sits on the graph's right edge and older ones step left from it. A
    // history shorter than the graph leaves its left end empty, which is what a page that
    // has just started should look like - but the newest reading is always on the right,
    // because that edge is where new sound arrives.
    let shown = history.len().min(columns as usize);
    let right = x + columns * pitch - GAP - COLUMN;
    for i in 0..shown {
        // `None` is a hole: nothing arrived for that tenth of a second, so the column is
        // skipped and the window keeps its spacing. Drawing it as a zero-height bar would
        // claim a silence that was never measured.
        let Some(level) = history[history.len() - shown + i] else {
            continue;
        };
        let level = level.clamp(0, 100);
        // A reading of zero does get its bottom row: silence during a transmission is a
        // reading, and a column that vanishes would make a pause look like a dropped link.
        let h = 1 + (level * (HEIGHT - 1)) / 100;
        let column = right - (shown as i32 - 1 - i as i32) * pitch;
        s.bars.push(Bar {
            x: column,
            y: floor - h,
            h,
            ink,
        });
    }
}

/// What a row prints for a device, given its id and the name the host reports for it.
///
/// The id is what the backend takes - `bluez_output.54_55_D5_D4_41_F3.1` - and it is not
/// something to show: cutting it at the last dot leaves `1`, and the row said a single
/// digit. The name is the label; the id is the fallback for a device the host no longer
/// lists, and even then it is the whole id, not a fragment of it.
///
/// The name is passed in rather than looked up so the rule can be tested without a host.
pub fn device_label(id: &str, name: Option<String>) -> String {
    if id.is_empty() || id == "default" {
        return "system".to_owned();
    }
    let text = name.unwrap_or_else(|| id.to_owned());
    fit(&text, 52)
}
