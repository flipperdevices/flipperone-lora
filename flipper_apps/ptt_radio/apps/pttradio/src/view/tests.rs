use super::*;
use crate::tests::live;
use crate::RadioApp;
use flipctl_app::portrait::{H, STRIP};

/// The panel's rows, top to bottom: below the status strip, and the last line's ink
/// still inside the page.
#[test]
fn the_page_stacks_below_the_status_bar_and_above_its_last_row() {
    assert_eq!(TOP, STRIP + 1);
    assert!(BLOCK_Y > TOP, "the block starts under the bar");
    assert!(
        STATS_Y + (STATS_LINES - 1) * STATS_PITCH + LINE_H <= H,
        "the last statistics line ends past the page"
    );
}

#[test]
fn the_block_holds_the_widest_readout_it_can_be_asked_for() {
    // `1020.000` is the widest frequency the tuning allows, and the readout is never
    // cut, so the cell is measured against it rather than against a typical one.
    let widest = "1020.000";
    assert!(
        readout_w(widest) <= CW - 4,
        "{widest} is {} wide in a {} block",
        readout_w(widest),
        CW - 4
    );
}

#[test]
fn every_readout_character_stands_on_one_cell() {
    // The point of the cells: the face's `1` is half the width of its `0`, so a single
    // string would ripple as the frequency changes.
    assert_eq!(
        readout_w("111"),
        readout_w("888"),
        "a narrow digit is not narrower"
    );
    assert_eq!(readout_w("868.300"), 7 * cell() - 1);
}

#[test]
fn a_readout_is_centred_in_its_block() {
    let glyphs = readout(X, CW, 0, "868.300", BLACK);
    let left = glyphs.first().unwrap().x - X;
    let right = X + CW - (glyphs.last().unwrap().x + cell() - 1);
    assert!((left - right).abs() <= 1, "left {left}, right {right}");
}

#[test]
fn a_scale_fills_from_the_left_and_never_past_its_end() {
    let mut v = View::default();
    scale(&mut v, 10, 20, 60, 0.5, BLACK);
    let bar = &v.scales[0];
    assert_eq!(bar.filled, 30, "half of sixty");
    assert_eq!(bar.x, 10);
    assert_eq!(bar.w, 60, "the rest of the bar still reaches the row's end");

    // A fraction over one is a full bar, not a panic or an overflow.
    let mut full = View::default();
    scale(&mut full, 0, 0, 60, 4.0, BLACK);
    assert_eq!(
        full.scales[0].filled, 60,
        "a fraction over one fills the bar"
    );

    // A fraction under zero is an empty bar.
    let mut none = View::default();
    scale(&mut none, 0, 0, 60, -3.0, BLACK);
    assert_eq!(none.scales[0].filled, 0);

    // A reading that rounds to nothing still shows: a measurable level that draws nothing
    // reads as a dead meter.
    let mut tiny = View::default();
    scale(&mut tiny, 0, 0, 135, 0.001, BLACK);
    assert_eq!(tiny.scales[0].filled, 2, "a small reading still shows");
}

/// Every scale spans the full width of its row, whatever part of it is filled.
///
/// The bar's dim rest is what carries the scale to the end: with only the filled part
/// drawn, a quiet meter looked like a short line that stopped in the middle of the page
/// instead of a scale that had barely been reached.
#[test]
fn a_scale_reaches_the_end_of_its_row() {
    let mut v = View::default();
    scale(&mut v, 4, 10, 135, 0.2, BLACK);
    scale(&mut v, 4, 30, 135, 1.0, BLACK);
    for sc in &v.scales {
        assert_eq!(sc.x + sc.w, 139, "the bar ends at the row's right edge");
        assert!(sc.filled <= sc.w, "the fill never runs past the bar");
    }
    assert_eq!(v.scales[1].filled, 135, "a full reading fills every pixel");
}

#[test]
fn the_meters_stand_clear_of_each_other() {
    // A scale's ticks rise three rows from its own line, and the next meter's name sits
    // one pitch down: if the pitch ever shrank, a scale would cross the name under it.
    assert!(METER_PITCH > METER_SCALE_DY + 4);
    // The layout reserves every meter row, so the last scale sits under the last reserved
    // name whatever the modem is - and the settings never start on top of it.
    assert!(
        SETTINGS_Y > METERS_Y + (METER_ROWS - 1) * METER_PITCH + METER_SCALE_DY + 4,
        "the settings rows start at {SETTINGS_Y}, on the last scale"
    );
}

