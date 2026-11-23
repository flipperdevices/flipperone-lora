use super::*;

#[test]
fn the_meters_stack_without_gaps() {
    let mut state = app();
    // A LoRa link with sound on both sides: every meter shows.
    state.stats.lora = true;
    state.stats.levels.capture_peak = 0.40;
    state.stats.levels.playback_peak = 0.60;
    let v = state.view();
    let names: Vec<&str> = ["RSSI", "Audio in", "Audio out", "SNR"]
        .into_iter()
        .filter(|name| v.labels.iter().any(|l| l.text == *name))
        .collect();
    // The session is not alive in a headless app, so the audio scales stay hidden; RSSI and
    // SNR are the two that do not depend on it.
    assert_eq!(
        names,
        ["RSSI", "SNR"],
        "a headless app has no audio and no levels"
    );

    // Every label that is drawn sits on its own row of the stack, none with a hole above it.
    let mut y = view::METERS_Y;
    for name in &names {
        let found = v.labels.iter().find(|l| l.text == *name).expect("drawn");
        assert_eq!(found.y, y, "{name} is not on the stack's next row");
        y += view::METER_PITCH;
    }
}

#[test]
fn the_snr_meter_is_a_lora_reading() {
    let mut lora = app();
    lora.stats.lora = true;
    assert!(
        lora.view().labels.iter().any(|l| l.text == "SNR"),
        "LoRa shows an SNR"
    );

    let mut gfsk = app();
    gfsk.stats.lora = false;
    assert!(
        !gfsk.view().labels.iter().any(|l| l.text == "SNR"),
        "GFSK must not show one"
    );
}

#[test]
fn the_rssi_meter_is_outside_the_block() {
    let state = app();
    let v = state.view();
    let rssi = v
        .labels
        .iter()
        .find(|l| l.text == "RSSI")
        .expect("an RSSI reading");
    assert!(
        rssi.y >= view::METERS_Y,
        "RSSI is at y={} and the meters start at {}: it is still inside the block",
        rssi.y,
        view::METERS_Y
    );
    // And nothing inside the block carries its name any more.
    let inside = v
        .labels
        .iter()
        .filter(|l| l.y < view::BLOCK_Y + view::BLOCK_H && l.text == "RSSI")
        .count();
    assert_eq!(inside, 0, "the block still says RSSI");
}

#[test]
fn the_settings_rows_are_flipctl_widgets_saying_their_values() {
    let state = app();
    let v = state.view();
    assert_eq!(v.rows.len(), MAIN_ROWS.len());
    for line in &v.rows {
        assert!(
            !line.title.is_empty(),
            "a row without a title is a row with no label"
        );
        assert!(
            flipctl_app::font::tw(&line.value) <= CHIP_W,
            "{:?} does not fit its chip",
            line.value
        );
    }
    assert_eq!(
        v.rows.iter().filter(|l| l.selected).count(),
        1,
        "one row carries the cursor"
    );
    assert!(v.selector.is_some(), "the picked row has a cursor frame");

    // The chips are flipctl's own, so each is a filled rounded box on the right.
    let page = page_of(&state);
    // The framework's `DropLine` puts its chip two rows under the row's top, `drop_top_pad`
    // deep, and it is `drop_chip_h` tall.
    let chip_x = view::X + view::CW - CHIP_W;
    let chip_y = SETTINGS_Y + 2;
    let filled = ink(&page, chip_x, chip_y, CHIP_W, CHIP_H);
    assert!(filled > 100, "the first row's chip drew {filled} pixels");
}

