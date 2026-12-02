use super::*;

#[test]
fn the_page_comes_out_panel_shaped() {
    // The design is 144 by 256, the panel is 256 by 144, and the turn is what makes the
    // difference: a frame of the wrong size would be a page that did not fit.
    let frame = shot("radio", &app());
    assert_eq!(
        frame.len(),
        usize::from(theme::PANEL_W) * usize::from(theme::PANEL_H)
    );
}

#[test]
fn the_page_draws_nothing_in_the_status_bar_it_borrows() {
    // flipctl paints its bar along the page's top edge, so the page must keep out of those
    // rows: ink there would be covered, and a block that started at the token would sit
    // under the battery glyph.
    let page = page_of(&app());
    let strip = ink(
        &page,
        0,
        0,
        flipctl_app::portrait::W,
        flipctl_app::portrait::STRIP,
    );
    assert_eq!(
        strip, 0,
        "the page drew {strip} pixels in the status bar's rows"
    );
}

#[test]
fn the_frequency_block_sits_at_the_top_and_holds_the_number() {
    let state = app();
    let v = state.view();
    let block = v.frames.iter().min_by_key(|f| f.y).expect("the block");
    // Two pixels wider than the content on each side: one for the stroke's own margin, one
    // for the shadow `SelectorFrame` carries inside its bounds. The mock's block runs from
    // column 3 to column 138 with the shadow on 139, and this is the geometry that lands the
    // stroke there rather than a column to the right of it.
    // The mock's block: left stroke on page column 3, right stroke on 139, shadow on 140.
    assert_eq!(block.w, view::CW + 2, "the block spans the content");
    assert_eq!(
        block.x,
        view::X - 1,
        "the block starts one column inside the margin"
    );
    assert_eq!(
        block.x + block.w - 1,
        139,
        "the right stroke lands on the mock's column"
    );
    assert!(
        block.y < flipctl_app::portrait::TOP + 8,
        "the block belongs at the top"
    );

    // The readout is seven cells of the enlargement, and the block has to hold all of them.
    let left = v.glyphs.first().expect("the readout").x;
    let right = v.glyphs.last().expect("the readout").x;
    assert!(
        left >= block.x && right < block.x + block.w,
        "the readout is inside the block"
    );

    let page = page_of(&state);
    let digits = black_ink(&page, block.x + 1, block.y + 12, block.w - 2, 20);
    assert!(
        digits > 200,
        "only {digits} pixels of the readout are inked"
    );
}

#[test]
fn transmitting_inverts_the_block() {
    let state = app();
    let idle = page_of(&state);
    // The block's paper, just inside its border and clear of any glyph.
    let paper = at(&idle, view::X + 1, view::BLOCK_Y + 2);
    assert!(paper > 200, "the idle block is paper, got {paper}");

    state.ptt.store(true, Ordering::SeqCst);
    let keyed = page_of(&state);
    assert!(
        at(&keyed, view::X + 1, view::BLOCK_Y + 2) < 60,
        "a keyed block is inked"
    );
}

#[test]
fn the_volume_row_is_a_level_and_fills_to_it() {
    // The analogue handheld's volume row is a level: its chip fills black to the percentage.
    // Empty and full have to look different, or the row is a chip with a number on it.
    let mut quiet = app();
    quiet.stats.volume = 0;
    let mut loud = app();
    loud.stats.volume = 100;
    let (q, l) = (page_of(&quiet), page_of(&loud));
    let chip_x = view::X + view::CW - CHIP_W;
    // The volume row is the second of the three, and the framework puts a chip two rows under
    // its row's top. The fill is black over the chip's grey ground, so a level is counted in
    // dark pixels: counting "anything that is not paper" would find the grey chip either way
    // and call a level and an empty chip the same thing.
    let chip_y = SETTINGS_Y + view::ROW_PITCH + 2;
    let quiet_ink = black_ink(&q, chip_x, chip_y, CHIP_W, CHIP_H);
    let loud_ink = black_ink(&l, chip_x, chip_y, CHIP_W, CHIP_H);
    assert!(
        loud_ink > quiet_ink + 100,
        "full {loud_ink} against empty {quiet_ink}: the row is not a level"
    );
}

