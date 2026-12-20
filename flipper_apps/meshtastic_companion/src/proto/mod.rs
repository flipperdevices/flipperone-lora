//! Meshtastic's client API over a serial port: protobuf `ToRadio` and `FromRadio` messages,
//! each framed as 0x94 0xC3, a big-endian u16 length and the message. The node also writes
//! plain text (its log) between frames on the same port; that is skipped.

/// The protobufs, generated from vendor/protobufs by build.rs.
#[allow(clippy::all)]
pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/meshtastic.rs"));
}

use prost::Message;

pub const START1: u8 = 0x94;
pub const START2: u8 = 0xC3;
/// The longest message the node sends or takes.
pub const MAX_FRAME: usize = 512;

/// One `ToRadio`, framed for the wire.
pub fn frame(msg: &pb::ToRadio) -> Vec<u8> {
    let body = msg.encode_to_vec();
    let mut v = Vec::with_capacity(body.len() + 4);
    v.extend_from_slice(&[START1, START2]);
    v.extend_from_slice(&(body.len() as u16).to_be_bytes());
    v.extend_from_slice(&body);
    v
}

/// What wakes the node's serial API before the first frame: a run of START2 bytes.
pub fn wake() -> Vec<u8> {
    vec![START2; 32]
}

/// Splits the node's byte stream into frames; anything else (its log text) is dropped.
#[derive(Default)]
pub struct Deframer {
    buf: Vec<u8>,
}

impl Deframer {
    pub fn push(&mut self, data: &[u8]) -> Vec<pb::FromRadio> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match self.buf.windows(2).position(|w| w == [START1, START2]) {
                None => {
                    // keep a trailing START1, which may be half of the next magic
                    let keep = usize::from(self.buf.last() == Some(&START1));
                    self.buf.drain(..self.buf.len() - keep);
                    break;
                }
                Some(i) => {
                    self.buf.drain(..i);
                }
            }
            if self.buf.len() < 4 {
                break;
            }
            let n = usize::from(u16::from_be_bytes([self.buf[2], self.buf[3]]));
            if n > MAX_FRAME {
                self.buf.drain(..2);
                continue;
            }
            if self.buf.len() < 4 + n {
                break;
            }
            match pb::FromRadio::decode(&self.buf[4..4 + n]) {
                Ok(msg) => {
                    out.push(msg);
                    self.buf.drain(..4 + n);
                }
                // not a frame after all: look past this magic
                Err(_) => {
                    self.buf.drain(..2);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_through_log_text() {
        let to = pb::ToRadio { payload_variant: Some(pb::to_radio::PayloadVariant::WantConfigId(42)) };
        let wire = frame(&to);
        assert_eq!(&wire[..2], &[START1, START2]);
        let from = pb::FromRadio { id: 7, payload_variant: Some(pb::from_radio::PayloadVariant::ConfigCompleteId(42)) };
        let mut bytes = b"INFO | ??:??:?? 3 [Main] booting\r\n".to_vec();
        bytes.extend_from_slice(&[START1, START2]);
        bytes.extend_from_slice(&(from.encoded_len() as u16).to_be_bytes());
        bytes.extend_from_slice(&from.encode_to_vec());
        let mut d = Deframer::default();
        // fed in two pieces, the magic split between them
        let cut = bytes.len() - from.encoded_len() - 3;
        assert!(d.push(&bytes[..cut]).is_empty());
        assert_eq!(d.push(&bytes[cut..]), vec![from]);
    }
}