/// The setup page's readings: one column, under the rule that closes the settings, running
/// the page's full width and ending clear of its bottom edge.
#[test]
fn the_setup_page_lays_its_readings_out_as_one_column() {
    let mut state = app();
    state.key(Key::Run);
    let v = state.view();
    let listed = state.detail_statistics().len();
    assert_eq!(
        v.stats.len(),
        listed,
        "the page draws {} of {listed} readings",
        v.stats.len()
    );

    // One column: one left edge, one width, and each line a pitch under the one before. This
    // page draws no corner bracket, so the column starts on the page's own margin rather
    // than past a stroke, and runs the page's full content width.
    let x = v.stats[0].x;
    assert_eq!(
        x,
        view::X,
        "the column starts at x={x}, not on the page's margin"
    );
    for (i, stat) in v.stats.iter().enumerate() {
        assert_eq!(
            stat.x, x,
            "row {i} is at x={} and the column starts at {x}",
            stat.x
        );
        assert_eq!(
            stat.w,
            view::CW,
            "row {i} is {} wide of the page's {}",
            stat.w,
            view::CW
        );
        assert_eq!(
            stat.y,
            v.stats[0].y + i as i32 * view::STATS_PITCH,
            "row {i} is off the column's pitch"
        );
    }

    // The block hangs under the rule that closes the settings, and ends with paper under it
    // rather than against the page's bottom edge.
    let rule = v
        .frames
        .iter()
        .map(|f| f.y)
        .max()
        .expect("the rule under the settings");
    let first = v.stats.iter().map(|s| s.y).min().expect("statistics");
    assert!(
        first > rule && first - rule < 20,
        "the readings start at {first}, {} rows under the rule at {rule}",
        first - rule
    );
    let last = v.stats.iter().map(|s| s.y).max().expect("statistics");
    assert!(
        last + view::LINE_H < H - view::BOTTOM_MARGIN,
        "the last reading ends on {}, past the page's margin",
        last + view::LINE_H
    );
}

#[test]
fn the_setup_page_has_the_rows_the_radio_page_has_no_room_for() {
    let mut state = app();
    state.key(Key::Run);
    assert_eq!(state.screen, Screen::Menu);
    let v = state.view();
    let titles: Vec<&str> = v.rows.iter().map(|r| r.title.as_str()).collect();
    // Power is on the radio page: it is the setting a transmission is made with.
    assert_eq!(titles, ["Audio DSP", "Audio in", "Audio out"]);

    let page = page_of(&state);
    assert!(
        black_ink(&page, view::X, view::TOP, view::tw("Setup"), 12) > 10,
        "not drawn"
    );
    let _ = shot("setup", &state);
}

#[test]
fn a_dialog_is_for_a_failure_and_not_for_a_row_that_moved() {
    let mut state = app();
    state.key(Key::Right);
    assert!(
        state.view().dialog.is_empty(),
        "a value that moved is not an error"
    );

    state.fail("the radio would not take 869.0000 MHz".to_owned());
    let dialog = state.view().dialog;
    assert!(!dialog.is_empty(), "a failure is not silent");
    assert!(
        dialog.iter().all(|line| view::tw(line) <= view::CW),
        "a dialog line is wider than the page"
    );
}

#[test]
fn the_selector_frame_is_centred_on_its_row() {
    let mut state = app();
    for _ in 0..3 {
        let row = state
            .view()
            .rows
            .iter()
            .find(|r| r.selected)
            .cloned()
            .expect("a row");
        let sel = state.view().selector.expect("a selector");
        assert_eq!(sel.y, row.y, "the frame's top is the row's top");
        // The chip is 11 tall inside a 15-tall frame, so 2 above and 2 below.
        let above = CHIP_H_ROW;
        let below = sel.y + sel.h - (row.y + above + 11);
        assert_eq!(above, below, "the row sits evenly in its frame");
        state.key(Key::Down);
    }
}

#[test]
fn every_picker_fits_the_page() {
    let mut state = app();
    // The most options any picker here can hold: the tallest thing the page draws.
    state.table = table_with(&["Lowest", "Low", "Medium", "High", "Highest"]);
    let mut checked = 0;
    for row in 0..state.view().rows.len() {
        state.selected = row;
        state.key(Key::Ok);
        let Some(p) = state.view().picker else {
            continue;
        };
        checked += 1;
        let name = row_name(state.rows()[row]);
        assert!(
            p.y >= 0,
            "{name}: the picker starts above the page at {}",
            p.y
        );
        assert!(
            p.y + p.h <= H - 1,
            "{name}: the picker runs to {}, past the page's {}",
            p.y + p.h,
            H - 1
        );
        assert!(
            p.x >= 0,
            "{name}: the picker starts left of the page at {}",
            p.x
        );
        assert!(
            p.x + p.w <= W,
            "{name}: the picker runs to {}, past the page's {W}",
            p.x + p.w
        );
        state.key(Key::Escape);
    }
    assert_eq!(checked, 1, "exactly the mode row opens a picker here");
}

