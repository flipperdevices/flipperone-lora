//! Stream framing: `COBS(payload || crc16_le) + 0x00`.
//!
//! Mirrors `lib/framing` in the firmware: CRC-16/CCITT-FALSE over the serialized
//! protobuf, little endian, then consistent-overhead byte stuffing and a zero
//! delimiter.

/// The delimiter that ends every frame.
pub const DELIMITER: u8 = 0x00;

/// Largest serialized frame the firmware accepts (`lib/framing`).
pub const MAX_PAYLOAD: usize = 512;

/// CRC-16/CCITT-FALSE: polynomial 0x1021, init 0xFFFF, no reflection.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Consistent Overhead Byte Stuffing.
pub fn cobs_encode(data: &[u8]) -> Vec<u8> {
    if data.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(data.len() + data.len() / 254 + 1);
    // Placeholder for the code byte of the current block.
    out.push(0);
    let mut code_index = 0;
    let mut code: u8 = 1;

    for &byte in data {
        if byte == 0 {
            out[code_index] = code;
            code_index = out.len();
            out.push(0);
            code = 1;
        } else {
            out.push(byte);
            code = code.wrapping_add(1);
            if code == 0xFF {
                out[code_index] = code;
                code_index = out.len();
                out.push(0);
                code = 1;
            }
        }
    }
    out[code_index] = code;
    out
}

/// Decode a COBS stream (without the trailing delimiter).
pub fn cobs_decode(data: &[u8]) -> Result<Vec<u8>, FrameError> {
    let mut out = Vec::with_capacity(data.len());
    let mut index = 0;
    while index < data.len() {
        let code = data[index];
        if code == 0 {
            return Err(FrameError::ZeroInCobs);
        }
        let end = index + usize::from(code);
        if end > data.len() {
            return Err(FrameError::TruncatedCobs);
        }
        out.extend_from_slice(&data[index + 1..end]);
        index = end;
        // A 0xFF code carries no implicit zero after it.
        if code != 0xFF && index < data.len() {
            out.push(0);
        }
    }
    Ok(out)
}

/// Everything the frame layer can refuse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    #[error("payload must be 1..={MAX_PAYLOAD} bytes")]
    BadLength,
    #[error("zero byte inside a COBS block")]
    ZeroInCobs,
    #[error("truncated COBS block")]
    TruncatedCobs,
    #[error("frame shorter than its CRC")]
    TooShort,
    #[error("CRC mismatch")]
    BadCrc,
}

/// Encode one frame, delimiter included.
pub fn encode_frame(payload: &[u8]) -> Result<Vec<u8>, FrameError> {
    if payload.is_empty() || payload.len() > MAX_PAYLOAD {
        return Err(FrameError::BadLength);
    }
    let mut body = Vec::with_capacity(payload.len() + 2);
    body.extend_from_slice(payload);
    body.extend_from_slice(&crc16(payload).to_le_bytes());
    let mut frame = cobs_encode(&body);
    frame.push(DELIMITER);
    Ok(frame)
}

/// Incremental frame parser: feed arbitrary chunks, collect complete frames.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
    /// Frames dropped since the decoder was made.
    pub errors: u32,
    /// Frames accepted since the decoder was made.
    pub frames: u32,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.buf.clear();
    }

    /// Feed bytes from the port; returns every frame they completed.
    pub fn feed(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &byte in data {
            if byte == DELIMITER {
                if let Some(frame) = self.process() {
                    out.push(frame);
                }
            } else {
                self.buf.push(byte);
                if self.buf.len() > MAX_PAYLOAD * 2 + 8 {
                    // Oversized garbage: resync on the next delimiter.
                    self.buf.clear();
                    self.errors += 1;
                }
            }
        }
        out
    }

    fn process(&mut self) -> Option<Vec<u8>> {
        if self.buf.is_empty() {
            return None;
        }
        let raw = std::mem::take(&mut self.buf);
        let decoded = match cobs_decode(&raw) {
            Ok(decoded) => decoded,
            Err(_) => {
                self.errors += 1;
                return None;
            }
        };
        if decoded.len() < 3 {
            // One payload byte plus the two CRC bytes is the shortest frame.
            self.errors += 1;
            return None;
        }
        let split = decoded.len() - 2;
        let (payload, crc_bytes) = decoded.split_at(split);
        let rx = u16::from_le_bytes([crc_bytes[0], crc_bytes[1]]);
        if crc16(payload) != rx {
            self.errors += 1;
            return None;
        }
        self.frames += 1;
        Some(payload.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_known_value() {
        // "123456789" under CRC-16/CCITT-FALSE.
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn cobs_roundtrip_with_zeroes() {
        for data in [
            &b"hello"[..],
            &[0u8, 0, 0][..],
            &[1, 0, 2, 0, 0, 3][..],
            &vec![0x11u8; 300][..],
        ] {
            let encoded = cobs_encode(data);
            assert!(!encoded.contains(&0), "encoded stream must be zero-free");
            assert_eq!(cobs_decode(&encoded).unwrap(), data);
        }
    }

    #[test]
    fn frame_roundtrip_through_the_decoder() {
        let payload = b"radio modem frame";
        let frame = encode_frame(payload).unwrap();
        assert_eq!(*frame.last().unwrap(), DELIMITER);
        let mut decoder = FrameDecoder::new();
        let frames = decoder.feed(&frame);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0], payload);
        assert_eq!(decoder.errors, 0);
    }

    #[test]
    fn a_frame_split_across_chunks_is_reassembled() {
        let payload = vec![0x5au8; 200];
        let frame = encode_frame(&payload).unwrap();
        let mut decoder = FrameDecoder::new();
        let mut out = Vec::new();
        for chunk in frame.chunks(7) {
            out.extend(decoder.feed(chunk));
        }
        assert_eq!(out.len(), 1);
        assert_eq!(out[0], payload);
    }

    #[test]
    fn a_corrupted_frame_is_dropped_not_delivered() {
        let mut frame = encode_frame(b"payload").unwrap();
        frame[3] ^= 0xFF;
        let mut decoder = FrameDecoder::new();
        assert!(decoder.feed(&frame).is_empty());
        assert_eq!(decoder.errors, 1);
    }

    #[test]
    fn garbage_between_frames_does_not_break_resync() {
        let mut stream = vec![0xAA, 0xBB, 0x00];
        stream.extend(encode_frame(b"real").unwrap());
        let mut decoder = FrameDecoder::new();
        let frames = decoder.feed(&stream);
        assert_eq!(frames, vec![b"real".to_vec()]);
    }

    #[test]
    fn empty_and_oversized_payloads_are_refused() {
        assert_eq!(encode_frame(b""), Err(FrameError::BadLength));
        assert_eq!(
            encode_frame(&vec![1u8; MAX_PAYLOAD + 1]),
            Err(FrameError::BadLength)
        );
    }
}
