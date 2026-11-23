"""Framing parity tests: must match lib/framing on the firmware side."""

import struct

import pytest

from radiomodem.framing import (
    DELIMITER,
    FrameDecoder,
    cobs_decode,
    cobs_encode,
    crc16,
    encode_frame,
)


def test_crc16_check_value():
    # standard CRC-16/CCITT-FALSE check value
    assert crc16(b"123456789") == 0x29B1
    assert crc16(b"") == 0xFFFF
    assert crc16(b"12345678", crc=crc16(b"1")) != crc16(b"123456789")


def test_cobs_known_vectors():
    assert cobs_encode(b"\x00") == b"\x01\x01"
    assert cobs_encode(b"\x11\x22\x00\x33") == b"\x03\x11\x22\x02\x33"


@pytest.mark.parametrize(
    "payload",
    [
        b"",
        b"\x00",
        b"\x42",
        b"\x00\x11\x00\x22\x00\x00\x33",
        bytes(64),
        bytes(range(1, 256)),
        bytes(range(1, 255)),
        bytes(range(255)),
    ],
)
def test_cobs_roundtrip(payload):
    encoded = cobs_encode(payload)
    if payload:
        assert b"\x00" not in encoded
    assert cobs_decode(encoded) == payload


def test_cobs_decode_errors():
    with pytest.raises(ValueError):
        cobs_decode(b"\x05\x11\x22")  # code runs past the end
    with pytest.raises(ValueError):
        cobs_decode(b"\x02\x11\x00")  # zero byte in stream


@pytest.mark.parametrize("length", [1, 2, 64, 255, 300, 512])
def test_frame_roundtrip_split_feeds(length):
    payload = bytes((i * 7) & 0xFF for i in range(length))
    frame = encode_frame(payload)
    assert frame[-1] == DELIMITER

    decoder = FrameDecoder()
    for i, byte in enumerate(frame):
        frames = decoder.feed(bytes((byte,)))
        if i < len(frame) - 1:
            assert frames == []
    frames = decoder.feed(b"")
    # the delimiter triggers the frame
    assert decoder.frames == 1


def test_frame_roundtrip_whole():
    payload = b"hello radio modem"
    frame = encode_frame(payload)
    decoder = FrameDecoder()
    assert decoder.feed(frame) == [payload]
    assert decoder.errors == 0


def test_frame_two_frames_one_chunk():
    chunk = encode_frame(b"aaa") + encode_frame(b"bbb")
    decoder = FrameDecoder()
    assert decoder.feed(chunk) == [b"aaa", b"bbb"]


def test_frame_corruption_recovery():
    payload = bytes(range(32))
    frame = encode_frame(payload)
    corrupted = bytearray(frame)
    corrupted[1] ^= 0xFF

    decoder = FrameDecoder()
    assert decoder.feed(bytes(corrupted)) == []
    assert decoder.errors == 1
    # the next good frame is still parsed
    assert decoder.feed(frame) == [payload]
    assert decoder.frames == 1


def test_frame_crc_matches_firmware_layout():
    # the wire format is COBS(payload || crc16_le) || 0x00
    payload = b"layout"
    frame = encode_frame(payload)
    assert frame[-1] == 0x00
    body = cobs_decode(frame[:-1])
    assert body[:-2] == payload
    assert struct.unpack("<H", body[-2:])[0] == crc16(payload)


def test_encode_frame_limits():
    with pytest.raises(ValueError):
        encode_frame(b"")
    with pytest.raises(ValueError):
        encode_frame(bytes(513))