#[test]
fn the_picker_starts_where_its_chip_starts() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium"]);
    state.selected = 3; // the preset row
    state.key(Key::Ok);
    let p = state.view().picker.expect("a picker");
    // The chip's left edge is `DropLine`'s: the page's right edge, less the padding a chip
    // keeps from it, less the chip itself. Worked out from *this* page, not the panel: the
    // page is 144 wide here and 256 on the panel, and the two chips are six pixels apart.
    let chip_x = flipctl_app::dropdown::chip_x_in(W, CHIP_W);
    assert_eq!(p.x, chip_x, "the picker's left edge is the chip's");
    assert_ne!(
        p.x,
        metric::DROP_CHIP_PAD_R as i32 + 66,
        "the panel's chip is six pixels to the left"
    );
}

/// The picker's title does not move when the list opens, measured on the page.
///
/// The Preset row is the last on the radio page, and a five-option list is a row taller
/// than the space left below it, so the frame shifts up a pixel. The title is drawn again
/// over the wash to keep it black, and while it was placed at the frame's top the word
/// jumped up by that pixel the moment the list opened - on this page and not on Setup,
/// whose rows have room below them.
///
/// Asserted on the rendered page, not on the numbers: the numbers can say `title_y` is
/// right while the markup still draws `view.y`, which is exactly how this was missed.
#[test]
fn the_picker_title_stays_on_its_row_when_the_frame_moves() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium", "High", "Highest"]);
    state.selected = 3; // the Preset row, the page's last

    // From the row's own ink down. `182` is the selector frame's top stroke, which a
    // closed page draws and an open picker replaces with its own, so including it would
    // compare a border with a border rather than the word with itself.
    let closed = page_of(&state);
    let before = title_rows(&closed, 185, 196);
    assert!(!before.is_empty(), "the row's title is not drawn at all");

    state.key(Key::Ok);
    let p = state.view().picker.expect("a picker");
    assert!(
        p.y < 184,
        "the frame did not need to shift, so there is nothing to survive"
    );

    let opened = page_of(&state);
    let after = title_rows(&opened, 185, 196);
    assert_eq!(
        before, after,
        "the title moved when the list opened: rows {before:?} -> {after:?}"
    );
}

/// The rows in a band that carry dark ink in the title's columns.
fn title_rows(page: &[u8], from: i32, to: i32) -> Vec<i32> {
    (from..to)
        .filter(|&y| (6..50).any(|x| at(page, x, y) < 128))
        .collect()
}

#[test]
fn the_setup_page_starts_its_rows_under_the_title() {
    let mut state = app();
    state.key(Key::Run);
    assert_eq!(state.screen, Screen::Menu);
    let v = state.view();
    let first = v.rows.first().expect("a row").y;
    let title = v
        .labels
        .iter()
        .find(|l| l.text == "Setup")
        .expect("the title");
    // The gap is a title's height plus a little air, not the radio page's block and meters.
    let gap = first - (title.y + 13);
    assert!(
        (0..=16).contains(&gap),
        "the first row is {gap}px below the title, which leaves the page's top empty"
    );
    assert!(
        first < SETTINGS_Y,
        "the setup page's rows start at {first}, on the radio page's grid ({SETTINGS_Y})"
    );
}

#[test]
fn the_dialog_fits_inside_the_page() {
    let mut state = app();
    state.fail("audio: only one device on this host".to_owned());
    let v = state.view();
    assert!(!v.dialog.is_empty(), "the failure earned a dialog");

    assert!(v.dialog_x >= 0, "the frame starts left of the page");
    assert!(
        v.dialog_x + v.dialog_w <= W,
        "the frame ends at {}, past the page's {W}",
        v.dialog_x + v.dialog_w
    );
    assert_eq!(
        v.dialog_w,
        W - 2 * v.dialog_x,
        "the frame is centred: equal margins on both sides"
    );
    // Every line fits the width its own frame leaves, measured in the face that draws it.
    for line in &v.dialog {
        let w = flipctl_app::font::tw(line);
        assert!(
            w <= v.dialog_w,
            "the line {line:?} is {w} wide in a {}px frame",
            v.dialog_w
        );
    }
}

