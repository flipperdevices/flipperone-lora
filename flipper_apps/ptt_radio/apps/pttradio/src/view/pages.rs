//! The two pages, and the cursor that walks them.

use flipctl_app::dropdown;
use flipctl_app::font::fit;
use flipctl_app::portrait::{H, W};

use super::*;
use crate::model::{PttState, Row, Screen, MAIN_ROWS, SETTINGS};
use crate::RadioApp;

impl RadioApp {
    /// The page as it stands.
    pub fn view(&self) -> View {
        let mut v = match self.screen {
            Screen::Main => self.radio_page(),
            Screen::Menu => self.setup_page(),
        };
        v.chip_w = CHIP_W;
        // The cursor: the frame around the picked row, from the framework's own shape, and
        // the picker over it when one is open. Both are geometry, so both are worked out
        // here rather than in the markup.
        if let Some(row) = v.rows.iter().find(|line| line.selected) {
            // The frame starts at the row's own y, not above it: the chip sits at `y + 2`
            // and is 11 tall inside a 15-tall frame, which leaves the 2px of air above and
            // below that the row is built for.
            v.selector = Some(Frame {
                x: 2,
                y: row.y,
                w: W - 4,
                h: 15,
                radius: 3,
                fill: -1,
                stroke: true,
                shadow: true,
            });
        }
        if let Some(highlighted) = self.picking {
            // The row the picker belongs to, by index. Not by its `selected` flag: that flag
            // is the chevrons, which are off while a list is open over the chip, so looking
            // for the picked row by it found nothing and the picker never drew.
            let Some(line) = v.rows.get(self.selected) else {
                return v;
            };
            let options = self.picker_options();
            let chip_y = line.y + 2;
            // The page's own width, so the picker's left edge lands on the chip's: the
            // panel's chip starts at 71 and this page's at 77, six pixels apart.
            let mut p = dropdown::picker_in(W, CHIP_W, chip_y, "", &options, highlighted);
            // A picker that would run off the bottom of the page opens upward instead, its
            // last option on the row's chip, as the recorder's Format picker does.
            //
            // The shift is the overflow, clamped so the frame's top never climbs above the
            // chip: a list taller than the page (five modes leave 71 rows in 254) would
            // otherwise be pushed to `room - h`, a negative offset that puts its top above
            // the row it belongs to.
            let room = H - 2;
            if p.y + p.h > room {
                let shift = (room - (p.y + p.h)).clamp(-(CHIP_H.max(0)), 0);
                p.y += shift;
                p.sel_y += shift;
                for item in &mut p.items {
                    item.y += shift;
                }
            }
            p.title = crate::row_name(self.row_at_cursor().unwrap_or(Row::Frequency)).to_owned();
            v.picker = Some(p);
            v.selected = -1;
        }
        v.dialog_x = DIALOG_X;
        v.dialog_y = DIALOG_Y;
        v.dialog_w = DIALOG_W;
        v.dialog = if self.failure.is_empty() {
            self.note_dialog()
        } else {
            // Wrapped to the dialog's own inner width, not the page's: the frame is 128 wide
            // inside a 144-wide page's margins, and a line measured against `CW` would run
            // out of the box the modal draws it in.
            crate::error_text::wrap_to(&self.failure, DIALOG_TEXT_W)
        };
        // The arrow names the key that opens the setup page, so it is on the radio page -
        // and not over a dialog or a picker, because that key's press would go to them.
        v.menu_hint = v.page == 0 && v.dialog.is_empty() && v.picker.is_none();
        v
    }

