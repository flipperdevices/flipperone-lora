//! The audio packet inside one radio payload.
//!
//! ```text
//! magic | mode | seq | frame_count | flags | body
//! ```
//!
//! The body holds the codec frames, packed one of three ways: fixed size,
//! length-prefixed (Opus, variable frame size) or bit-packed (Codec2 450, whose
//! 18-bit frames would otherwise waste 6 bits each). Five header bytes, so every
//! audio packet starts with the magic byte - that is how a receiver tells it from
//! any other payload on the channel.

/// First byte of every audio packet.
pub const PACKET_MAGIC: u8 = 0x5D;
/// `magic | mode | seq | frame_count | flags`
pub const PACKET_HEADER: usize = 5;
/// `FLAG_LAST`, set on the final packet of a transmission.
pub const FLAG_LAST: u8 = 1 << 0;
/// `SX1262_MAX_PAYLOAD`: the hard limit of one radio packet.
pub const RADIO_MAX_PAYLOAD: usize = 255;

/// How the codec frames sit inside the payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    /// Every frame is `codec_frame_bytes` long.
    Fixed { codec_frame_bytes: usize },
    /// Every frame carries a one-byte length first (Opus).
    LengthPrefixed,
    /// Frames are `codec_frame_bits` wide and packed back to back (Codec2 450).
    BitPacked {
        codec_frame_bytes: usize,
        codec_frame_bits: usize,
    },
}

impl Packing {
    /// Bytes of body one packet of `frames` codec frames takes.
    pub fn body_len(self, frames: usize) -> usize {
        match self {
            Packing::Fixed { codec_frame_bytes } => frames * codec_frame_bytes,
            Packing::LengthPrefixed => frames * (1 + 0), // resolved per frame below
            Packing::BitPacked {
                codec_frame_bits, ..
            } => (frames * codec_frame_bits).div_ceil(8),
        }
    }
}

/// A packet format ready to be used: the packing and the mode's identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketFormat {
    pub mode_index: u8,
    pub frames_per_packet: usize,
    pub packing: Packing,
}

/// Why a packet could not be built or read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PacketError {
    #[error("expected 1..={max} frames, got {got}")]
    FrameCount { max: usize, got: usize },
    #[error("frame {index} is {got} bytes, not {expected}")]
    FrameSize {
        index: usize,
        got: usize,
        expected: usize,
    },
    #[error("payload is {0} bytes, above the {RADIO_MAX_PAYLOAD}-byte limit")]
    TooLarge(usize),
    #[error("short audio packet")]
    Short,
    #[error("bad audio packet magic")]
    BadMagic,
    #[error("packet mode {got} != {expected}")]
    WrongMode { got: u8, expected: u8 },
    #[error("frame count {got} outside 1..={max}")]
    BadCount { got: usize, max: usize },
    #[error("truncated frame data")]
    Truncated,
}

/// Packs fixed-width values MSB-first into a byte buffer.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    /// Bits already in the last byte.
    used: u8,
}

impl BitWriter {
    fn push(&mut self, value: u64, bits: usize) {
        for index in (0..bits).rev() {
            let bit = ((value >> index) & 1) as u8;
            if self.used == 0 {
                self.bytes.push(0);
            }
            let last = self.bytes.len() - 1;
            self.bytes[last] |= bit << (7 - self.used);
            self.used = (self.used + 1) % 8;
        }
    }

    fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// The reading side of [`BitWriter`].
struct BitReader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn take(&mut self, bits: usize) -> u64 {
        let mut value = 0u64;
        for _ in 0..bits {
            let byte = self.position / 8;
            let bit = self.position % 8;
            let current = self.bytes.get(byte).copied().unwrap_or(0);
            value = (value << 1) | u64::from((current >> (7 - bit)) & 1);
            self.position += 1;
        }
        value
    }
}

impl Packing {
    /// True when every frame is the same size, so a full packet always has the
    /// length the airtime table computes.
    pub fn is_fixed_size(&self) -> bool {
        matches!(self, Packing::Fixed { .. } | Packing::BitPacked { .. })
    }
}

impl PacketFormat {
    /// Size of a full packet of this format.
    pub fn payload_len(&self) -> usize {
        match self.packing {
            Packing::Fixed { codec_frame_bytes } => {
                PACKET_HEADER + self.frames_per_packet * codec_frame_bytes
            }
            Packing::LengthPrefixed => unreachable!("length-prefixed size needs the frames"),
            Packing::BitPacked {
                codec_frame_bits, ..
            } => PACKET_HEADER + (self.frames_per_packet * codec_frame_bits).div_ceil(8),
        }
    }