#[test]
fn the_dialog_fits_between_the_bar_and_the_footer() {
    let mut state = app();
    // A failure long enough to be cut to the dialog's line count.
    state.fail(
        "the radio will not take this frequency: the modem answered with an error".to_owned(),
    );
    let v = state.view();
    let box_h = 24 + v.dialog.len() as i32 * 11;
    assert!(v.dialog_y >= TOP, "the frame starts under the status strip");
    assert!(v.dialog_y + box_h <= H, "and ends inside the page");
}

#[test]
fn no_statistic_runs_into_the_next_column() {
    let mut state = app();
    for screen in [Screen::Main, Screen::Menu] {
        state.screen = screen;
        let v = state.view();
        let stats = &v.stats;
        assert!(!stats.is_empty(), "{screen:?}: the page has statistics");
        for s in stats {
            let name_w = flipctl_app::font::tw(&s.name);
            let value_w = flipctl_app::font::tw(&s.value);
            assert!(
                name_w + value_w + 4 <= s.w,
                "{screen:?}: {:?} {:?} needs {} of a {}px column",
                s.name,
                s.value,
                name_w + value_w,
                s.w
            );
            assert!(
                s.x >= view::X,
                "{screen:?}: {:?} starts left of the margin",
                s.name
            );
            assert!(
                s.x + s.w <= view::RIGHT + 1,
                "{screen:?}: {:?} runs past the page's right margin",
                s.name
            );
        }
        // Columns on the same line do not touch: every stat starts at or after the end of
        // the one before it on its own row.
        for pair in stats.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.y == b.y {
                assert!(
                    a.x + a.w <= b.x,
                    "{screen:?}: {:?} ends at {} but {:?} starts at {}",
                    a.name,
                    a.x + a.w,
                    b.name,
                    b.x
                );
            }
        }
    }
}

#[test]
fn the_radio_page_statistics_take_the_full_width() {
    let state = app();
    let v = state.view();
    assert_eq!(
        v.stats.len(),
        3,
        "three lines: transmit, receive and what was lost"
    );
    let names: Vec<&str> = v.stats.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["TX packets", "RX packets", "Lost"]);
    // One column: every line shares an x, and they stack.
    assert_eq!(v.stats[0].x, v.stats[1].x, "one column means one left edge");
    assert_eq!(v.stats[1].x, v.stats[2].x, "and the third shares it");
    assert!(
        v.stats[1].y > v.stats[0].y,
        "and each line is under the one before"
    );
    // From just past the menu bracket to the page's right margin.
    assert_eq!(
        v.stats[0].x,
        view::BRACKET_W + 4,
        "the column starts clear of the bracket"
    );
    assert_eq!(
        v.stats[0].x + v.stats[0].w,
        view::RIGHT,
        "and ends on the right margin"
    );
    // Far wider than the half it had: the whole page less the bracket.
    assert!(
        v.stats[0].w > view::CW * 3 / 4,
        "the column is {} of {}, and half was {}",
        v.stats[0].w,
        view::CW,
        view::CW / 2
    );
}

#[test]
fn the_setup_page_shows_the_counters_that_diagnose_the_link() {
    let mut state = app();
    state.stats.freq_error_hz = -120;
    state.stats.rx_crc = 2;
    state.stats.rx_header_errors = 1;
    state.stats.tx_airtime_ms = 762.4;
    state.stats.tx_queue = 3;
    state.stats.tx_queue_max = 8;
    state.stats.jitter_ms = 42.0;
    state.stats.underruns = 5;
    state.stats.usb_tx = 1204;
    state.stats.usb_rx = 1180;
    state.stats.usb_crc = 6;
    state.key(Key::Run);
    let v = state.view();

    let names: Vec<&str> = v.stats.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Freq error",
            "RX errors",
            "Airtime",
            "Queue",
            "Jitter",
            "Underruns",
            "USB"
        ],
        "the page's readings, in order"
    );

    // And the values are the counters, not just the names of them.
    let value = |name: &str| -> String {
        v.stats
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.value.clone())
            .unwrap_or_default()
    };
    assert_eq!(
        value("Freq error"),
        "-120 Hz",
        "a tuning error keeps its sign"
    );
    assert_eq!(value("RX errors"), "CRC 2  header 1");
    assert_eq!(value("Airtime"), "762.4 ms");
    assert_eq!(value("Queue"), "3/8");
    assert_eq!(value("Jitter"), "42 ms");
    assert_eq!(value("Underruns"), "5");
    assert_eq!(value("USB"), "tx 1204  rx 1180  crc 6");
}

