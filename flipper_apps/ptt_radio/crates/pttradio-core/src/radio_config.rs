//! Translation of a mode's `radio` block into the firmware's `RadioConfig`.

use std::collections::BTreeMap;

use radiomodem::proto;

use crate::config::{ConfigError, RadioDefaults};

/// Values the SX1262 accepts, mirrored from
/// `lib/drivers/sx1262/sx1262_config.c` so a bad config file fails here instead
/// of as a device error at the first PTT.
pub const LORA_BANDWIDTHS_HZ: [u32; 10] = [
    7800, 10400, 15600, 20800, 31250, 41700, 62500, 125_000, 250_000, 500_000,
];

pub const FSK_RX_BANDWIDTHS_HZ: [u32; 21] = [
    4800, 5800, 7300, 9700, 11700, 14600, 19500, 23400, 29300, 39000, 46900, 58600, 78200, 93800,
    117_300, 156_200, 187_200, 234_300, 312_000, 373_600, 467_000,
];

pub const MODEM_LORA: u32 = 0;
pub const MODEM_GFSK: u32 = 1;

pub const LDRO_AUTO: u32 = 0;
pub const LDRO_ON: u32 = 1;
pub const LDRO_OFF: u32 = 2;

/// A mode's effective radio parameters: the defaults with the mode's overrides
/// applied, already coerced to the types the protobuf wants.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioSettings {
    pub modem: u32,
    pub frequency_hz: u32,
    pub tx_power_dbm: i32,
    pub tx_ramp: i32,
    pub rx_boosted_gain: bool,
    pub lora_bandwidth_hz: u32,
    pub lora_sf: u32,
    pub lora_cr_den: u32,
    pub lora_ldro: u32,
    pub lora_preamble_sym: u32,
    pub lora_sync_word: u32,
    pub lora_crc: u32,
    pub lora_implicit: bool,
    pub lora_iq_inverted: bool,
    pub lora_symb_timeout: u32,
    pub gfsk_bitrate_bps: u32,
    pub gfsk_freq_dev_hz: u32,
    pub gfsk_rx_bandwidth_hz: u32,
    pub gfsk_preamble_bits: u32,
    pub gfsk_sync: Vec<u8>,
    pub gfsk_crc_len: u32,
    pub gfsk_crc_seed: u32,
    pub gfsk_crc_poly: u32,
    pub gfsk_whitening: bool,
    pub gfsk_whitening_seed: u32,
    pub gfsk_shaping: i32,
    pub gfsk_preamble_detect: i32,
    pub fixed_length: bool,
    pub fixed_len: u32,
}

fn sync_bytes(text: &str) -> Result<Vec<u8>, ConfigError> {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':')
        .collect();
    if cleaned.len() % 2 != 0 {
        return Err(ConfigError::Invalid(format!("bad GFSK sync word {text:?}")));
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&cleaned[i..i + 2], 16)
                .map_err(|_| ConfigError::Invalid(format!("bad GFSK sync word {text:?}")))
        })
        .collect()
}

fn as_u32(map: &BTreeMap<String, serde_json::Value>, key: &str, fallback: u32) -> u32 {
    map.get(key)
        .and_then(serde_json::Value::as_u64)
        .map(|v| v as u32)
        .unwrap_or(fallback)
}

fn as_i32(map: &BTreeMap<String, serde_json::Value>, key: &str, fallback: i32) -> i32 {
    map.get(key)
        .and_then(serde_json::Value::as_i64)
        .map(|v| v as i32)
        .unwrap_or(fallback)
}

fn as_bool(map: &BTreeMap<String, serde_json::Value>, key: &str, fallback: bool) -> bool {
    map.get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(fallback)
}

/// The SX126x LDRO rule: on when a symbol is longer than 16.38 ms.
pub fn ldro_from_auto(sf: u32, bandwidth_hz: u32) -> bool {
    if bandwidth_hz == 0 {
        return false;
    }
    (2f64.powi(sf as i32)) / f64::from(bandwidth_hz) > 0.016_38
}

impl RadioSettings {
    /// Merge a mode's overrides over the file's defaults and validate.
    pub fn resolve(
        defaults: &RadioDefaults,
        overrides: &BTreeMap<String, serde_json::Value>,
        where_: &str,
    ) -> Result<Self, ConfigError> {
        let modem = as_u32(overrides, "modem", defaults.modem);
        if modem != MODEM_LORA && modem != MODEM_GFSK {
            return Err(ConfigError::Invalid(format!(
                "{where_}: unknown modem {modem}"
            )));
        }
        let sync_text = overrides
            .get("gfsk_sync")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| defaults.gfsk_sync.clone());