#[test]
fn a_page_with_no_radio_still_draws_everything() {
    // The failure is a dialog over the page, and the page underneath it is still drawn:
    // the rows are a snapshot, not a report on whether the modem answered.
    let state = RadioApp::headless(LinkStats::default(), "the radio refused its configuration");
    let v = state.view();
    assert!(!v.dialog.is_empty());
    assert!(
        !v.glyphs.is_empty(),
        "the frequency is drawn even with no radio"
    );
    assert_eq!(v.rows.len(), MAIN_ROWS.len());
    let _ = shot("no-radio", &state);
}

#[test]
fn every_band_of_the_page_is_actually_drawn() {
    let page = page_of(&app());
    let bands: [(&str, i32, i32); 6] = [
        (
            "the frequency block's tags",
            view::BLOCK_Y,
            view::BLOCK_Y + 8,
        ),
        (
            "the frequency readout",
            view::BLOCK_Y + 10,
            view::BLOCK_Y + 30,
        ),
        // The block's own last line is the level scale, and the readings are under the box.
        (
            "the block's level line",
            view::BLOCK_Y + 38,
            view::BLOCK_Y + view::BLOCK_H,
        ),
        (
            "the meters",
            view::METERS_Y,
            view::METERS_Y + view::METER_ROWS * view::METER_PITCH,
        ),
        (
            "the settings rows",
            SETTINGS_Y,
            SETTINGS_Y + 4 * view::ROW_PITCH,
        ),
        (
            "the statistics",
            view::STATS_Y,
            view::STATS_Y + view::STATS_PITCH + 12,
        ),
    ];
    // The footer is not one of them: the radio page's carries nothing but the menu arrow, and
    // a band with no text in it has no ink of its own to check.
    for (name, y0, y1) in bands {
        let inked = ink(&page, 0, y0, flipctl_app::portrait::W, y1 - y0);
        // The footer is one short word - the preset's name - so it carries less ink than a
        // row of meters. What matters is that it carries some: a band with nothing in it is
        // a container that lost its children.
        assert!(
            inked > 40,
            "{name} drew {inked} pixels between rows {y0} and {y1}"
        );
    }
}

#[test]
fn no_pixel_is_a_grey_the_design_does_not_have() {
    // The panel is 8-bit grey and the design uses a fixed set of tones. Anything between them
    // is the rasteriser covering a pixel in part, which on this panel is a smudge - and it is
    // exactly what a font at the wrong size, or a resampled turn, would look like.
    let allowed = [
        theme::color::WHITE.0,
        theme::color::BLACK.0,
        theme::color::STATUS_DIM.0,
        theme::color::CHIP_FILL.0,
        theme::color::DIVIDER.0,
        // The wash a picker lays over the page: white at `alpha::OVERLAY`, composited by
        // the renderer rather than picked from a token, so the greys it makes are derived
        // from the design tones and are not tones of their own.
        washed(0),
        washed(theme::color::BLACK.0),
        washed(theme::color::STATUS_DIM.0),
        washed(theme::color::CHIP_FILL.0),
        washed(theme::color::DIVIDER.0),
    ];
    let pages: [(&str, RadioApp); 3] = [
        ("radio", app()),
        ("setup", {
            let mut s = app();
            s.key(Key::Run);
            s
        }),
        ("picking", {
            let mut s = app();
            s.table = table_with(&["Lowest", "Low", "Medium"]);
            s.selected = 3; // the preset row
            s.key(Key::Ok);
            s
        }),
    ];
    for (name, state) in pages {
        let frame = shot(name, &state);
        let mut odd: Vec<u8> = frame
            .iter()
            .copied()
            .filter(|v| !allowed.contains(v))
            .collect();
        odd.sort_unstable();
        odd.dedup();
        assert!(
            odd.is_empty(),
            "{name} drew greys the tokens do not have: {odd:?}"
        );
    }
}