#[test]
fn neither_page_reaches_the_soft_row() {
    // The soft row is drawn over the page's bottom edge, so the last row of ink on either
    // page has to stop above it. The footer that used to sit here is gone: both pages say
    // what they are set to in the rows themselves.
    for screen in [Screen::Main, Screen::Menu] {
        let mut state = app();
        if screen == Screen::Menu {
            state.key(Key::Run);
        }
        let v = state.view();
        let bottom = v
            .stats
            .iter()
            .map(|s| s.y + view::LINE_H)
            .chain(v.labels.iter().map(|l| l.y + view::LINE_H))
            .max()
            .expect("statistics on both pages");
        assert!(
            bottom <= flipctl_app::portrait::BOTTOM,
            "{screen:?}: the last ink is at {bottom} and the soft row starts at {}",
            flipctl_app::portrait::BOTTOM
        );
    }
}

#[test]
fn the_block_labels_are_both_dim() {
    let mut state = app();
    state.stats.mode_description = "LoRa 62.5 kHz".to_owned();
    state.stats.codec_name = "codec2".to_owned();
    let v = state.view();
    let top: Vec<&view::Label> = v
        .labels
        .iter()
        .filter(|l| l.y == view::BLOCK_Y + 3)
        .collect();
    let modulation = top.iter().find(|l| l.text == "LoRa").expect("modulation");
    let codec = top.iter().find(|l| l.text == "codec2").expect("codec");
    assert_eq!(modulation.ink, view::DIM, "the modulation is not dim");
    assert_eq!(codec.ink, view::DIM, "the codec is not dim");
}

#[test]
fn the_block_names_the_modulation_and_the_codec() {
    let mut state = app();
    state.stats.mode_description = "LoRa 62.5 kHz".to_owned();
    state.stats.codec_name = "codec2".to_owned();
    let v = state.view();
    let top = v
        .labels
        .iter()
        .filter(|l| l.y == view::BLOCK_Y + 3)
        .collect::<Vec<_>>();
    let texts: Vec<&str> = top.iter().map(|l| l.text.as_str()).collect();
    assert!(
        !texts.contains(&"VFO"),
        "\"VFO\" is still on the block: {texts:?}"
    );
    assert!(
        texts.contains(&"LoRa"),
        "the modulation is on the top line: {texts:?}"
    );
    assert!(texts.contains(&"codec2"), "and the codec: {texts:?}");
    // The two are the block's own two ends, not stacked.
    let lora = top.iter().find(|l| l.text == "LoRa").expect("modulation");
    let codec = top.iter().find(|l| l.text == "codec2").expect("codec");
    assert!(lora.x < codec.x, "the modulation is left of the codec");
    assert_eq!(lora.y, codec.y, "on one line");
}

#[test]
fn transmit_power_is_on_the_radio_page() {
    let mut state = app();
    let titles: Vec<String> = state.view().rows.iter().map(|r| r.title.clone()).collect();
    assert!(
        titles.contains(&"Power".to_owned()),
        "the radio page has the power row: {titles:?}"
    );
    assert_eq!(
        state.rows()[2],
        Row::Power,
        "and it sits third, under the volume"
    );

    state.key(Key::Run);
    let setup: Vec<String> = state.view().rows.iter().map(|r| r.title.clone()).collect();
    assert!(
        !setup.contains(&"Power".to_owned()),
        "the setup page repeats it: {setup:?}"
    );
}

