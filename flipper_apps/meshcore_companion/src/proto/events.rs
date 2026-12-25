//! Replies and pushes: what the node's frames say.

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Neighbour {
    pub prefix: [u8; 4],
    pub heard_ago_s: u32,
    pub snr: f32,
}

/// The answer to `neighbours_request`: how many the repeater knows, and this page of them.
pub fn parse_neighbours(d: &[u8]) -> Option<(u16, Vec<Neighbour>)> {
    let total = u16_at(d, 0)?;
    let count = usize::from(u16_at(d, 2)?);
    let list = d
        .get(4..)?
        .chunks_exact(9)
        .take(count)
        .map(|e| Neighbour {
            prefix: e[..4].try_into().unwrap_or([0; 4]),
            heard_ago_s: u32_at(e, 4).unwrap_or(0),
            snr: e[8] as i8 as f32 / 4.0,
        })
        .collect();
    Some((total, list))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    /// The record as the node sent it, after the code: what `add_contact` takes back.
    pub raw: Vec<u8>,
    pub key: [u8; 32],
    pub kind: u8,
    pub flags: u8,
    /// 0xFF: no path known, the node floods; otherwise the hop count is the low 6 bits.
    pub out_path_len: u8,
    pub name: String,
    pub last_advert: u32,
    pub lat: i32,
    pub lon: i32,
    pub lastmod: u32,
}

impl Contact {
    pub fn prefix(&self) -> [u8; 6] {
        let mut p = [0; 6];
        p.copy_from_slice(&self.key[..6]);
        p
    }

    pub fn hops(&self) -> Option<u8> {
        (self.out_path_len != 0xFF).then_some(self.out_path_len & 0x3F)
    }

    /// The repeaters on the way, as their key prefixes in hex.
    pub fn path(&self) -> Vec<String> {
        let Some(hops) = self.hops() else { return Vec::new() };
        let size = usize::from(self.out_path_len >> 6) + 1;
        let path = self.raw.get(35..35 + 64).unwrap_or(&[]);
        path.chunks(size).take(usize::from(hops)).map(|h| h.iter().map(|b| format!("{b:02x}")).collect()).collect()
    }

    pub fn favourite(&self) -> bool {
        self.flags & FAVOURITE != 0
    }

