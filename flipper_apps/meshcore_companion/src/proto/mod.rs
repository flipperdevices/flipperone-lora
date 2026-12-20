//! MeshCore companion protocol, as `examples/companion_radio` speaks it over a serial port.
//!
//! The host writes `<` + u16 LE length + payload, the node answers `>` + u16 LE length + payload.
//! A command gets one reply (or, for the contact list, a start, the contacts and an end);
//! codes 0x80 and up are pushes the node sends on its own.

mod commands;
mod events;

pub use commands::*;
pub use events::*;

pub const APP_VER: u8 = 3;

const MAX_FRAME: usize = 255;

pub mod cmd {
    pub const APP_START: u8 = 1;
    pub const SEND_TXT_MSG: u8 = 2;
    pub const SEND_CHANNEL_TXT_MSG: u8 = 3;
    pub const GET_CONTACTS: u8 = 4;
    pub const SET_DEVICE_TIME: u8 = 6;
    pub const SEND_SELF_ADVERT: u8 = 7;
    pub const SET_ADVERT_NAME: u8 = 8;
    pub const ADD_UPDATE_CONTACT: u8 = 9;
    pub const SYNC_NEXT_MESSAGE: u8 = 10;
    pub const SET_RADIO_PARAMS: u8 = 11;
    pub const SET_RADIO_TX_POWER: u8 = 12;
    pub const RESET_PATH: u8 = 13;
    pub const SET_ADVERT_LATLON: u8 = 14;
    pub const REMOVE_CONTACT: u8 = 15;
    pub const SHARE_CONTACT: u8 = 16;
    pub const REBOOT: u8 = 19;
    pub const GET_BATT_AND_STORAGE: u8 = 20;
    pub const DEVICE_QUERY: u8 = 22;
    pub const SEND_LOGIN: u8 = 26;
    pub const SEND_STATUS_REQ: u8 = 27;
    pub const LOGOUT: u8 = 29;
    pub const GET_CHANNEL: u8 = 31;
    pub const SET_CHANNEL: u8 = 32;
    pub const SET_OTHER_PARAMS: u8 = 38;
    pub const SEND_BINARY_REQ: u8 = 50;
    pub const GET_STATS: u8 = 56;
    pub const SET_AUTOADD_CONFIG: u8 = 58;
    pub const GET_AUTOADD_CONFIG: u8 = 59;
    pub const RUN_CLI_COMMAND: u8 = 66;
}

pub mod txt {
    pub const PLAIN: u8 = 0;
    /// A command for a repeater or room server the app is logged in to; its reply comes
    /// back the same way.
    pub const CLI: u8 = 1;
    pub const SIGNED_PLAIN: u8 = 2;
}

/// `SET_OTHER_PARAMS` and `SELF_INFO`'s telemetry byte: base, location, environment in
/// bits 0-1, 2-3, 4-5, each one of these.
pub mod telemetry {
    pub const DENY: u8 = 0;
    pub const FAVOURITES: u8 = 1;
    pub const ALL: u8 = 2;
}

/// `SET_AUTOADD_CONFIG`: which kinds of node a heard advert adds when auto-add is off.
pub mod autoadd {
    pub const OVERWRITE_OLDEST: u8 = 1 << 0;
    pub const CHAT: u8 = 1 << 1;
    pub const REPEATER: u8 = 1 << 2;
    pub const ROOM: u8 = 1 << 3;
    pub const SENSOR: u8 = 1 << 4;
}

/// A contact's flags.
pub const FAVOURITE: u8 = 1;

/// The secret of the channel every node starts with, "Public".
pub const PUBLIC_SECRET: [u8; 16] = [
    0x8b, 0x33, 0x87, 0xe9, 0xc5, 0xcd, 0xea, 0x6a, 0xc9, 0xe5, 0xed, 0xba, 0xa1, 0x15, 0xcd, 0x72,
];

pub mod adv {
    pub const CHAT: u8 = 1;
    pub const REPEATER: u8 = 2;
    pub const ROOM: u8 = 3;
    pub const SENSOR: u8 = 4;
}

/// One command, framed for the wire.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 3);
    v.push(b'<');
    v.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    v.extend_from_slice(payload);
    v
}

/// Splits the node's byte stream into frames; bytes before a `>` are dropped.
#[derive(Default)]
pub struct Deframer {
    buf: Vec<u8>,
}

impl Deframer {
    pub fn push(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match self.buf.iter().position(|&b| b == b'>') {
                None => {
                    self.buf.clear();
                    break;
                }
                Some(i) => {
                    self.buf.drain(..i);
                }
            }
            if self.buf.len() < 3 {
                break;
            }
            let n = u16::from_le_bytes([self.buf[1], self.buf[2]]) as usize;
            if n == 0 || n > MAX_FRAME {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < 3 + n {
                break;
            }
            out.push(self.buf[3..3 + n].to_vec());
            self.buf.drain(..3 + n);
        }
        out
    }
}

#[cfg(test)]
mod tests;
