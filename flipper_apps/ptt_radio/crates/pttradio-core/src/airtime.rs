//! Time-on-air models for the two modulations the modem supports.
//!
//! The host needs these to show a duty cycle and to size the drain barrier; the
//! radio itself does not report an airtime until a packet has left.

/// LoRa time-on-air in ms (the SX126x datasheet formula).
pub fn lora_airtime_ms(
    payload_len: usize,
    sf: u32,
    bw_khz: f64,
    cr_den: u32,
    preamble: u32,
    crc: bool,
    explicit_header: bool,
    ldro: Option<bool>,
) -> f64 {
    let tsym = 2f64.powi(sf as i32) / (bw_khz * 1000.0);
    let ldro = ldro.unwrap_or(tsym > 0.016);
    let de = u32::from(ldro);
    // SF5/SF6 have a different preamble and payload coefficient.
    let (preamble_coeff, payload_coeff) = if sf == 5 || sf == 6 {
        (6.25, 0.0)
    } else {
        (4.25, 8.0)
    };

    let numerator = (8.0 * payload_len as f64) - 4.0 * f64::from(sf)
        + payload_coeff
        + if crc { 16.0 } else { 0.0 }
        + if explicit_header { 20.0 } else { 0.0 };
    let numerator = numerator.max(0.0);
    let denominator = 4.0 * f64::from(sf.saturating_sub(2 * de));
    let n_payload = (numerator / denominator).ceil().max(0.0);
    let payload_symbols = 8.0 + n_payload * f64::from(cr_den);
    let preamble_symbols = f64::from(preamble) + preamble_coeff;
    (preamble_symbols + payload_symbols) * tsym * 1000.0
}

/// GFSK time-on-air in ms, including preamble, sync, length and CRC.
pub fn gfsk_airtime_ms(
    payload_len: usize,
    bitrate_bps: u32,
    preamble_bits: u32,
    sync_bits: u32,
    crc_len: u32,
    variable_length: bool,
) -> f64 {
    let bits = u64::from(preamble_bits)
        + u64::from(sync_bits)
        + if variable_length { 8 } else { 0 }
        + 8 * (payload_len as u64 + u64::from(crc_len));
    bits as f64 * 1000.0 / f64::from(bitrate_bps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lora_reference_point() {
        // SF7/125k, 8-byte payload, CR 4/5, preamble 8, explicit header, CRC on.
        let t = lora_airtime_ms(8, 7, 125.0, 5, 8, true, true, None);
        assert!((t - 36.1).abs() < 0.5, "got {t}");
    }

    #[test]
    fn lora_grows_with_the_payload() {
        let small = lora_airtime_ms(16, 9, 125.0, 5, 8, true, true, None);
        let large = lora_airtime_ms(64, 9, 125.0, 5, 8, true, true, None);
        assert!(large > small);
    }

    #[test]
    fn gfsk_matches_the_bit_count() {
        // 32 preamble + 32 sync + 8 length + 8*(65+2) bytes = 608 bits.
        let t = gfsk_airtime_ms(65, 19_200, 32, 32, 2, true);
        assert!((t - 608.0 / 19_200.0 * 1000.0).abs() < 0.01, "got {t}");
    }
}