#[test]
fn the_page_stays_above_the_soft_row() {
    // The soft row is drawn on the panel's own axis over the page's bottom edge, so nothing of
    // the page may run under it: the frame's last rows belong to the keys.
    let v = app().view();
    let mut last = v.frames.iter().map(|f| f.y + f.h).max().unwrap_or(0);
    for label in &v.labels {
        // A label's ink sits in the 13-row band under its origin, as the panel's font does.
        last = last.max(label.y + 13);
    }
    for g in &v.glyphs {
        last = last.max(g.y + view::READOUT_SIZE);
    }
    for stat in &v.stats {
        last = last.max(stat.y + 13);
    }
    assert!(
        last <= flipctl_app::portrait::BOTTOM,
        "the page's last ink is at {last} and the soft row starts at {}",
        flipctl_app::portrait::BOTTOM
    );
}

#[test]
fn the_setup_page_leaves_the_radio_page_behind() {
    // `page` is one property and two pages' worth of lists: a page that swapped its lists but
    // kept `page` the same would be a page that looked unchanged. Both halves are checked.
    let mut state = app();
    let radio = page_of(&state);
    state.key(Key::Run);
    assert_eq!(state.screen, Screen::Menu);
    let v = state.view();
    assert_eq!(v.page, 1, "the view says which page it is");
    let setup = page_of(&state);
    assert_ne!(
        radio, setup,
        "the Setup page draws the same pixels as the Radio page"
    );

    // The radio page's block is the thing that goes away: the setup page has no frequency.
    assert!(
        !v.rows.iter().any(|r| r.title == "Frequency"),
        "the setup page has no frequency row"
    );
    assert!(v.glyphs.is_empty(), "and no readout");
}

#[test]
fn the_picker_does_not_repeat_the_rows_title() {
    let mut state = app();
    state.table = table_with(&["Lowest", "Low", "Medium", "High"]);
    state.selected = 3; // the preset row
    let row_y = state.view().rows[3].y;
    state.key(Key::Ok);
    let p = state.view().picker.clone().expect("a picker");

    let frame = shot("picker_title", &state);
    let bands = title_bands(&frame, row_y, row_y + 20);
    assert_eq!(
        bands.len(),
        1,
        "the title is drawn as {} bands, not one: {bands:?}",
        bands.len()
    );
    let (top, bottom) = bands[0];
    let drawn = bottom - top + 1;
    // The height of this string's own ink, from the face that draws it: the panel's faces
    // are not full-height, so a cap-height word is shorter than the pixel size.
    let (mut ink_top, mut ink_bottom) = (i32::MAX, i32::MIN);
    flipper_ui::font::TITLE.for_each_pixel(&p.title, 0, 0, |_, y| {
        ink_top = ink_top.min(y);
        ink_bottom = ink_bottom.max(y);
    });
    let glyphs = (ink_bottom - ink_top + 1) as usize;
    assert_eq!(
        drawn, glyphs,
        "the title's ink is {drawn} rows tall and the string is {glyphs}: a second copy is \
         drawn beside the first"
    );
    // And it starts where the row's text starts - the row's own y plus the pad `DropLine`
    // puts above its content, plus the blank rows this string's own glyphs begin with - not
    // at the chip's top, two rows lower.
    let pad = metric::DROP_TOP_PAD as usize;
    assert_eq!(
        top,
        row_y as usize + pad + ink_top as usize,
        "the title's ink starts at {top}, and the row's text at {}",
        row_y as usize + pad
    );
}

#[test]
fn the_codec_and_its_bitrate_are_both_on_the_header() {
    let mut state = app();
    state.stats.codec_name = "codec2".to_owned();
    state.stats.bitrate_bps = 450;

    let page = page_of(&state);
    let width = usize::try_from(flipctl_app::portrait::W).expect("a positive width");
    let top = usize::try_from(view::BLOCK_Y + 3).expect("a positive row");
    // Columns with ink, grouped into cells: a gap of a column or more starts a new one.
    let mut cells: Vec<(usize, usize)> = Vec::new();
    for x in 60..width - 6 {
        let inked = (top..top + 10).any(|y| at(&page, x as i32, y as i32) < 200);
        if !inked {
            continue;
        }
        match cells.last_mut() {
            Some(last) if last.1 + 1 == x => last.1 = x,
            _ => cells.push((x, x)),
        }
    }
    assert_eq!(
        cells.len(),
        9,
        "the header shows {} cells, not 9: {cells:?}",
        cells.len()
    );
    // The space between the two words is wider than the gap between two letters.
    let space = cells
        .windows(2)
        .map(|w| w[1].0 - w[0].1)
        .max()
        .unwrap_or_default();
    assert!(
        (4..=7).contains(&space),
        "the widest gap is {space} columns: the rate is not set apart from the codec"
    );
}

