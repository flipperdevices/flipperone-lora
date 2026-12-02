use super::*;
use std::time::Duration;

#[test]
fn the_block_shows_the_level_of_the_direction_it_is_going() {
    let mut stats = pttradio_core::link::LinkStats::default();
    stats.levels.capture_peak = 1.0; // 0 dBFS, the top of the bar
    stats.levels.playback_peak = 0.01; // -40 dBFS, a third of it

    // Receiving: the playback level; transmitting: the capture one.
    assert_eq!(view::level_line(&stats, false), (33, "RX"));
    assert_eq!(view::level_line(&stats, true), (100, "TX"));

    // The word is only there while a direction is live.
    assert_eq!(
        view::level_line_live(&stats, true, true, false),
        Some((100, Some("TX"))),
        "the key is down: tx"
    );
    assert_eq!(
        view::level_line_live(&stats, false, true, true),
        Some((33, Some("RX"))),
        "a packet is arriving: rx"
    );
    assert_eq!(
        view::level_line_live(&stats, false, true, false),
        Some((33, None)),
        "between transmissions there is no word, and the line is still drawn"
    );

    // No session at all means no line.
    assert_eq!(
        view::level_line_live(&stats, true, false, false),
        None,
        "no session, no line"
    );
}

#[test]
fn the_line_hides_when_the_graph_has_finished_travelling() {
    let mut stats = pttradio_core::link::LinkStats::default();

    // A history still holding a reading: the line stays even with no signal, so the last of
    // it can scroll out.
    let mut travelling: std::collections::VecDeque<Option<i32>> =
        vec![None, None, Some(40), None].into();
    assert!(
        !view::level_hidden(&stats, false, false, &travelling),
        "a reading is still in the window"
    );

    // Every entry a hole: nothing left to draw.
    travelling.push_back(None);
    let spent: std::collections::VecDeque<Option<i32>> = vec![None; 5].into();
    assert!(
        view::level_hidden(&stats, false, false, &spent),
        "nothing was ever heard: the line goes at once"
    );

    // A signal - a key, a packet, or a level on the air - keeps it, whatever the history says.
    assert!(
        !view::level_hidden(&stats, true, false, &spent),
        "keyed: the line stays"
    );
    assert!(
        !view::level_hidden(&stats, false, true, &spent),
        "receiving: the line stays"
    );
    stats.rssi = -80.0;
    assert!(
        !view::level_hidden(&stats, false, false, &spent),
        "a signal on the air: stays"
    );
}

#[test]
fn the_level_graph_scrolls_right_to_left() {
    let history: std::collections::VecDeque<Option<i32>> = (1..=10).map(Some).collect();
    let mut v = view::View::default();
    view::level_graph(&mut v, 0, 0, 59, &history, view::BLACK);

    assert!(!v.bars.is_empty(), "the graph drew nothing");
    let xs: Vec<i32> = v.bars.iter().map(|b| b.x).collect();
    assert!(
        xs.windows(2).all(|w| w[1] - w[0] == 3),
        "the columns are not one pitch apart: {xs:?}"
    );

    // A short history is anchored to the right: the newest reading is on the graph's last
    // column, and the empty part is on the left, where time has not been recorded yet.
    let last = *v.bars.last().expect("a bar");
    assert_eq!(last.x, 57, "the newest reading is not on the right edge");

    // One more reading: the history grows and the drawn columns grow with it, still ending
    // on the right edge. That is the scroll - a new column appears and every older reading
    // is one pitch further left than it was.
    let mut longer: std::collections::VecDeque<Option<i32>> = history.clone();
    longer.push_back(Some(11));
    let mut after = view::View::default();
    view::level_graph(&mut after, 0, 0, 59, &longer, view::BLACK);
    assert_eq!(
        after.bars.len(),
        v.bars.len() + 1,
        "a new reading is a new column"
    );
    assert_eq!(
        after.bars.last().map(|b| b.x),
        Some(57),
        "still on the right edge"
    );
    // The reading that was newest is now one pitch left of where it was.
    assert_eq!(
        after.bars[v.bars.len() - 1].x,
        v.bars[v.bars.len() - 1].x - 3,
        "the previous newest reading did not move one column left"
    );
}

#[test]
fn the_graph_keeps_the_newest_readings() {
    let history: std::collections::VecDeque<Option<i32>> = (1..=100).map(Some).collect();
    let mut v = view::View::default();
    view::level_graph(&mut v, 0, 0, 59, &history, view::BLACK);
    assert_eq!(v.bars.len(), 20, "twenty columns fit in 59 pixels");
    // The last bar is reading 100, the first is reading 81.
    let tallest = v.bars.last().expect("a bar");
    let shortest = v.bars.first().expect("a bar");
    assert!(
        tallest.h > shortest.h,
        "the newest reading is not the newest"
    );
}

#[test]
fn a_silent_reading_still_draws_a_column() {
    let history: std::collections::VecDeque<Option<i32>> = vec![Some(0), Some(0), Some(0)].into();
    let mut v = view::View::default();
    view::level_graph(&mut v, 0, 0, 40, &history, view::BLACK);
    assert_eq!(v.bars.len(), 3, "three readings, three columns");
    assert!(
        v.bars.iter().all(|b| b.h >= 1),
        "a silent column has no height at all"
    );
}

#[test]
fn the_level_graph_is_one_column_per_reading() {
    let history: std::collections::VecDeque<Option<i32>> = vec![Some(50); 40].into();
    let mut v = view::View::default();
    // 40 columns need 40 * 2 + 39 * 1 = 119 pixels.
    view::level_graph(&mut v, 10, 0, 119, &history, view::BLACK);
    assert_eq!(v.bars.len(), 40, "a column per reading");
    for pair in v.bars.windows(2) {
        assert_eq!(
            pair[1].x - pair[0].x,
            3,
            "the columns are not three pixels apart"
        );
    }
    // 118 is one short, and the graph takes 39 rather than overlapping the last column
    // with its neighbour.
    let mut tight = view::View::default();
    view::level_graph(&mut tight, 10, 0, 118, &history, view::BLACK);
    assert_eq!(
        tight.bars.len(),
        39,
        "a width that cannot hold forty holds thirty-nine"
    );
}

#[test]
fn a_reception_is_held_between_packets() {
    let mut state = app();
    assert!(!state.receiving(), "nothing has been received yet");

    // A packet arrives.
    state.stats.rx_audio_packets += 1;
    state.sample_level();
    assert!(state.receiving(), "a packet starts a reception");

    // Several ticks later - far longer than one packet takes to play - it is still running.
    // The hold is two seconds and a `Lowest` packet is 800 ms, so this is one packet's worth
    // of ticks with no new one.
    state.tick();
    state.tick();
    state.tick();
    assert!(
        state.receiving(),
        "the reception ended before its audio did"
    );

    // And it does end: a reception older than the hold is over. The clock is set back rather
    // than waited on, because the point is the boundary and not the wall clock.
    state.last_rx = Some(Instant::now() - RX_HOLD - Duration::from_millis(1));
    assert!(
        !state.receiving(),
        "a reception older than the hold is over"
    );

    // Nothing ever received: no reception to report.
    let mut idle = app();
    idle.stats.rx_audio_packets = 0;
    idle.last_rx = None;
    assert!(!idle.receiving(), "a page that never received says so");
}

#[test]
fn the_receive_hold_covers_every_mode_packet() {
    for mode in load_table().modes {
        let packet = Duration::from_millis(u64::from(mode.packet_ms()));
        assert!(RX_HOLD >= packet, "{} has a {:?} packet", mode.name, packet);
    }
}
