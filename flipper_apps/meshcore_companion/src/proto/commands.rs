//! Commands, framed as the node takes them, and the channel secrets they carry.

use super::*;

pub fn device_query() -> Vec<u8> {
    vec![cmd::DEVICE_QUERY, APP_VER]
}

pub fn app_start(name: &str) -> Vec<u8> {
    let mut v = vec![cmd::APP_START, 0, 0, 0, 0, 0, 0, 0];
    v.extend_from_slice(name.as_bytes());
    v
}

pub fn set_device_time(unix: u32) -> Vec<u8> {
    let mut v = vec![cmd::SET_DEVICE_TIME];
    v.extend_from_slice(&unix.to_le_bytes());
    v
}

pub fn get_contacts() -> Vec<u8> {
    vec![cmd::GET_CONTACTS]
}

pub fn sync_next_message() -> Vec<u8> {
    vec![cmd::SYNC_NEXT_MESSAGE]
}

pub fn get_channel(idx: u8) -> Vec<u8> {
    vec![cmd::GET_CHANNEL, idx]
}

pub fn send_channel_text(idx: u8, unix: u32, text: &str) -> Vec<u8> {
    let mut v = vec![cmd::SEND_CHANNEL_TXT_MSG, txt::PLAIN, idx];
    v.extend_from_slice(&unix.to_le_bytes());
    v.extend_from_slice(text.as_bytes());
    v
}

pub fn send_text(to: &[u8; 6], unix: u32, attempt: u8, text: &str) -> Vec<u8> {
    let mut v = vec![cmd::SEND_TXT_MSG, txt::PLAIN, attempt];
    v.extend_from_slice(&unix.to_le_bytes());
    v.extend_from_slice(to);
    v.extend_from_slice(text.as_bytes());
    v
}

pub fn send_self_advert(flood: bool) -> Vec<u8> {
    vec![cmd::SEND_SELF_ADVERT, u8::from(flood)]
}

pub fn get_battery() -> Vec<u8> {
    vec![cmd::GET_BATT_AND_STORAGE]
}

/// Statistics: 0 core (uptime, queue), 1 radio (noise floor, airtime), 2 packets.
pub fn get_stats(kind: u8) -> Vec<u8> {
    vec![cmd::GET_STATS, kind]
}

pub(super) fn with_key(code: u8, key: &[u8; 32]) -> Vec<u8> {
    let mut v = vec![code];
    v.extend_from_slice(key);
    v
}

pub fn set_name(name: &str) -> Vec<u8> {
    let mut v = vec![cmd::SET_ADVERT_NAME];
    v.extend_from_slice(clip(name, 31).as_bytes());
    v
}

/// Position in millionths of a degree.
pub fn set_position(lat: i32, lon: i32) -> Vec<u8> {
    let mut v = vec![cmd::SET_ADVERT_LATLON];
    v.extend_from_slice(&lat.to_le_bytes());
    v.extend_from_slice(&lon.to_le_bytes());
    v
}

pub fn set_radio(freq_khz: u32, bw_hz: u32, sf: u8, cr: u8) -> Vec<u8> {
    let mut v = vec![cmd::SET_RADIO_PARAMS];
    v.extend_from_slice(&freq_khz.to_le_bytes());
    v.extend_from_slice(&bw_hz.to_le_bytes());
    v.extend_from_slice(&[sf, cr]);
    v
}

pub fn set_tx_power(dbm: i8) -> Vec<u8> {
    vec![cmd::SET_RADIO_TX_POWER, dbm as u8]
}

/// `manual_add` 1 keeps heard nodes out of the contacts until the app adds them.
pub fn set_other(manual_add: u8, telemetry: u8, loc_policy: u8, multi_acks: u8) -> Vec<u8> {
    vec![cmd::SET_OTHER_PARAMS, manual_add, telemetry, loc_policy, multi_acks]
}

pub fn get_autoadd() -> Vec<u8> {
    vec![cmd::GET_AUTOADD_CONFIG]
}