#[test]
fn the_menu_arrow_is_drawn_where_there_is_a_menu() {
    let mut state = app();
    assert!(
        state.view().menu_hint,
        "the radio page has a setup page above it"
    );
    state.key(Key::Run);
    assert!(
        !state.view().menu_hint,
        "the setup page has no menu above it"
    );
    state.key(Key::Escape);
    assert!(
        state.view().menu_hint,
        "and it comes back with the radio page"
    );

    // Not over a dialog or a picker: the arrow names a key whose press would go to them.
    state.fail("audio: only one device on this host".to_owned());
    assert!(!state.view().menu_hint, "no arrow over a dialog");
    state.key(Key::Ok);
    state.table = table_with(&["Lowest", "Low"]);
    state.selected = 3;
    state.key(Key::Ok);
    assert!(state.picking.is_some());
    assert!(!state.view().menu_hint, "no arrow over a picker");
}

#[test]
fn the_codec_label_carries_its_bitrate() {
    let mut state = app();
    state.stats.codec_name = "codec2".to_owned();
    state.stats.bitrate_bps = 3200;
    let v = state.view();
    let top: Vec<&str> = v
        .labels
        .iter()
        .filter(|l| l.y == view::BLOCK_Y + 3)
        .map(|l| l.text.as_str())
        .collect();
    assert!(top.contains(&"codec2 3200"), "the codec line is {top:?}");

    // No bitrate known: the name alone, rather than a trailing zero.
    state.stats.bitrate_bps = 0;
    let v = state.view();
    let top: Vec<&str> = v
        .labels
        .iter()
        .filter(|l| l.y == view::BLOCK_Y + 3)
        .map(|l| l.text.as_str())
        .collect();
    assert!(top.contains(&"codec2"), "the codec line is {top:?}");
}

#[test]
fn the_block_does_not_name_the_preset() {
    let state = app();
    let v = state.view();
    let inside: Vec<&str> = v
        .labels
        .iter()
        .filter(|l| l.y >= view::BLOCK_Y && l.y < view::BLOCK_Y + view::BLOCK_H)
        .map(|l| l.text.as_str())
        .collect();
    let preset = state.mode_name();
    assert!(
        !inside.contains(&preset.as_str()),
        "the block still says {preset:?}: {inside:?}"
    );
}

#[test]
fn the_settings_stay_put_when_the_modem_changes() {
    let mut lora = app();
    lora.stats.lora = true;
    let mut gfsk = app();
    gfsk.stats.lora = false;

    let rows_of = |state: &RadioApp| -> Vec<(i32, String)> {
        state
            .view()
            .rows
            .iter()
            .map(|r| (r.y, r.title.clone()))
            .collect()
    };
    assert_eq!(
        rows_of(&lora),
        rows_of(&gfsk),
        "the settings rows moved when the modulation changed"
    );

    // And the statistics and the rule under them, too.
    let v_lora = lora.view();
    let v_gfsk = gfsk.view();
    let rule = |v: &view::View| {
        v.frames
            .iter()
            .filter(|f| f.h == 1)
            .map(|f| f.y)
            .collect::<Vec<_>>()
    };
    assert_eq!(rule(&v_lora), rule(&v_gfsk), "the rule moved");
    let stats = |v: &view::View| {
        v.labels
            .iter()
            .filter(|l| l.y >= view::STATS_Y)
            .map(|l| l.y)
            .collect::<Vec<_>>()
    };
    assert_eq!(stats(&v_lora), stats(&v_gfsk), "the statistics moved");
}

#[test]
fn the_level_graph_turns_white_with_the_block() {
    for (keyed, expected) in [(false, view::BLACK), (true, view::WHITE)] {
        let mut state = app();
        state.pretend_alive = true;
        state.stats.lora = true;
        state.last_rx = Some(Instant::now());
        state.level_history.push_back(Some(50));
        state.ptt.store(keyed, Ordering::SeqCst);
        let v = state.view();
        let bar = v.bars.first().expect("the block has a level graph");
        assert_eq!(bar.ink, expected);
        for meter in v.scales.iter().filter(|s| s.y >= view::METERS_Y) {
            assert_eq!(meter.ink, view::BLACK);
        }
    }
}

