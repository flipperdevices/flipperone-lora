//! The mode table: codec settings, packetisation and radio config per mode.

use crate::airtime::{gfsk_airtime_ms, lora_airtime_ms};
use crate::config::{ConfigError, ConfigRoot, RawMode};
use crate::packet::{PacketFormat, Packing, RADIO_MAX_PAYLOAD};
use crate::radio_config::{RadioSettings, MODEM_LORA};

/// Codec behind a mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Codec2,
    Opus,
}

impl Codec {
    pub fn name(self) -> &'static str {
        match self {
            Codec::Codec2 => "codec2",
            Codec::Opus => "opus",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "codec2" => Some(Codec::Codec2),
            "opus" => Some(Codec::Opus),
            _ => None,
        }
    }
}

/// One mode, validated and ready to use.
#[derive(Debug, Clone)]
pub struct ModeSpec {
    pub index: u8,
    pub key: String,
    pub name: String,
    pub description: String,
    pub codec: Codec,
    pub codec_mode: i32,
    pub sample_rate: u32,
    pub frame_ms: u32,
    pub frames_per_packet: usize,
    pub bitrate_bps: u32,
    pub codec_frame_bytes: usize,
    pub packing: Packing,
    pub radio: RadioSettings,
}

impl ModeSpec {
    /// Duration of one audio packet.
    pub fn packet_ms(&self) -> u32 {
        self.frame_ms * self.frames_per_packet as u32
    }

    /// Samples per codec frame.
    pub fn frame_samples(&self) -> usize {
        (self.sample_rate as usize * self.frame_ms as usize) / 1000
    }

    /// Samples in one packet.
    pub fn samples_per_packet(&self) -> usize {
        self.frame_samples() * self.frames_per_packet
    }

    /// Size of a full audio packet.
    pub fn payload_bytes(&self) -> usize {
        match self.packing {
            Packing::Fixed { codec_frame_bytes } => {
                crate::packet::PACKET_HEADER + self.frames_per_packet * codec_frame_bytes
            }
            Packing::LengthPrefixed => {
                crate::packet::PACKET_HEADER + self.frames_per_packet * (1 + self.codec_frame_bytes)
            }
            Packing::BitPacked {
                codec_frame_bits, ..
            } => {
                crate::packet::PACKET_HEADER
                    + (self.frames_per_packet * codec_frame_bits).div_ceil(8)
            }
        }
    }

    /// The packet format of this mode.
    pub fn format(&self) -> PacketFormat {
        PacketFormat {
            mode_index: self.index,
            frames_per_packet: self.frames_per_packet,
            packing: self.packing,
        }
    }

    /// The complete radio configuration of this mode.
    pub fn radio_config(
        &self,
        frequency_hz: Option<u32>,
        power_dbm: Option<i32>,
    ) -> radiomodem::proto::RadioConfig {
        self.radio.to_proto(frequency_hz, power_dbm)
    }

    /// Time on air of one packet, in ms.
    pub fn airtime_ms(&self) -> f64 {
        let payload = self.payload_bytes();
        if self.radio.modem == MODEM_LORA {
            lora_airtime_ms(
                payload,
                self.radio.lora_sf,
                f64::from(self.radio.lora_bandwidth_hz) / 1000.0,
                self.radio.lora_cr_den,
                self.radio.lora_preamble_sym,
                self.radio.lora_crc != 0,
                !self.radio.lora_implicit,
                Some(self.radio.lora_ldro_enabled()),
            )
        } else {
            gfsk_airtime_ms(
                payload,
                self.radio.gfsk_bitrate_bps,
                self.radio.gfsk_preamble_bits,
                (self.radio.gfsk_sync.len() * 8) as u32,
                self.radio.crc_bytes(),
                !self.radio.fixed_length,
            )
        }
    }

    /// Percentage of the packet period the radio is on air.
    pub fn duty_percent(&self) -> f64 {
        100.0 * self.airtime_ms() / f64::from(self.packet_ms())
    }

    /// A one-line summary for the mode table.
    pub fn summary(&self) -> String {
        format!(
            "{:3}  {:<8} {:<12} {:>5}ms {:>4}B {:>7.1}ms {:>4.0}%  {}",
            self.index,
            self.name,
            format!("{} {}", self.codec.name(), self.bitrate_bps),
            self.packet_ms(),
            self.payload_bytes(),
            self.airtime_ms(),
            self.duty_percent(),
            self.description
        )
    }
}