    /// Maximum frames that still fit in one radio packet.
    pub fn max_frames(&self) -> usize {
        let room = RADIO_MAX_PAYLOAD - PACKET_HEADER;
        match self.packing {
            Packing::Fixed { codec_frame_bytes } => (room / codec_frame_bytes).max(1),
            Packing::LengthPrefixed => 1, // each frame's own size decides
            Packing::BitPacked {
                codec_frame_bits, ..
            } => ((room * 8) / codec_frame_bits).max(1),
        }
    }

    /// Build one packet.
    pub fn encode(&self, seq: u8, frames: &[Vec<u8>], last: bool) -> Result<Vec<u8>, PacketError> {
        if frames.is_empty() || frames.len() > self.frames_per_packet {
            return Err(PacketError::FrameCount {
                max: self.frames_per_packet,
                got: frames.len(),
            });
        }

        let body = match self.packing {
            Packing::Fixed { codec_frame_bytes } => {
                let mut body = Vec::with_capacity(frames.len() * codec_frame_bytes);
                for (index, frame) in frames.iter().enumerate() {
                    if frame.len() != codec_frame_bytes {
                        return Err(PacketError::FrameSize {
                            index,
                            got: frame.len(),
                            expected: codec_frame_bytes,
                        });
                    }
                    body.extend_from_slice(frame);
                }
                body
            }
            Packing::LengthPrefixed => {
                let mut body = Vec::new();
                for frame in frames {
                    if frame.len() > 255 {
                        return Err(PacketError::FrameSize {
                            index: 0,
                            got: frame.len(),
                            expected: 255,
                        });
                    }
                    body.push(frame.len() as u8);
                    body.extend_from_slice(frame);
                }
                body
            }
            Packing::BitPacked {
                codec_frame_bytes,
                codec_frame_bits,
            } => {
                // A packet of 20 frames at 18 bits is 360 bits, past any integer
                // type: the bits go into a byte buffer as they come.
                let mut writer = BitWriter::default();
                let unused_per_byte = codec_frame_bytes * 8 - codec_frame_bits;
                for (index, frame) in frames.iter().enumerate() {
                    if frame.len() != codec_frame_bytes {
                        return Err(PacketError::FrameSize {
                            index,
                            got: frame.len(),
                            expected: codec_frame_bytes,
                        });
                    }
                    let raw = frame
                        .iter()
                        .fold(0u64, |acc, &byte| (acc << 8) | u64::from(byte));
                    writer.push(raw >> unused_per_byte, codec_frame_bits);
                }
                writer.finish()
            }
        };

        let mut packet = Vec::with_capacity(PACKET_HEADER + body.len());
        packet.push(PACKET_MAGIC);
        packet.push(self.mode_index);
        packet.push(seq);
        packet.push(frames.len() as u8);
        packet.push(if last { FLAG_LAST } else { 0 });
        packet.extend_from_slice(&body);
        if packet.len() > RADIO_MAX_PAYLOAD {
            return Err(PacketError::TooLarge(packet.len()));
        }
        Ok(packet)
    }

