//! The block's level line: which reading it shows, and when it is not drawn at all.

use std::collections::VecDeque;

use pttradio_core::LinkStats;

/// The audio level the block's last line carries, and which side it came from.
///
/// One scale that follows the direction of the traffic: on receive it is what came out of
/// the speaker, on transmit what went in to the microphone.
pub fn level_line(stats: &LinkStats, keyed: bool) -> (i32, &'static str) {
    if keyed {
        (stats.levels.capture_percent(), "TX")
    } else {
        (stats.levels.playback_percent(), "RX")
    }
}

/// The same, with the direction named only while a direction is live, and nothing at all
/// when there is no session.
///
/// On receive a flat bar on a link that has never carried anything reads as a fault rather
/// than as silence, so the line is hidden - `None` is what says so. While transmitting it is
/// kept even at zero: the key is down, the microphone is the thing the person is checking,
/// and a line that vanishes exactly then looks like the scale is broken.
pub fn level_line_live(
    stats: &LinkStats,
    keyed: bool,
    alive: bool,
    received: bool,
) -> Option<(i32, Option<&'static str>)> {
    if !alive {
        return None;
    }
    // The word is only there while a direction is live: `tx` with the key down, `rx` while a
    // packet is arriving. Between transmissions the graph is still scrolling through the
    // silence, and naming a direction then would claim a link that is not carrying anything.
    let word = if keyed {
        Some("TX")
    } else if received {
        Some("RX")
    } else {
        None
    };
    Some((level_line(stats, keyed).0, word))
}

/// Whether the whole line is hidden: no signal, and the last reading has reached the graph's
/// right edge.
///
/// The graph has to be allowed to finish travelling. Hiding it the moment the carrier drops
/// makes a transmission end with the picture vanishing, which reads as a fault; letting the
/// last reading run off the right edge reads as the transmission ending, which is what
/// happened. So the line stays until everything that was measured has scrolled past - and a
/// page that has never heard anything hides it immediately, because there is nothing to
/// finish.
pub fn level_hidden(
    stats: &LinkStats,
    keyed: bool,
    received: bool,
    history: &VecDeque<Option<i32>>,
) -> bool {
    // `rssi` has to be a reading before it counts as one: the field's default is 0.0, which
    // is louder than any real signal the SX1262 reports (-120..-30 dBm), so a page with no
    // radio at all read as a page with a strong one.
    let rssi = stats.rssi;
    let heard = (rssi.is_finite() && (-120.0..0.0).contains(&rssi)) || stats.rx_audio_packets > 0;
    let signal = keyed || received || heard;
    if signal {
        return false;
    }
    // The newest reading has left the window when every entry is a hole.
    history.iter().all(Option::is_none)
}

/// RSSI as the fraction of a scale, on the SX1262's own range: -120 dBm is nothing,
/// -30 dBm is full scale.
pub fn rssi_fraction(dbm: f32) -> f32 {
    if !dbm.is_finite() {
        return 0.0;
    }
    ((dbm + 120.0) / 90.0).clamp(0.0, 1.0)
}

/// Whether the modem has measured anything yet.
///
/// Every radio figure the page shows is a property of the *last packet received*, so before
/// one arrives there is no reading to draw - the snapshot carries the struct's default, which
/// is a zero. A zero is not a "no data" marker here: `0 dBm` is louder than anything the
/// SX1262 reports, and `0 dB` of SNR is an ordinary figure, so both would draw as real
/// measurements. The count is what actually says whether there was a packet.
pub fn has_measured(stats: &LinkStats) -> bool {
    stats.rx_packets > 0 || stats.rx_audio_packets > 0 || stats.rx_raw_packets > 0
}

/// RSSI as a reading, or `None` when there is nothing measured yet.
///
/// The range is the SX1262's own and doubles as a sanity check: the struct's default of
/// `0.0` falls outside it, so even a snapshot that somehow claims a packet cannot show a
/// signal stronger than the hardware can hear.
pub fn rssi_reading(dbm: f32) -> Option<f32> {
    (dbm.is_finite() && (-120.0..0.0).contains(&dbm)).then_some(dbm)
}

/// The same for SNR, whose range straddles zero, so the value alone cannot tell a real
/// `0 dB` from the struct's default - `measured` says whether a packet has arrived.
pub fn snr_reading(db: f32, measured: bool) -> Option<f32> {
    (measured && db.is_finite() && (-40.0..=40.0).contains(&db)).then_some(db)
}

/// SNR as the fraction of a scale: 0 dB is a quarter, 12 dB is full. A negative SNR is
/// still a signal, so it is not shown as nothing.
pub fn snr_fraction(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    ((db + 2.0) / 14.0).clamp(0.0, 1.0)
}