/// Every mode, in file order, with the default one marked.
#[derive(Debug, Clone)]
pub struct ModeTable {
    pub modes: Vec<ModeSpec>,
    pub default_index: u8,
}

impl ModeTable {
    pub fn by_index(&self, index: u8) -> Option<&ModeSpec> {
        self.modes.iter().find(|m| m.index == index)
    }

    pub fn by_key(&self, key: &str) -> Option<&ModeSpec> {
        self.modes.iter().find(|m| m.key == key)
    }

    pub fn default(&self) -> &ModeSpec {
        self.by_index(self.default_index)
            .or_else(|| self.modes.first())
            .expect("a table always has a mode")
    }

    /// The index after `index` in table order, wrapping.
    pub fn next_index(&self, index: u8, step: i32) -> u8 {
        let count = self.modes.len() as i32;
        if count == 0 {
            return index;
        }
        let position = self
            .modes
            .iter()
            .position(|m| m.index == index)
            .unwrap_or(0) as i32;
        let next = (position + step).rem_euclid(count) as usize;
        self.modes[next].index
    }

    /// Build from a loaded config file.
    pub fn from_config(root: &ConfigRoot) -> Result<Self, ConfigError> {
        let mut modes = Vec::with_capacity(root.modes.len());
        let mut seen_indexes: Vec<u8> = Vec::new();
        let mut seen_keys: Vec<String> = Vec::new();

        for raw in &root.modes {
            let mode = build_mode(raw, &root.radio_defaults, &seen_indexes, &seen_keys)?;
            seen_indexes.push(mode.index);
            seen_keys.push(mode.key.clone());
            modes.push(mode);
        }

        let default_index = root
            .modes
            .iter()
            .zip(&modes)
            .find(|(raw, _)| raw.key == root.defaults.start_mode)
            .map(|(_, mode)| mode.index)
            .ok_or_else(|| {
                ConfigError::Invalid(format!(
                    "default start_mode {:?} is not a mode key",
                    root.defaults.start_mode
                ))
            })?;

        Ok(Self {
            modes,
            default_index,
        })
    }
}

fn build_mode(
    raw: &RawMode,
    defaults: &crate::config::RadioDefaults,
    seen_indexes: &[u8],
    seen_keys: &[String],
) -> Result<ModeSpec, ConfigError> {
    if raw.index > u32::from(u8::MAX) {
        return Err(ConfigError::Invalid(format!(
            "mode {}: index {} does not fit a byte",
            raw.key, raw.index
        )));
    }
    if seen_indexes.contains(&(raw.index as u8)) {
        return Err(ConfigError::Invalid(format!(
            "duplicate mode index {}",
            raw.index
        )));
    }
    if seen_keys.iter().any(|key| key == &raw.key) {
        return Err(ConfigError::Invalid(format!(
            "duplicate mode key {:?}",
            raw.key
        )));
    }
    let codec = Codec::parse(&raw.codec).ok_or_else(|| {
        ConfigError::Invalid(format!(
            "mode {}: unsupported codec {:?}",
            raw.key, raw.codec
        ))
    })?;
    if raw.sample_rate == 0
        || raw.frame_ms == 0
        || raw.frames_per_packet == 0
        || raw.codec_frame_bytes == 0
    {
        return Err(ConfigError::Invalid(format!(
            "mode {}: frame and codec sizes must be positive",
            raw.key
        )));
    }
    if raw.length_prefixed && raw.bit_packed {
        return Err(ConfigError::Invalid(format!(
            "mode {}: cannot combine length-prefix and bit-packing",
            raw.key
        )));
    }

    let codec_frame_bits = if raw.bit_packed {
        let bits = if raw.codec_frame_bits == 0 {
            raw.codec_frame_bytes * 8
        } else {
            raw.codec_frame_bits
        };
        if bits == 0 || bits > raw.codec_frame_bytes * 8 {
            return Err(ConfigError::Invalid(format!(
                "mode {}: bad codec_frame_bits",
                raw.key
            )));
        }
        bits as usize
    } else {
        let bits = raw.codec_frame_bytes as usize * 8;
        if raw.codec_frame_bits != 0 && raw.codec_frame_bits as usize != bits {
            return Err(ConfigError::Invalid(format!(
                "mode {}: codec_frame_bits without bit_packed",
                raw.key
            )));
        }
        bits
    };

    let packing = if raw.bit_packed {
        Packing::BitPacked {
            codec_frame_bytes: raw.codec_frame_bytes as usize,
            codec_frame_bits,
        }
    } else if raw.length_prefixed {
        Packing::LengthPrefixed
    } else {
        Packing::Fixed {
            codec_frame_bytes: raw.codec_frame_bytes as usize,
        }
    };

    let radio = RadioSettings::resolve(defaults, &raw.radio, &format!("mode {}", raw.key))?;
    let frames = raw.frames_per_packet as usize;

    let payload = match packing {
        Packing::Fixed { codec_frame_bytes } => {
            crate::packet::PACKET_HEADER + frames * codec_frame_bytes
        }
        Packing::LengthPrefixed => {
            crate::packet::PACKET_HEADER + frames * (1 + raw.codec_frame_bytes as usize)
        }
        Packing::BitPacked {
            codec_frame_bits, ..
        } => crate::packet::PACKET_HEADER + (frames * codec_frame_bits).div_ceil(8),
    };
    if payload > RADIO_MAX_PAYLOAD {
        return Err(ConfigError::Invalid(format!(
            "mode {}: packet is {payload} bytes, max is {RADIO_MAX_PAYLOAD}",
            raw.key
        )));
    }

    Ok(ModeSpec {
        index: raw.index as u8,
        key: raw.key.clone(),
        name: if raw.name.is_empty() {
            raw.key.clone()
        } else {
            raw.name.clone()
        },
        description: raw.description.clone(),
        codec,
        codec_mode: raw.codec_mode,
        sample_rate: raw.sample_rate,
        frame_ms: raw.frame_ms,
        frames_per_packet: frames,
        bitrate_bps: raw.bitrate_bps,
        codec_frame_bytes: raw.codec_frame_bytes as usize,
        packing,
        radio,
    })
}