    /// Read one packet back: `(seq, frames, last)`.
    pub fn decode(&self, packet: &[u8]) -> Result<(u8, Vec<Vec<u8>>, bool), PacketError> {
        if packet.len() < PACKET_HEADER {
            return Err(PacketError::Short);
        }
        if packet[0] != PACKET_MAGIC {
            return Err(PacketError::BadMagic);
        }
        if packet[1] != self.mode_index {
            return Err(PacketError::WrongMode {
                got: packet[1],
                expected: self.mode_index,
            });
        }
        let seq = packet[2];
        let count = usize::from(packet[3]);
        let last = packet[4] & FLAG_LAST != 0;
        if count == 0 || count > self.frames_per_packet {
            return Err(PacketError::BadCount {
                got: count,
                max: self.frames_per_packet,
            });
        }

        let body = &packet[PACKET_HEADER..];
        let mut frames = Vec::with_capacity(count);
        match self.packing {
            Packing::Fixed { codec_frame_bytes } => {
                if body.len() < count * codec_frame_bytes {
                    return Err(PacketError::Truncated);
                }
                for i in 0..count {
                    let start = i * codec_frame_bytes;
                    frames.push(body[start..start + codec_frame_bytes].to_vec());
                }
            }
            Packing::LengthPrefixed => {
                let mut pos = 0usize;
                for _ in 0..count {
                    if pos >= body.len() {
                        return Err(PacketError::Truncated);
                    }
                    let len = usize::from(body[pos]);
                    pos += 1;
                    if pos + len > body.len() {
                        return Err(PacketError::Truncated);
                    }
                    frames.push(body[pos..pos + len].to_vec());
                    pos += len;
                }
            }
            Packing::BitPacked {
                codec_frame_bytes,
                codec_frame_bits,
            } => {
                let nbytes = (count * codec_frame_bits).div_ceil(8);
                if body.len() < nbytes {
                    return Err(PacketError::Truncated);
                }
                let mut reader = BitReader::new(&body[..nbytes]);
                let unused_per_byte = codec_frame_bytes * 8 - codec_frame_bits;
                for _ in 0..count {
                    let value = reader.take(codec_frame_bits);
                    let padded = value << unused_per_byte;
                    let bytes = padded.to_be_bytes();
                    frames.push(bytes[8 - codec_frame_bytes..].to_vec());
                }
            }
        }
        Ok((seq, frames, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed() -> PacketFormat {
        PacketFormat {
            mode_index: 4,
            frames_per_packet: 5,
            packing: Packing::Fixed {
                codec_frame_bytes: 4,
            },
        }
    }

    #[test]
    fn fixed_frames_roundtrip() {
        let frames: Vec<Vec<u8>> = (0..5).map(|i| vec![i, i + 1, i + 2, i + 3]).collect();
        let packet = fixed().encode(9, &frames, true).unwrap();
        assert_eq!(packet[0], PACKET_MAGIC);
        assert_eq!(packet.len(), PACKET_HEADER + 20);
        let (seq, decoded, last) = fixed().decode(&packet).unwrap();
        assert_eq!(seq, 9);
        assert_eq!(decoded, frames);
        assert!(last);
    }

    #[test]
    fn bit_packed_frames_roundtrip() {
        let format = PacketFormat {
            mode_index: 0,
            frames_per_packet: 20,
            packing: Packing::BitPacked {
                codec_frame_bytes: 3,
                codec_frame_bits: 18,
            },
        };
        // 18 meaningful bits in a 3-byte frame: the low 6 bits are padding.
        let frames: Vec<Vec<u8>> = (0..20u8)
            .map(|i| {
                let value = (u32::from(i) * 7717) & 0x3_FFFF;
                let padded = value << 6;
                padded.to_be_bytes()[1..].to_vec()
            })
            .collect();
        let packet = format.encode(3, &frames, false).unwrap();
        // 20 * 18 bits = 360 bits = 45 bytes, plus the 5-byte header.
        assert_eq!(packet.len(), PACKET_HEADER + 45);
        let (seq, decoded, last) = format.decode(&packet).unwrap();
        assert_eq!(seq, 3);
        assert!(!last);
        assert_eq!(decoded, frames);
    }

    #[test]
    fn length_prefixed_frames_roundtrip() {
        let format = PacketFormat {
            mode_index: 3,
            frames_per_packet: 4,
            packing: Packing::LengthPrefixed,
        };
        let frames = vec![vec![1u8; 15], vec![2u8; 7], vec![3u8; 15], vec![4u8; 30]];
        let packet = format.encode(1, &frames, true).unwrap();
        assert_eq!(packet.len(), PACKET_HEADER + 4 + 15 + 7 + 15 + 30);
        let (_, decoded, last) = format.decode(&packet).unwrap();
        assert_eq!(decoded, frames);
        assert!(last);
    }

    #[test]
    fn a_packet_of_another_mode_is_refused() {
        let packet = fixed().encode(0, &[vec![0; 4]], false).unwrap();
        let other = PacketFormat {
            mode_index: 1,
            ..fixed()
        };
        assert_eq!(
            other.decode(&packet),
            Err(PacketError::WrongMode {
                got: 4,
                expected: 1
            })
        );
    }

    #[test]
    fn oversized_and_empty_inputs_are_refused() {
        assert_eq!(
            fixed().encode(0, &[], false),
            Err(PacketError::FrameCount { max: 5, got: 0 })
        );
        assert!(matches!(
            fixed().encode(0, &vec![vec![0u8; 4]; 6], false),
            Err(PacketError::FrameCount { .. })
        ));
        assert!(matches!(
            fixed().encode(0, &[vec![0; 3]], false),
            Err(PacketError::FrameSize { .. })
        ));
    }

    #[test]
    fn a_truncated_packet_is_refused() {
        let packet = fixed().encode(0, &vec![vec![7u8; 4]; 5], false).unwrap();
        let short = &packet[..packet.len() - 3];
        assert_eq!(fixed().decode(short), Err(PacketError::Truncated));
    }
}