        let settings = Self {
            modem,
            frequency_hz: as_u32(overrides, "frequency_hz", defaults.frequency_hz),
            tx_power_dbm: as_i32(overrides, "tx_power_dbm", defaults.tx_power_dbm),
            tx_ramp: as_i32(overrides, "tx_ramp", defaults.tx_ramp),
            rx_boosted_gain: as_bool(overrides, "rx_boosted_gain", defaults.rx_boosted_gain),
            lora_bandwidth_hz: as_u32(
                overrides,
                "lora_bandwidth_khz10",
                defaults.lora_bandwidth_khz10,
            ) * 100,
            lora_sf: as_u32(overrides, "lora_sf", defaults.lora_sf),
            lora_cr_den: as_u32(overrides, "lora_cr", defaults.lora_cr),
            lora_ldro: as_u32(overrides, "lora_ldro", defaults.lora_ldro),
            lora_preamble_sym: as_u32(overrides, "lora_preamble_sym", defaults.lora_preamble_sym),
            lora_sync_word: as_u32(overrides, "lora_sync_word", defaults.lora_sync_word),
            lora_crc: as_u32(overrides, "lora_crc", defaults.lora_crc),
            lora_implicit: as_u32(overrides, "lora_implicit", defaults.lora_implicit) != 0,
            lora_iq_inverted: as_u32(overrides, "lora_iq_inverted", defaults.lora_iq_inverted) != 0,
            lora_symb_timeout: as_u32(overrides, "lora_symb_timeout", defaults.lora_symb_timeout),
            gfsk_bitrate_bps: as_u32(overrides, "gfsk_bitrate_bps", defaults.gfsk_bitrate_bps),
            gfsk_freq_dev_hz: as_u32(overrides, "gfsk_freq_dev_hz", defaults.gfsk_freq_dev_hz),
            gfsk_rx_bandwidth_hz: as_u32(overrides, "gfsk_rx_bw_khz10", defaults.gfsk_rx_bw_khz10)
                * 100,
            gfsk_preamble_bits: as_u32(
                overrides,
                "gfsk_preamble_bits",
                defaults.gfsk_preamble_bits,
            ),
            gfsk_sync: sync_bytes(&sync_text)?,
            gfsk_crc_len: as_u32(overrides, "gfsk_crc_len", defaults.gfsk_crc_len),
            gfsk_crc_seed: as_u32(overrides, "gfsk_crc_seed", defaults.gfsk_crc_seed),
            gfsk_crc_poly: as_u32(overrides, "gfsk_crc_poly", defaults.gfsk_crc_poly),
            gfsk_whitening: as_bool(overrides, "gfsk_whitening", defaults.gfsk_whitening),
            gfsk_whitening_seed: as_u32(
                overrides,
                "gfsk_whitening_seed",
                defaults.gfsk_whitening_seed,
            ),
            gfsk_shaping: as_i32(overrides, "gfsk_shaping", defaults.gfsk_shaping),
            gfsk_preamble_detect: as_i32(
                overrides,
                "gfsk_preamble_detect",
                defaults.gfsk_preamble_detect,
            ),
            fixed_length: as_u32(overrides, "payload_mode", defaults.payload_mode) != 0,
            fixed_len: as_u32(overrides, "fixed_len", defaults.fixed_len),
        };
        settings.validate(where_)?;
        Ok(settings)
    }

    /// Everything the driver would refuse, named the way the file spells it.
    ///
    /// The chip's own window: a configuration file is checked before any device is
    /// open, and the narrower board range (`DeviceInfo`) is applied at run time,
    /// where the values are actually sent.
    pub fn validate(&self, where_: &str) -> Result<(), ConfigError> {
        let bad = |msg: String| Err(ConfigError::Invalid(format!("{where_}: {msg}")));
        if !(150_000_000..=960_000_000).contains(&self.frequency_hz) {
            return bad(format!(
                "frequency {} Hz is outside 150..960 MHz",
                self.frequency_hz
            ));
        }
        if !(-9..=22).contains(&self.tx_power_dbm) {
            return bad(format!(
                "tx power {} dBm is outside -9..22",
                self.tx_power_dbm
            ));
        }
        if !(0..=7).contains(&self.tx_ramp) {
            return bad(format!("tx ramp {} is outside 0..7", self.tx_ramp));
        }
        if self.modem == MODEM_LORA {
            if !LORA_BANDWIDTHS_HZ.contains(&self.lora_bandwidth_hz) {
                return bad(format!(
                    "LoRa bandwidth {} Hz is not one of {:?}",
                    self.lora_bandwidth_hz, LORA_BANDWIDTHS_HZ
                ));
            }
            if !(5..=12).contains(&self.lora_sf) {
                return bad(format!(
                    "LoRa spreading factor {} is outside 5..12",
                    self.lora_sf
                ));
            }
            if !(5..=8).contains(&self.lora_cr_den) {
                return bad(format!(
                    "LoRa coding rate 4/{} is outside 4/5..4/8",
                    self.lora_cr_den
                ));
            }
        } else {
            if !(600..=300_000).contains(&self.gfsk_bitrate_bps) {
                return bad(format!(
                    "GFSK bit rate {} is outside 600..300000",
                    self.gfsk_bitrate_bps
                ));
            }
            if self.gfsk_freq_dev_hz == 0 || self.gfsk_freq_dev_hz > 200_000 {
                return bad(format!(
                    "GFSK deviation {} Hz is out of range",
                    self.gfsk_freq_dev_hz
                ));
            }
            if !FSK_RX_BANDWIDTHS_HZ.contains(&self.gfsk_rx_bandwidth_hz) {
                return bad(format!(
                    "GFSK Rx bandwidth {} Hz is not one of the chip's values",
                    self.gfsk_rx_bandwidth_hz
                ));
            }
            if self.gfsk_sync.len() > 8 {
                return bad(format!(
                    "GFSK sync word is {} bytes, at most 8",
                    self.gfsk_sync.len()
                ));
            }
            if !(0..=4).contains(&self.gfsk_shaping) {
                return bad(format!(
                    "GFSK shaping {} is outside 0..4",
                    self.gfsk_shaping
                ));
            }
            if self.gfsk_whitening_seed > 0x1FF {
                return bad(format!(
                    "GFSK whitening seed {:#x} does not fit 9 bits",
                    self.gfsk_whitening_seed
                ));
            }
        }
        Ok(())
    }

    /// The LDRO bit the chip is configured with.
    pub fn lora_ldro_enabled(&self) -> bool {
        match self.lora_ldro {
            LDRO_ON => true,
            LDRO_OFF => false,
            _ => ldro_from_auto(self.lora_sf, self.lora_bandwidth_hz),
        }
    }

    /// The complete `RadioConfig` the firmware takes.
    pub fn to_proto(
        &self,
        frequency_hz: Option<u32>,
        power_dbm: Option<i32>,
    ) -> proto::RadioConfig {
        let frequency = frequency_hz.unwrap_or(self.frequency_hz);
        let power = power_dbm.unwrap_or(self.tx_power_dbm);

        let mut config = proto::RadioConfig {
            frequency,
            tx_power: power,
            tx_ramp: self.tx_ramp,
            rx_boosted_gain: self.rx_boosted_gain,
            fixed_length: self.fixed_length,
            payload_length: if self.fixed_length { self.fixed_len } else { 0 },
            ..proto::RadioConfig::default()
        };

        if self.modem == MODEM_LORA {
            config.modulation = proto::Modulation::Lora as i32;
            config.preamble_length = self.lora_preamble_sym;
            config.modem_config = Some(proto::radio_config::ModemConfig::Lora(proto::LoraConfig {
                spreading_factor: self.lora_sf,
                bandwidth_hz: self.lora_bandwidth_hz,
                coding_rate: self.lora_cr_den.saturating_sub(5) as i32,
                low_data_rate_optimize: self.lora_ldro_enabled(),
                sync_word: self.lora_sync_word & 0xFF,
                crc_enabled: self.lora_crc != 0,
                implicit_header: self.lora_implicit,
                iq_inverted: self.lora_iq_inverted,
                symb_num_timeout: self.lora_symb_timeout,
            }));
        } else {
            config.modulation = proto::Modulation::Fsk as i32;
            config.preamble_length = self.gfsk_preamble_bits;
            config.modem_config = Some(proto::radio_config::ModemConfig::Fsk(proto::FskConfig {
                bit_rate: self.gfsk_bitrate_bps,
                frequency_deviation: self.gfsk_freq_dev_hz,
                rx_bandwidth: self.gfsk_rx_bandwidth_hz,
                shaping: self.gfsk_shaping,
                preamble_detect: self.gfsk_preamble_detect,
                sync_word: self.gfsk_sync.clone(),
                crc: match self.gfsk_crc_len {
                    0 => proto::FskCrcType::FskCrcOff as i32,
                    1 => proto::FskCrcType::FskCrc1Byte as i32,
                    _ => proto::FskCrcType::FskCrc2Byte as i32,
                },
                crc_seed: self.gfsk_crc_seed,
                crc_poly: self.gfsk_crc_poly,
                whitening: self.gfsk_whitening,
                whitening_seed: self.gfsk_whitening_seed,
            }));
        }
        config
    }

    /// Bytes of GFSK CRC, for the airtime model.
    pub fn crc_bytes(&self) -> u32 {
        match self.gfsk_crc_len {
            0 => 0,
            1 => 1,
            _ => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> BTreeMap<String, serde_json::Value> {
        BTreeMap::new()
    }

    #[test]
    fn defaults_validate() {
        let settings = RadioSettings::resolve(&RadioDefaults::default(), &empty(), "test").unwrap();
        assert_eq!(settings.modem, MODEM_LORA);
        assert_eq!(settings.to_proto(None, None).frequency, 868_300_000);
    }

    #[test]
    fn an_unsupported_bandwidth_is_refused() {
        let mut overrides = empty();
        overrides.insert("lora_bandwidth_khz10".into(), serde_json::json!(700));
        let err =
            RadioSettings::resolve(&RadioDefaults::default(), &overrides, "test").unwrap_err();
        assert!(format!("{err}").contains("LoRa bandwidth"));
    }

    #[test]
    fn an_out_of_range_frequency_is_refused() {
        let mut overrides = empty();
        overrides.insert("frequency_hz".into(), serde_json::json!(0));
        assert!(RadioSettings::resolve(&RadioDefaults::default(), &overrides, "test").is_err());
    }

    #[test]
    fn ldro_auto_follows_the_symbol_length() {
        let mut defaults = RadioDefaults::default();
        defaults.lora_bandwidth_khz10 = 625;
        for (sf, expected) in [(7, false), (9, false), (10, true), (12, true)] {
            defaults.lora_sf = sf;
            let settings = RadioSettings::resolve(&defaults, &empty(), "test").unwrap();
            assert_eq!(settings.lora_ldro_enabled(), expected, "SF{sf}");
        }
    }

    #[test]
    fn gfsk_sync_parses_hex_with_spaces() {
        assert_eq!(
            sync_bytes("93 0B 51 DE").unwrap(),
            vec![0x93, 0x0b, 0x51, 0xde]
        );
        assert_eq!(
            sync_bytes("930b51de").unwrap(),
            vec![0x93, 0x0b, 0x51, 0xde]
        );
        assert!(sync_bytes("93:0B:51:DE").is_ok());
        assert!(sync_bytes("9").is_err());
    }

    #[test]
    fn a_gfsk_config_carries_every_field_the_driver_needs() {
        let mut overrides = empty();
        overrides.insert("modem".into(), serde_json::json!(1));
        overrides.insert("gfsk_bitrate_bps".into(), serde_json::json!(9_600));
        overrides.insert("gfsk_freq_dev_hz".into(), serde_json::json!(2_400));
        overrides.insert("gfsk_rx_bw_khz10".into(), serde_json::json!(195));
        let settings =
            RadioSettings::resolve(&RadioDefaults::default(), &overrides, "test").unwrap();
        let config = settings.to_proto(None, Some(10));
        assert_eq!(config.modulation, proto::Modulation::Fsk as i32);
        assert_eq!(config.tx_power, 10);
        match config.modem_config.unwrap() {
            proto::radio_config::ModemConfig::Fsk(fsk) => {
                assert_eq!(fsk.bit_rate, 9_600);
                assert_eq!(fsk.frequency_deviation, 2_400);
                assert_eq!(fsk.rx_bandwidth, 19_500);
                assert_eq!(fsk.sync_word, vec![0x93, 0x0b, 0x51, 0xde]);
                assert_eq!(fsk.crc, proto::FskCrcType::FskCrc2Byte as i32);
            }
            other => panic!("expected FSK, got {other:?}"),
        }
    }
}