/// The table as the CLI prints it.
pub fn table_text(table: &ModeTable) -> String {
    let mut out = String::from(
        "idx  mode     codec        packet  payload  airtime  duty   radio\n\
         ---  -------  -----------  ------  -------  -------  -----  -----------------------\n",
    );
    for mode in &table.modes {
        out.push_str(&mode.summary());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;

    fn table() -> ModeTable {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config.json");
        let root = config::load(Some(&path)).expect("shipped config");
        ModeTable::from_config(&root).expect("valid modes")
    }

    #[test]
    fn the_shipped_table_has_five_modes() {
        let table = table();
        let keys: Vec<_> = table.modes.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(keys, ["lowest", "low", "medium", "high", "highest"]);
        assert_eq!(table.default().key, "lowest");
    }

    #[test]
    fn every_mode_fits_a_radio_packet() {
        for mode in table().modes {
            assert!(
                mode.payload_bytes() <= RADIO_MAX_PAYLOAD,
                "{}: {} bytes",
                mode.key,
                mode.payload_bytes()
            );
            assert_eq!(
                mode.samples_per_packet(),
                (mode.sample_rate * mode.packet_ms() / 1000) as usize
            );
        }
    }

    #[test]
    fn airtimes_are_ordered_and_below_the_duty_limit() {
        let table = table();
        let lowest = table.by_key("lowest").unwrap();
        let medium = table.by_key("medium").unwrap();
        let high = table.by_key("high").unwrap();
        let highest = table.by_key("highest").unwrap();
        assert!(lowest.airtime_ms() > medium.airtime_ms());
        assert!(medium.airtime_ms() > high.airtime_ms());
        assert!(high.airtime_ms() < highest.airtime_ms());
        for mode in &table.modes {
            assert!(
                mode.duty_percent() < 95.0,
                "{}: {:.0}%",
                mode.key,
                mode.duty_percent()
            );
        }
    }

    #[test]
    fn the_low_mode_is_the_documented_one() {
        let table = table();
        let low = table.by_key("low").unwrap();
        assert_eq!(low.frames_per_packet, 9);
        assert_eq!(low.radio.lora_cr_den, 8);
        assert_eq!(low.radio.lora_sf, 7);
        assert_eq!(low.radio.lora_bandwidth_hz, 62_500);
    }

    #[test]
    fn mode_stepping_wraps_around_the_table() {
        let table = table();
        assert_eq!(table.next_index(0, 1), 1);
        assert_eq!(table.next_index(4, 1), 0);
        assert_eq!(table.next_index(0, -1), 4);
    }

    #[test]
    fn the_table_prints_a_line_per_mode() {
        let text = table_text(&table());
        assert_eq!(text.lines().count(), 7);
        assert!(text.contains("Lowest"));
    }
}