#[test]
fn the_block_corner_is_unbroken() {
    let state = app();
    let block = state
        .view()
        .frames
        .into_iter()
        .min_by_key(|f| f.y)
        .expect("the block");
    let page = page_of(&state);

    // The rightmost and bottommost column and row the block's stroke reaches.
    let inside = |x: i32, y: i32| page[y as usize * 144 + x as usize] < 200;
    let right = (block.x..block.x + block.w + 2)
        .rev()
        .find(|x| inside(*x, block.y + block.h / 2))
        .expect("the right edge");
    let bottom = (block.y..block.y + block.h + 2)
        .rev()
        .find(|y| inside(block.x + block.w / 2, *y))
        .expect("the bottom edge");

    // Every row from the right edge down to the bottom one carries ink, and each row's ink
    // reaches the row below: the diagonal is closed, never a blank row.
    let mut previous: Option<i32> = None;
    for y in (bottom - 5)..bottom {
        let row: Vec<i32> = (right - 6..=right + 1).filter(|x| inside(*x, y)).collect();
        assert!(
            !row.is_empty(),
            "row {y} of the corner has no stroke: {row:?}"
        );
        if let Some(p) = previous {
            assert!(
                row.iter().any(|x| (x - p).abs() <= 1),
                "row {y} is {row:?} and the row above ended at {p}: the corner is broken"
            );
        }
        previous = Some(row[0]);
    }

    // The corner keeps the block's shadow beside it: some row of it carries two strokes.
    let with_shadow = ((bottom - 5)..bottom)
        .filter(|y| (right - 6..=right + 1).filter(|x| inside(*x, *y)).count() >= 2)
        .count();
    assert!(
        with_shadow >= 1,
        "the corner has no shadow beside it: every row there carries a single stroke"
    );

    // And the bottom edge is a run that reaches the corner.
    let run: Vec<i32> = (block.x..=right + 1)
        .filter(|x| inside(*x, bottom))
        .collect();
    assert!(run.len() > 20, "the bottom edge at row {bottom} is {run:?}");
    assert!(
        run.iter().any(|x| (x - (right - 4)).abs() <= 2),
        "the bottom edge does not reach the corner: {run:?}"
    );
}

/// The meters, as pixels: a page that has heard nothing draws a dash where the reading goes
/// and leaves the scale empty, and a page with a reading draws the number.
#[test]
fn the_meters_draw_a_dash_until_they_measure() {
    let mut quiet = RadioApp::headless(live(), "");
    quiet.stats.rx_packets = 0;
    quiet.stats.rx_audio_packets = 0;
    quiet.stats.rx_raw_packets = 0;
    quiet.stats.rssi = 0.0;
    quiet.stats.snr = 0.0;
    quiet.stats.lora = true;
    let meters = (
        view::X,
        view::METERS_Y,
        view::CW,
        view::METER_ROWS * view::METER_PITCH,
    );
    let quiet_px = {
        let page = page_of(&quiet);
        black_ink(&page, meters.0, meters.1, meters.2, meters.3)
    };

    let mut heard = RadioApp::headless(live(), "");
    heard.stats.rx_packets = 9;
    heard.stats.rssi = -72.0;
    heard.stats.snr = 7.5;
    heard.stats.lora = true;
    let heard_px = {
        let page = page_of(&heard);
        black_ink(&page, meters.0, meters.1, meters.2, meters.3)
    };

    assert!(
        heard_px > quiet_px,
        "a reading {heard_px} is not more ink than a dash {quiet_px}"
    );
    let _ = shot("meters-quiet", &quiet);
    let _ = shot("meters-heard", &heard);
}