    /// The radio page: the frequency block, the meters, the four rows a thumb reaches for,
    /// and the statistics.
    fn radio_page(&self) -> View {
        let mut v = View {
            page: 0,
            ..View::default()
        };
        let stats = &self.stats;
        let keyed = self.ptt_state() == PttState::Keyed;

        // The block's stroke runs from column 3 to column 139 with the shadow on 140,
        // measured from the mock at native resolution. `SelectorFrame` takes `frame_w` as
        // the stroke and adds a column for the shadow, so `X - 1` puts the stroke on the
        // margin and two columns of overhang land its right edge on 139.
        v.frames.push(Frame {
            x: X - 1,
            y: BLOCK_Y,
            w: CW + 2,
            h: BLOCK_H,
            // The selector's own radius. At radius 4 the two pixels that weight the corner
            // sit a column outside the diagonal with a blank column between, which is the
            // white notch the corner showed.
            radius: 3,
            fill: if keyed { BLACK } else { WHITE },
            stroke: true,
            shadow: true,
        });
        let ink = if keyed { WHITE } else { BLACK };
        let dim = if keyed { WHITE } else { DIM };

        // The top line says what the air is carrying: the modulation on the left, the codec
        // on the right. Both dim: the two are the same kind of label - what the link is
        // doing - and the number between them is what the eye is for.
        let label_x = X + 2;
        let label_right = RIGHT - 2;
        let modulation = fit(&self.modulation(), CW / 2 - 4);
        v.labels.push(Label {
            x: label_x,
            y: BLOCK_Y + TAGS_DY,
            text: modulation,
            face: 0,
            size: 16,
            ink: dim,
        });
        // `codec2 3200`, not `codec2`: the codec's name is the same at every rate, and the
        // rate is the half of it that says what the link can carry.
        let codec_text = if stats.codec_name.is_empty() {
            String::new()
        } else if stats.bitrate_bps == 0 {
            stats.codec_name.clone()
        } else {
            format!("{} {}", stats.codec_name, stats.bitrate_bps)
        };
        let codec = fit(&codec_text, CW / 2 + 2);
        if !codec.is_empty() {
            v.labels.push(Label {
                x: label_right - tw(&codec),
                y: BLOCK_Y + TAGS_DY,
                text: codec,
                face: 0,
                size: 16,
                ink: dim,
            });
        }

        // The number, on its own cells and never cut: a frequency cannot be shortened, so
        // it has to fit by construction. Eight characters (`1020.000`, the widest the
        // tuning allows) is what the cell is measured against.
        let text = format!("{:.3}", f64::from(stats.frequency_hz) / 1e6);
        debug_assert!(
            readout_w(&text) <= CW - 4,
            "the readout is {} wide and the block is {}",
            readout_w(&text),
            CW
        );
        v.glyphs = readout(X + 2, CW - 4, BLOCK_Y + DIGITS_DY, &text, ink);

        // Inside the block, on its last line: the audio level the link is carrying. One
        // scale, following the direction of the traffic, hidden when there is no level at
        // all - a flat bar reads as a dead link rather than as a quiet one.
        let received = self.receiving();
        if level_hidden(stats, keyed, received, &self.level_history) {
            // Nothing heard and nothing left to draw: the line is not on the page at all.
        } else if let Some((_level, direction)) =
            level_line_live(stats, keyed, self.session_alive(), received)
        {
            let bx = if let Some(direction) = direction {
                v.labels.push(Label {
                    x: label_x,
                    y: BLOCK_Y + LEVEL_DY,
                    text: direction.to_owned(),
                    face: 0,
                    size: 16,
                    ink: dim,
                });
                label_x + tw(direction) + 4
            } else {
                label_x
            };
            // No percentage: the graph is the reading, and a number beside it would draw the
            // eye away from the shape - which is what the line is for.
            level_graph(
                &mut v,
                bx,
                BLOCK_Y + LEVEL_DY,
                (label_right - bx).max(0),
                &self.level_history,
                ink,
            );
        }

        // ---- the meters: the radio's readings, under its block ----
        //
        // `RSSI` leads, outside the box: it is a reading of the channel, not of the
        // frequency the box is for, so it belongs with the meters. `SNR` is only there in
        // LoRa - GFSK has no spreading, so the figure the firmware reports is the noise
        // floor and reads as a signal that is not there.
        //
        // Until a packet has arrived neither meter has a reading: every radio figure is a
        // property of the last one received, and the snapshot's zero would otherwise draw as
        // `0 dBm` and `0 dB`, which are real figures - one of a very strong signal.
        let measured = has_measured(stats);
        let mut at = 0;
        self.meter(
            &mut v,
            &mut at,
            "RSSI",
            rssi_reading(stats.rssi).map(|dbm| (format!("{dbm:.0} dBm"), rssi_fraction(dbm))),
        );
        if stats.lora {
            self.meter(
                &mut v,
                &mut at,
                "SNR",
                snr_reading(stats.snr, measured)
                    .map(|db| (format!("{db:.0} dB"), snr_fraction(db))),
            );
        }
        // The layout reserves a fixed number of meter rows, so a third meter would move the
        // settings under a thumb that is already reaching for them.
        debug_assert!(
            at <= METER_ROWS,
            "the page reserves {METER_ROWS} meter rows, drew {at}"
        );

        // ---- the rows a thumb reaches for ----
        v.selected = if self.picking.is_some() {
            -1
        } else {
            self.selected as i32
        };
        for (i, row) in MAIN_ROWS.iter().enumerate() {
            v.rows
                .push(self.setting_line(SETTINGS_Y + i as i32 * ROW_PITCH, *row));
        }

        // ---- the statistics: what the panel can say and not set ----
        v.frames.push(rule(RULE_Y));
        self.statistics_column(
            &mut v,
            STATS_Y,
            self.statistics(),
            STATS_PITCH,
            BRACKET_W + 4,
        );

        v
    }

