//! Page geometry shared by both screens.
//!
//! Every number here is a position on the 144x256 page. The comments say what a value is
//! measured against, not what it replaced: a constant whose reason is a defect report is a
//! constant nobody can move safely.

use flipctl_app::portrait::{H, STRIP, W};

/// The page's margins. The left one is wider than the right on purpose: the soft keys are
/// on the panel's bottom edge, which a turned page sees as its own left columns, so the
/// left column is where a thumb rests and a block flush against it would put its first
/// character under the finger. The right margin only holds the block's shadow.
pub const X: i32 = 4;
pub const RIGHT: i32 = W - 5;
pub const CW: i32 = RIGHT - X;

/// The page's first row, under flipctl's status bar.
pub const TOP: i32 = STRIP + 1;

// ---- the frequency block ----
/// The block's top: two rows of air under the status bar.
pub const BLOCK_Y: i32 = TOP + 3;
/// Its height: the top line with the modulation and the codec, the readout, and the level
/// graph.
pub const BLOCK_H: i32 = 53;
/// How far under the block's top its top line sits.
pub const TAGS_DY: i32 = 3;
/// How far under the block's top the readout starts.
pub const DIGITS_DY: i32 = 12;
/// The audio level's line: under the readout, inside the box, with room above and below so
/// a scale crowded under the number does not read as part of it.
pub const LEVEL_DY: i32 = 38;

// ---- the meters ----
/// The first meter is one gap under the block.
pub const METERS_Y: i32 = BLOCK_Y + BLOCK_H + 8;
/// A meter is a name-and-value line and the scale under it. The pitch keeps one scale off
/// the next name: a scale's bar stands three rows tall above its own line and a name's ink
/// runs seven rows under its own, so this leaves two rows of paper between them.
pub const METER_PITCH: i32 = 17;
/// How far under its name a meter's scale sits: a name's ink reaches `y + 6` and the bar
/// stands three rows tall, so eleven leaves a row of paper between the text and the marks.
pub const METER_SCALE_DY: i32 = 11;
/// What a meter says while it has no reading. A dash rather than a zero: `0 dBm` is a
/// measurement of a very strong signal, and a page that has not measured anything has to say
/// nothing rather than the loudest number on its scale.
pub const NO_READING: &str = "-";

/// How many meter rows the page reserves, whatever the modem is: `RSSI` and `SNR`.
///
/// The layout is fixed and the meters do not move it. `SNR` only exists in LoRa, and
/// letting the rows below follow the count made every row on the page jump by a pitch when
/// the mode changed - the settings a thumb is aiming at slid out from under it.
pub const METER_ROWS: i32 = 2;

/// How many lines the radio page's statistics carry: transmit, receive, lost.
pub const STATS_LINES: i32 = 3;

/// The paper the page keeps under its last statistics line: enough that the last line is
/// not sitting on the panel's edge, and no more - the page's bottom is where the soft row
/// is, and a line printed into it is a line under a thumb.
pub const BOTTOM_MARGIN: i32 = 4;

/// The first settings row, hung off the bottom of the page.
///
/// The settings, the rule and the statistics are one block, and they are measured from the
/// bottom up rather than from the meters down: that puts the page's slack in the field
/// between the last meter and the settings, which is what tells the eye the two groups are
/// separate, instead of in a strip under the last statistics line that nothing can use.
pub const SETTINGS_Y: i32 = H
    - BOTTOM_MARGIN
    - (STATS_LINES - 1) * STATS_PITCH
    - LINE_H
    - 7
    - 1
    - RULE_GAP
    - (crate::MAIN_ROWS.len() as i32 - 1) * ROW_PITCH
    - CHIP_H;

/// The pitch of a settings row: the framework's own `drop_row_h` and gap, plus the air a
/// cursor frame needs. A frame is `drop_selector_h` tall and sits three rows above its row,
/// so on the framework's own 15 it would land on the descenders of the row above.
pub const ROW_PITCH: i32 = 17;

/// The height of a row's chip, one design value for every row.
pub const CHIP_H: i32 = 11;
/// The chip's width. Wide enough for the longest value the page shows (`1020.000` is 50 in
/// the title face) with a gutter either side, and the same on every row: two widths read as
/// two designs.
pub const CHIP_W: i32 = 62;

/// The gap between the last settings row and the rule under it.
pub const RULE_GAP: i32 = 6;
pub const RULE_Y: i32 =
    SETTINGS_Y + (crate::MAIN_ROWS.len() as i32 - 1) * ROW_PITCH + CHIP_H + RULE_GAP;

/// The first statistics row.
pub const STATS_Y: i32 = RULE_Y + 7;

/// The band a line of text reserves: the panel's title face inks twelve rows under its
/// origin with a row of descender below.
pub const LINE_H: i32 = 13;

/// How far the page's bottom-left corner mark reaches across it.
///
/// The bracket round the menu arrow is 18 wide, and a row of statistics that ran under it
/// would put a label across the corner's vertical stroke.
pub const BRACKET_W: i32 = 18;

/// Where the setup page's rows start: under its own title, not on the radio page's grid.
///
/// The radio page's `SETTINGS_Y` is measured past a frequency block and the meter rows, and
/// the setup page has none of those above its rows.
pub const SETUP_ROWS_Y: i32 = TOP + 20;

/// The dialog's frame: `ui/app.slint` centres it with these numbers and the text is wrapped
/// to what they leave, so the two cannot drift apart.
pub const DIALOG_X: i32 = 8;
pub const DIALOG_Y: i32 = 96;
pub const DIALOG_W: i32 = W - 2 * DIALOG_X;

/// The width a dialog's lines are wrapped to: the frame's inside, less the margin the
/// panel's own dialog keeps.
pub const DIALOG_TEXT_W: i32 = DIALOG_W - 6;

/// The statistics rows stand this far apart.
pub const STATS_PITCH: i32 = 16;

/// The face and size of a readout character, in the title face at 32px: two cells of the
/// 16px face, which is exactly where the pixel fonts stay clean (they antialias at 20, 24
/// and 40).
pub const READOUT_SIZE: i32 = 32;
/// How much a readout character is enlarged by, in whole cells of the 16px face.
pub const READOUT_SCALE: i32 = READOUT_SIZE / 16;