pub fn set_autoadd(config: u8, max_hops: u8) -> Vec<u8> {
    vec![cmd::SET_AUTOADD_CONFIG, config, max_hops]
}

pub fn reboot() -> Vec<u8> {
    let mut v = vec![cmd::REBOOT];
    v.extend_from_slice(b"reboot");
    v
}

pub fn reset_path(key: &[u8; 32]) -> Vec<u8> {
    with_key(cmd::RESET_PATH, key)
}

pub fn remove_contact(key: &[u8; 32]) -> Vec<u8> {
    with_key(cmd::REMOVE_CONTACT, key)
}

/// Sends the contact's advert to the nodes in range, zero hop.
pub fn share_contact(key: &[u8; 32]) -> Vec<u8> {
    with_key(cmd::SHARE_CONTACT, key)
}

/// Adds or rewrites a contact from its record, as the node sent it.
pub fn add_contact(record: &[u8]) -> Vec<u8> {
    let mut v = vec![cmd::ADD_UPDATE_CONTACT];
    v.extend_from_slice(record);
    v
}

pub fn login(key: &[u8; 32], password: &str) -> Vec<u8> {
    let mut v = with_key(cmd::SEND_LOGIN, key);
    v.extend_from_slice(clip(password, 15).as_bytes());
    v
}

pub fn logout(key: &[u8; 32]) -> Vec<u8> {
    with_key(cmd::LOGOUT, key)
}

pub fn status_request(key: &[u8; 32]) -> Vec<u8> {
    with_key(cmd::SEND_STATUS_REQ, key)
}

/// A command line for a repeater or room server the app is logged in to.
pub fn send_cli(to: &[u8; 6], unix: u32, line: &str) -> Vec<u8> {
    let mut v = vec![cmd::SEND_TXT_MSG, txt::CLI, 0];
    v.extend_from_slice(&unix.to_le_bytes());
    v.extend_from_slice(to);
    v.extend_from_slice(line.as_bytes());
    v
}

/// A repeater's neighbours, newest first, `offset` into its list: a binary request of
/// type 6 asking for 14 at a time with 4-byte key prefixes.
pub fn neighbours_request(key: &[u8; 32], offset: u16) -> Vec<u8> {
    let mut v = with_key(cmd::SEND_BINARY_REQ, key);
    v.extend_from_slice(&[6, 0, 14]);
    v.extend_from_slice(&offset.to_le_bytes());
    v.extend_from_slice(&[0, 4]);
    v
}

/// A command line for the node itself (firmware 14 and later).
pub fn run_cli(line: &str) -> Vec<u8> {
    let mut v = vec![cmd::RUN_CLI_COMMAND];
    v.extend_from_slice(clip(line, 170).as_bytes());
    v
}

/// An empty name and secret clear the slot.
pub fn set_channel(idx: u8, name: &str, secret: &[u8; 16]) -> Vec<u8> {
    let mut v = vec![cmd::SET_CHANNEL, idx];
    let mut field = [0u8; 32];
    let name = clip(name, 31).as_bytes();
    field[..name.len()].copy_from_slice(name);
    v.extend_from_slice(&field);
    v.extend_from_slice(secret);
    v
}

/// A hashtag channel's secret: the first half of its name's SHA-256, "#" included.
pub fn hashtag_secret(name: &str) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(name.as_bytes());
    digest[..16].try_into().unwrap_or([0; 16])
}

/// A new private channel's secret.
pub fn random_secret() -> Option<[u8; 16]> {
    let mut s = [0u8; 16];
    getrandom::getrandom(&mut s).ok()?;
    Some(s)
}

/// A secret typed or pasted as 32 hex digits.
pub fn parse_secret(hex: &str) -> Option<[u8; 16]> {
    let digits: Vec<u8> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if digits.len() != 32 {
        return None;
    }
    let mut s = [0u8; 16];
    for (i, pair) in digits.chunks(2).enumerate() {
        s[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(s)
}

/// `s` cut to at most `max` bytes, on a character boundary.
pub fn clip(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}