    /// The setup page: the rows the radio page has no room for, and the readings that
    /// diagnose a link under them.
    fn setup_page(&self) -> View {
        let mut v = View {
            page: 1,
            ..View::default()
        };
        v.labels.push(Label {
            x: X,
            y: TOP + 1,
            text: "Setup".to_owned(),
            face: 0,
            size: 16,
            ink: BLACK,
        });

        // It has rows of its own to stack, so it does not inherit the radio page's grid: the
        // rows start under the title and the page fills down from there.
        v.selected = if self.picking.is_some() {
            -1
        } else {
            self.selected as i32
        };
        for (i, row) in SETTINGS.iter().enumerate() {
            v.rows
                .push(self.setting_line(SETUP_ROWS_Y + i as i32 * ROW_PITCH, *row));
        }

        // The rule closes these rows, not the radio page's block of them.
        let rule_y = SETUP_ROWS_Y + SETTINGS.len() as i32 * ROW_PITCH + 2;
        v.frames.push(rule(rule_y));
        // The readings start under the rule and run the page's full width: this page draws
        // no corner bracket, so nothing stands between the margin and a name.
        self.statistics_column(&mut v, rule_y + 7, self.detail_statistics(), STATS_PITCH, X);

        v
    }

    /// One settings row, in the framework's own shape: a title on the left and a value
    /// chip on the right, with the picked row carrying the chevrons.
    ///
    /// `selected` is the cursor's own row whether or not a picker is open over it. The
    /// chevrons are suppressed while a picker is open - the list is drawn over the chip, so
    /// arrows inside it would be under the frame - but the row is still the picked one.
    fn setting_line(&self, y: i32, row: Row) -> dropdown::Line {
        let cursor = Some(row) == self.row_at_cursor();
        let chevrons = cursor && self.picking.is_none();
        if row == Row::Volume {
            let level = self.stats.volume.min(100) as f32 / 100.0;
            return dropdown::line_in(
                CHIP_W,
                y,
                crate::row_name(row),
                &self.row_value(row),
                Some(level),
                chevrons,
            );
        }
        dropdown::line_in(
            CHIP_W,
            y,
            crate::row_name(row),
            &self.row_value(row),
            None,
            chevrons,
        )
    }

    /// The statistics, as one column down from `y`, from the caller's own left edge.
    ///
    /// `left` is the caller's: the radio page starts past the corner bracket, whose vertical
    /// stroke runs down the same rows, and the setup page starts on the page's own margin
    /// because it draws no bracket. The width runs from there to the right margin, so a
    /// value right-aligned in it lands on the margin the rest of the page uses.
    fn statistics_column(
        &self,
        v: &mut View,
        y: i32,
        rows: Vec<(&'static str, String)>,
        pitch: i32,
        left: i32,
    ) {
        let column_w = RIGHT - left;
        for (i, (name, value)) in rows.into_iter().enumerate() {
            v.stats.push(Stat {
                x: left,
                y: y + i as i32 * pitch,
                w: column_w,
                name: name.to_owned(),
                value,
            });
        }
    }

    /// One meter: its name on the left, its reading on the right, its scale under them.
    ///
    /// `at` is a running count of the meters actually drawn, not the meter's own number:
    /// some of them are hidden depending on the modem, and a fixed index would leave the
    /// gaps where they used to be.
    /// One meter: a name, its reading, and the tick scale under them.
    ///
    /// A meter with no reading says so rather than reporting a zero. The snapshot's default
    /// is `0.0`, which is inside both scales, so a page that has just started - or one whose
    /// modem is wedged - would otherwise print `0 dBm` as though it had measured a very
    /// strong signal. `None` draws a dash in the reading's place and leaves the scale empty,
    /// which is what "nothing yet" looks like.
    fn meter(&self, v: &mut View, at: &mut i32, name: &str, reading: Option<(String, f32)>) {
        let y = METERS_Y + *at * METER_PITCH;
        *at += 1;
        v.labels.push(Label {
            x: X,
            y,
            text: name.to_owned(),
            face: 0,
            size: 16,
            ink: BLACK,
        });
        let (value, fill) = reading.unwrap_or_else(|| (NO_READING.to_owned(), 0.0));
        v.labels.push(Label {
            x: RIGHT - tw(&value),
            y,
            text: value,
            face: 0,
            size: 16,
            ink: BLACK,
        });
        scale(v, X, y + METER_SCALE_DY, CW, fill, BLACK);
    }

    /// The note, as a dialog, when it says something a person has to notice.
    ///
    /// A note that only repeats the row that just moved is noise: the chip already shows it.
    /// What earns a dialog is a failure - a radio that would not take a setting, an audio
    /// device that would not swap.
    fn note_dialog(&self) -> Vec<String> {
        if self.note_failed {
            crate::error_text::wrap_to(&self.note, CW)
        } else {
            Vec::new()
        }
    }
}

/// The hairline that closes a block of rows.
fn rule(y: i32) -> Frame {
    Frame {
        x: X,
        y,
        w: CW,
        h: 1,
        radius: 0,
        fill: DIM,
        stroke: false,
        shadow: false,
    }
}