#[test]
fn a_reading_is_a_fraction_of_its_own_scale() {
    assert_eq!(rssi_fraction(-120.0), 0.0);
    assert_eq!(rssi_fraction(-30.0), 1.0);
    assert_eq!(
        rssi_fraction(f32::NAN),
        0.0,
        "a missing reading is empty, not full"
    );
    assert!(snr_fraction(3.0) > 0.0 && snr_fraction(3.0) < 1.0);
    assert_eq!(snr_fraction(-40.0), 0.0);
}

/// The snapshot's default is a zero, and a zero is not a reading: it is louder than any
/// signal the modem reports, so drawing it would claim a very strong one.
#[test]
fn a_meter_with_no_reading_says_so() {
    assert_eq!(rssi_reading(0.0), None, "a fresh snapshot is not 0 dBm");
    assert_eq!(
        rssi_reading(f32::NAN),
        None,
        "a missing reading is not a reading"
    );
    assert_eq!(rssi_reading(-72.0), Some(-72.0));
    assert_eq!(
        rssi_reading(-120.0),
        Some(-120.0),
        "the quietest real reading counts"
    );

    // SNR straddles zero, so its value cannot say whether it was measured: the count of
    // received packets has to, or a quiet link and a fresh snapshot look alike.
    assert_eq!(
        snr_reading(0.0, true),
        Some(0.0),
        "0 dB on a link that has received is real"
    );
    assert_eq!(
        snr_reading(0.0, false),
        None,
        "0 dB before any packet is the default"
    );
    assert_eq!(snr_reading(7.5, false), None, "and so is any other value");
    assert_eq!(snr_reading(f32::NAN, true), None);
}

/// Nothing received yet means nothing measured: the page says so instead of zeroes.
#[test]
fn a_page_that_has_heard_nothing_has_no_readings() {
    let mut fresh = RadioApp::headless(live(), "");
    fresh.stats.rx_packets = 0;
    fresh.stats.rx_audio_packets = 0;
    fresh.stats.rx_raw_packets = 0;
    fresh.stats.rssi = 0.0;
    fresh.stats.snr = 0.0;
    fresh.stats.lora = true;
    assert!(
        !has_measured(&fresh.stats),
        "a fresh snapshot has received nothing"
    );

    // A link that has received is one that has measured, even at a zero SNR.
    let mut heard = RadioApp::headless(live(), "");
    heard.stats.rx_packets = 1;
    heard.stats.snr = 0.0;
    assert!(has_measured(&heard.stats), "one packet is one measurement");
    assert_eq!(
        snr_reading(heard.stats.snr, has_measured(&heard.stats)),
        Some(0.0),
        "and 0 dB on such a link is a reading"
    );
}

/// A page with no reading draws a dash and an empty scale, not a zero and a filled one.
#[test]
fn the_metres_say_nothing_until_they_have_measured() {
    let mut state = RadioApp::headless(live(), "");
    state.stats.rx_packets = 0;
    state.stats.rx_audio_packets = 0;
    state.stats.rx_raw_packets = 0;
    state.stats.rssi = 0.0;
    state.stats.snr = 0.0;
    state.stats.lora = true;
    let v = state.view();

    let reading = |name: &str| {
        let label = v
            .labels
            .iter()
            .find(|l| l.text == name)
            .expect("the meter's name");
        // The reading is the label on the same row, to the right of the name.
        v.labels
            .iter()
            .find(|l| l.y == label.y && l.x > label.x && l.text != name)
            .map(|l| l.text.clone())
            .expect("the meter's reading")
    };
    assert_eq!(
        reading("RSSI"),
        NO_READING,
        "RSSI has not measured anything"
    );
    assert_eq!(reading("SNR"), NO_READING, "and neither has SNR");

    // And the scale under each is empty rather than half full: a zero would fill it.
    for bar in &v.scales {
        assert_eq!(bar.filled, 0, "a scale with no reading is empty");
    }
}