    /// The record with other flags, for `add_contact`.
    pub fn with_flags(&self, flags: u8) -> Vec<u8> {
        let mut raw = self.raw.clone();
        if let Some(f) = raw.get_mut(33) {
            *f = flags;
        }
        raw
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelfInfo {
    pub tx_power: i8,
    pub max_tx_power: i8,
    pub key: Vec<u8>,
    /// Millionths of a degree.
    pub lat: i32,
    pub lon: i32,
    pub multi_acks: u8,
    /// 0 no position in adverts, 1 the node's position.
    pub loc_policy: u8,
    pub telemetry: u8,
    pub manual_add: u8,
    pub freq_khz: u32,
    pub bw_hz: u32,
    pub sf: u8,
    pub cr: u8,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub firmware_code: u8,
    pub max_contacts: u16,
    pub max_channels: u8,
    pub build_date: String,
    pub model: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Ok,
    Err(u8),
    ContactsStart(u32),
    Contact(Contact),
    EndOfContacts(u32),
    SelfInfo(SelfInfo),
    Sent { flood: bool, ack: u32, timeout_ms: u32 },
    /// `kind` is a `txt` type; a room server's post carries its author's key prefix.
    ContactMsg { snr: Option<f32>, from: [u8; 6], path_len: u8, ts: u32, kind: u8, author: Option<[u8; 4]>, text: String },
    ChannelMsg { snr: Option<f32>, channel: u8, path_len: u8, ts: u32, text: String },
    NoMoreMessages,
    CurrTime(u32),
    Battery { mv: u16, used_kb: u32, total_kb: u32 },
    DeviceInfo(DeviceInfo),
    ChannelInfo { idx: u8, name: String, secret: [u8; 16] },
    Core { uptime_s: u32, queue: u8 },
    Radio { noise_floor: i16, rssi: i8, snr: f32, tx_air_s: u32, rx_air_s: u32 },
    Packets { recv: u32, sent: u32, recv_errors: u32 },
    AutoAdd { config: u8, max_hops: u8 },
    LoginOk { from: [u8; 6], admin: bool },
    LoginFailed { from: [u8; 6] },
    Status { from: [u8; 6], stats: RepeaterStats },
    ContactDeleted([u8; 32]),
    ContactsFull,
    /// The answer to a binary request, matched by the tag `Sent` gave.
    Binary { tag: u32, data: Vec<u8> },
    CliReply(String),
    Advert([u8; 32]),
    PathUpdated([u8; 32]),
    SendConfirmed { ack: u32, rtt_ms: u32 },
    MsgWaiting,
    NewAdvert(Contact),
    LogRx { snr: f32, rssi: i8 },
    Other(u8),
}

impl Event {
    /// A reply to the command in flight, as opposed to a push the node sent by itself.
    pub fn is_reply(&self) -> bool {
        !matches!(
            self,
            Event::Advert(_)
                | Event::PathUpdated(_)
                | Event::SendConfirmed { .. }
                | Event::MsgWaiting
                | Event::NewAdvert(_)
                | Event::LogRx { .. }
                | Event::Contact(_)
                | Event::ContactsStart(_)
                | Event::LoginOk { .. }
                | Event::LoginFailed { .. }
                | Event::Status { .. }
                | Event::ContactDeleted(_)
                | Event::ContactsFull
                | Event::Binary { .. }
        )
    }
}

pub(super) fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

pub(super) fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

pub(super) fn i32_at(b: &[u8], i: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// A NUL-terminated (or field-filling) string.
pub(super) fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

pub(super) fn prefix(b: &[u8], i: usize) -> Option<[u8; 6]> {
    b.get(i..i + 6)?.try_into().ok()
}

/// What a repeater answers a status request with, `RepeaterStats` in simple_repeater.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepeaterStats {
    pub batt_mv: u16,
    pub queue: u16,
    pub noise_floor: i16,
    pub last_rssi: i16,
    pub recv: u32,
    pub sent: u32,
    pub tx_air_s: u32,
    pub uptime_s: u32,
    pub sent_flood: u32,
    pub sent_direct: u32,
    pub recv_flood: u32,
    pub recv_direct: u32,
    pub errors: u16,
    pub last_snr: f32,
    pub direct_dups: u16,
    pub flood_dups: u16,
    pub rx_air_s: u32,
}

impl RepeaterStats {
    fn parse(d: &[u8]) -> Option<Self> {
        let i16_at = |i| u16_at(d, i).map(|v| v as i16);
        Some(RepeaterStats {
            batt_mv: u16_at(d, 0)?,
            queue: u16_at(d, 2)?,
            noise_floor: i16_at(4)?,
            last_rssi: i16_at(6)?,
            recv: u32_at(d, 8)?,
            sent: u32_at(d, 12)?,
            tx_air_s: u32_at(d, 16)?,
            uptime_s: u32_at(d, 20)?,
            sent_flood: u32_at(d, 24)?,
            sent_direct: u32_at(d, 28)?,
            recv_flood: u32_at(d, 32)?,
            recv_direct: u32_at(d, 36)?,
            errors: u16_at(d, 40).unwrap_or(0),
            last_snr: i16_at(42).map_or(0.0, |v| f32::from(v) / 4.0),
            direct_dups: u16_at(d, 44).unwrap_or(0),
            flood_dups: u16_at(d, 46).unwrap_or(0),
            rx_air_s: u32_at(d, 48).unwrap_or(0),
        })
    }
}

pub(super) fn key32(b: &[u8]) -> Option<[u8; 32]> {
    b.get(..32)?.try_into().ok()
}

pub(super) fn contact(b: &[u8]) -> Option<Contact> {
    // code, key 32, type, flags, out_path_len, out_path 64, name 32, last_advert, lat, lon, lastmod
    if b.len() < 148 {
        return None;
    }
    Some(Contact {
        raw: b[1..148].to_vec(),
        key: key32(&b[1..])?,
        kind: b[33],
        flags: b[34],
        out_path_len: b[35],
        name: cstr(&b[100..132]),
        last_advert: u32_at(b, 132)?,
        lat: i32_at(b, 136)?,
        lon: i32_at(b, 140)?,
        lastmod: u32_at(b, 144)?,
    })
}

pub fn parse(b: &[u8]) -> Option<Event> {
    let code = *b.first()?;
    Some(match code {
        0 => Event::Ok,
        1 => Event::Err(b.get(1).copied().unwrap_or(0)),
        2 => Event::ContactsStart(u32_at(b, 1).unwrap_or(0)),
        3 => Event::Contact(contact(b)?),
        4 => Event::EndOfContacts(u32_at(b, 1).unwrap_or(0)),
        5 => {
            if b.len() < 58 {
                return None;
            }
            Event::SelfInfo(SelfInfo {
                tx_power: b[2] as i8,
                max_tx_power: b[3] as i8,
                key: b[4..36].to_vec(),
                lat: i32_at(b, 36)?,
                lon: i32_at(b, 40)?,
                multi_acks: b[44],
                loc_policy: b[45],
                telemetry: b[46],
                manual_add: b[47],
                freq_khz: u32_at(b, 48)?,
                bw_hz: u32_at(b, 52)?,
                sf: b[56],
                cr: b[57],
                name: cstr(&b[58..]),
            })
        }
        6 => Event::Sent { flood: b.get(1) == Some(&1), ack: u32_at(b, 2)?, timeout_ms: u32_at(b, 6)? },
        7 | 16 => {
            // v3: code, snr*4, 2 reserved; then prefix 6, path_len, txt_type, timestamp, [sender 4], text
            let (snr, i) = if code == 16 { (Some(*b.get(1)? as i8 as f32 / 4.0), 4) } else { (None, 1) };
            let from: [u8; 6] = b.get(i..i + 6)?.try_into().ok()?;
            let path_len = *b.get(i + 6)?;
            let kind = *b.get(i + 7)?;
            let ts = u32_at(b, i + 8)?;
            let signed = kind == txt::SIGNED_PLAIN;
            let author = if signed { Some(b.get(i + 12..i + 16)?.try_into().ok()?) } else { None };
            let text = String::from_utf8_lossy(b.get(i + 12 + if signed { 4 } else { 0 }..)?).into_owned();
            Event::ContactMsg { snr, from, path_len, ts, kind, author, text }
        }
        8 | 17 => {
            // v3: code, snr*4, 2 reserved; then channel, path_len, txt_type, timestamp, text
            let (snr, i) = if code == 17 { (Some(*b.get(1)? as i8 as f32 / 4.0), 4) } else { (None, 1) };
            let channel = *b.get(i)?;
            let path_len = *b.get(i + 1)?;
            let ts = u32_at(b, i + 3)?;
            Event::ChannelMsg { snr, channel, path_len, ts, text: String::from_utf8_lossy(b.get(i + 7..)?).into_owned() }
        }
        9 => Event::CurrTime(u32_at(b, 1)?),
        10 => Event::NoMoreMessages,
        12 => Event::Battery { mv: u16_at(b, 1)?, used_kb: u32_at(b, 3).unwrap_or(0), total_kb: u32_at(b, 7).unwrap_or(0) },
        15 => Event::Err(0xFF),
        13 => {
            if b.len() < 80 {
                return None;
            }
            Event::DeviceInfo(DeviceInfo {
                firmware_code: b[1],
                max_contacts: u16::from(b[2]) * 2,
                max_channels: b[3],
                build_date: cstr(&b[8..20]),
                model: cstr(&b[20..60]),
                version: cstr(&b[60..80]),
            })
        }
        18 => Event::ChannelInfo { idx: *b.get(1)?, name: cstr(b.get(2..34)?), secret: b.get(34..50)?.try_into().ok()? },
        24 => match *b.get(1)? {
            0 => Event::Core { uptime_s: u32_at(b, 4)?, queue: *b.get(10)? },
            1 => Event::Radio {
                noise_floor: i16::from_le_bytes(b.get(2..4)?.try_into().ok()?),
                rssi: *b.get(4)? as i8,
                snr: *b.get(5)? as i8 as f32 / 4.0,
                tx_air_s: u32_at(b, 6)?,
                rx_air_s: u32_at(b, 10)?,
            },
            2 => Event::Packets { recv: u32_at(b, 2)?, sent: u32_at(b, 6)?, recv_errors: u32_at(b, 26)? },
            other => Event::Other(other),
        },
        25 => Event::AutoAdd { config: *b.get(1)?, max_hops: b.get(2).copied().unwrap_or(0) },
        29 => Event::CliReply(String::from_utf8_lossy(&b[1..]).into_owned()),
        0x80 => Event::Advert(key32(b.get(1..)?)?),
        0x81 => Event::PathUpdated(key32(b.get(1..)?)?),
        0x82 => Event::SendConfirmed { ack: u32_at(b, 1)?, rtt_ms: u32_at(b, 5)? },
        0x83 => Event::MsgWaiting,
        0x88 => Event::LogRx { snr: *b.get(1)? as i8 as f32 / 4.0, rssi: *b.get(2)? as i8 },
        0x85 => Event::LoginOk { from: prefix(b, 2)?, admin: b.get(1).is_some_and(|p| p & 1 != 0) },
        0x86 => Event::LoginFailed { from: prefix(b, 2)? },
        0x87 => Event::Status { from: prefix(b, 2)?, stats: RepeaterStats::parse(b.get(8..)?)? },
        0x8A => Event::NewAdvert(contact(b)?),
        0x8C => Event::Binary { tag: u32_at(b, 2)?, data: b.get(6..)?.to_vec() },
        0x8F => Event::ContactDeleted(key32(b.get(1..)?)?),
        0x90 => Event::ContactsFull,
        other => Event::Other(other),
    })
}