#[test]
fn an_audio_row_shows_the_device_name_not_its_id() {
    // The fallback, which is what the page has when the host does not list the device.
    let id = "bluez_output.54_55_D5_D4_41_F3.1";
    let shown = view::device_label(id, None);
    assert!(!shown.is_empty(), "a row with a device is not blank");
    assert_ne!(
        shown, "1",
        "the row says {shown:?}: that is the id cut at its last dot"
    );
    assert!(
        shown.chars().count() > 6,
        "the row says {shown:?}, which names nothing"
    );

    // And when the host knows the device, the name is what gets cut, not the id.
    //
    // The chip is 62 px wide, so a 102-px name cannot fit whole: the row shows its beginning
    // with `..`, which still says which device it is. Cutting the id instead would say `1`.
    let named = view::device_label(id, Some("HUAWEI FreeBuds Pro 2".to_owned()));
    assert!(
        named.starts_with("HUAWEI"),
        "the row says {named:?}: that is not the device's name"
    );
    assert!(!named.contains("54_55"), "the row fell back to the id");
    assert!(
        named.ends_with(".."),
        "a name too wide for the chip is marked cut: {named:?}"
    );
}

#[test]
fn a_meters_marks_keep_clear_of_its_text() {
    // A name's ink is seven rows tall from its own row; a tick is three, upward from the line.
    const TEXT_ROWS: i32 = 7;
    const TICK_ROWS: i32 = 3;
    // At least a whole row of paper between them: one row is the minimum that reads as a gap
    // on this panel, and nine - the value this replaced - left none at all.
    assert!(
        view::METER_SCALE_DY >= TEXT_ROWS + 3,
        "the scale starts {} rows under the name, and the text alone is {TEXT_ROWS}: \
         no paper is left between them",
        view::METER_SCALE_DY
    );
    // And the marks stay off the next meter's name.
    assert!(
        view::METER_SCALE_DY + TICK_ROWS <= view::METER_PITCH - 2,
        "the marks end {} rows in, and the next name starts at {}",
        view::METER_SCALE_DY + TICK_ROWS,
        view::METER_PITCH
    );
}

#[test]
fn every_meter_has_its_own_bar() {
    let mut state = app();
    state.pretend_alive = true;
    state.stats.lora = true;
    state.stats.rssi = -72.0;
    state.stats.snr = 8.0;
    let v = state.view();

    let bars: Vec<&view::Scale> = v
        .scales
        .iter()
        .filter(|s| s.y >= view::METERS_Y && s.y < view::SETTINGS_Y)
        .collect();
    assert_eq!(bars.len(), 2, "two meters, two bars");

    for bar in &bars {
        assert!(bar.w > 100, "a bar spans the row: {}", bar.w);
        assert!(bar.filled > 0, "a meter with a reading has a filled bar");
        assert!(
            bar.filled < bar.w,
            "and a dim rest, so the scale reaches the end"
        );
    }
    assert_ne!(
        bars[0].filled, bars[1].filled,
        "the two readings are different, so the bars are filled differently"
    );
}

#[test]
fn the_statistics_keep_clear_of_the_menu_bracket() {
    let state = app();
    let v = state.view();
    for stat in &v.stats {
        assert!(
            stat.x >= view::BRACKET_W + 4,
            "{} starts at x={}, inside the bracket's {} pixels",
            stat.name,
            stat.x,
            view::BRACKET_W
        );
    }
    // And the whole column still reaches the right margin.
    for stat in &v.stats {
        assert_eq!(
            stat.x + stat.w,
            view::RIGHT,
            "{} does not reach the right margin",
            stat.name
        );
    }
}

#[test]
fn the_settings_and_statistics_hang_off_the_bottom() {
    let mut state = app();
    state.stats.lora = true;
    state.pretend_alive = true;
    let v = state.view();

    // The last statistics line leaves a small margin, not a strip.
    let last_ink = v.stats.iter().map(|s| s.y).max().expect("statistics") + view::LINE_H;
    let margin = flipctl_app::portrait::H - last_ink;
    assert!(
        (2..=6).contains(&margin),
        "the page keeps {margin} rows under its last line, and it should be a small margin"
    );

    // And the field is above the settings, between them and the SNR bar.
    let snr_bar_end = view::METERS_Y + view::METER_PITCH + view::METER_SCALE_DY + 3;
    assert!(
        view::SETTINGS_Y - snr_bar_end >= 12,
        "the field between the SNR bar ({snr_bar_end}) and the settings ({}) is only {} rows",
        view::SETTINGS_Y,
        view::SETTINGS_Y - snr_bar_end
    );
}
