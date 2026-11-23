//! What the rows and the statistics say, as strings.
//!
//! Everything a value is derived from lives in [`LinkStats`]; this is the layer that turns
//! it into the words the page prints.

use crate::model::Row;
use crate::{device_name, RadioApp};

impl RadioApp {
    /// The preset's name, as the page prints it.
    ///
    /// The table is the fallback when the snapshot has no name yet: a page with no radio
    /// still has to say which mode it is set to.
    pub fn mode_name(&self) -> String {
        if self.stats.mode_name.is_empty() {
            self.table
                .modes
                .iter()
                .find(|m| m.index == self.stats.mode_index)
                .map(|m| m.name.clone())
                .unwrap_or_else(|| "Low".to_owned())
        } else {
            self.stats.mode_name.clone()
        }
    }

    /// The modulation, as the tag on the frequency block shows it: the first word of the
    /// preset's description, which is what says what the air is carrying.
    pub fn modulation(&self) -> String {
        let desc = &self.stats.mode_description;
        if desc.is_empty() {
            return "LoRa".to_owned();
        }
        desc.split_whitespace().next().unwrap_or("LoRa").to_owned()
    }

    /// What a row shows on its right.
    pub fn row_value(&self, row: Row) -> String {
        let stats = &self.stats;
        match row {
            // Three decimals, the same as the readout: the tuning steps at 25 kHz, so a
            // fourth would always be a zero the chip has to make room for.
            Row::Frequency => format!("{:.3}", f64::from(stats.frequency_hz) / 1e6),
            Row::Volume => format!("{}%", stats.volume.min(100)),
            Row::Mode => self.mode_name(),
            Row::Power => format!("{} dBm", stats.power_dbm),
            Row::Dsp => if stats.dsp_enabled { "on" } else { "off" }.to_owned(),
            Row::AudioIn => device_name(&self.audio_in, true),
            Row::AudioOut => device_name(&self.audio_out, false),
        }
    }

    /// The read-only half of the radio page, one column: what the link carried, each
    /// direction on its own row, and what it lost.
    ///
    /// `TX` and `RX` shared one row as `41/12` once, and the slash had to be labelled to
    /// say which half was which - a reader had to hold the order in their head to know
    /// whether that was a lot of transmission or a lot of reception.
    pub fn statistics(&self) -> Vec<(&'static str, String)> {
        let stats = &self.stats;
        vec![
            ("TX packets", stats.tx_audio_packets.to_string()),
            ("RX packets", stats.rx_audio_packets.to_string()),
            (
                "Lost",
                format!("{} ({:.1}%)", stats.rx_lost, stats.loss_percent()),
            ),
        ]
    }

    /// The setup page's statistics: the readings that diagnose a bad link.
    ///
    /// Not every counter the TUI shows. The page is a screen, not a log: what it carries is
    /// what answers "why is the audio bad", and nothing that only says "something
    /// happened". `RSSI` and `SNR` are meters on the radio page and the packet counts are
    /// there too, so neither is repeated.
    pub fn detail_statistics(&self) -> Vec<(&'static str, String)> {
        let stats = &self.stats;
        let queue_max = stats.tx_queue_max.max(8);
        vec![
            // Tuning: a carrier that is not where it should be is the first thing to check,
            // and it is the one number here that is not a count.
            ("Freq error", format!("{:+} Hz", stats.freq_error_hz)),
            // Why packets went missing, in the two ways the radio loses them.
            (
                "RX errors",
                format!("CRC {}  header {}", stats.rx_crc, stats.rx_header_errors),
            ),
            // What went out, and what the queue had left when it did.
            ("Airtime", format!("{:.1} ms", stats.tx_airtime_ms)),
            ("Queue", format!("{}/{}", stats.tx_queue, queue_max)),
            // The audio path's own trouble: a buffer that arrived late and a player that
            // had nothing to play are different faults, and the page keeps them apart.
            ("Jitter", format!("{:.0} ms", stats.jitter_ms)),
            ("Underruns", stats.underruns.to_string()),
            // The pipe under all of it: a bad cable shows up here and nowhere else.
            (
                "USB",
                format!(
                    "tx {}  rx {}  crc {}",
                    stats.usb_tx, stats.usb_rx, stats.usb_crc
                ),
            ),
        ]
    }
}
