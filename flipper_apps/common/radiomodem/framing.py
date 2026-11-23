"""RPC stream framing: COBS(payload || crc16_le) + 0x00 delimiter.

Must stay in sync with lib/framing on the firmware side.
"""

from __future__ import annotations

import struct

DELIMITER = 0x00
MAX_PAYLOAD = 512


def crc16(data: bytes, crc: int = 0xFFFF) -> int:
    """CRC-16/CCITT-FALSE: poly 0x1021, init 0xFFFF, no reflection."""
    for byte in data:
        crc ^= byte << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) & 0xFFFF if crc & 0x8000 else (crc << 1) & 0xFFFF
    return crc


def cobs_encode(data: bytes) -> bytes:
    """Consistent Overhead Byte Stuffing."""
    if not data:
        return b""

    out = bytearray()
    code_index = 0
    out.append(0)  # placeholder for the code byte
    code = 1

    for byte in data:
        if byte == 0:
            out[code_index] = code
            code_index = len(out)
            out.append(0)
            code = 1
        else:
            out.append(byte)
            code += 1
            if code == 0xFF:
                out[code_index] = code
                code_index = len(out)
                out.append(0)
                code = 1

    out[code_index] = code
    return bytes(out)


def cobs_decode(data: bytes) -> bytes:
    """Decode a COBS stream (without trailing delimiter)."""
    out = bytearray()
    index = 0

    while index < len(data):
        code = data[index]
        if code == 0:
            raise ValueError("zero byte in COBS stream")
        if index + code > len(data):
            raise ValueError("truncated COBS stream")
        out.extend(data[index + 1 : index + code])
        index += code
        if code != 0xFF and index < len(data):
            out.append(0)

    return bytes(out)


def encode_frame(payload: bytes) -> bytes:
    """Encode one frame, including the trailing delimiter byte."""
    if not payload or len(payload) > MAX_PAYLOAD:
        raise ValueError(f"payload must be 1..{MAX_PAYLOAD} bytes, got {len(payload)}")

    body = payload + struct.pack("<H", crc16(payload))
    return cobs_encode(body) + bytes((DELIMITER,))


class FrameDecoder:
    """Incremental frame parser. Feed arbitrary chunks, collect frames."""

    def __init__(self) -> None:
        self._buf = bytearray()
        self.frames = 0
        self.errors = 0

    def reset(self) -> None:
        self._buf.clear()

    def feed(self, data: bytes) -> list[bytes]:
        out: list[bytes] = []
        for byte in data:
            if byte == DELIMITER:
                frame = self._process()
                if frame is not None:
                    out.append(frame)
            else:
                self._buf.append(byte)
                if len(self._buf) > MAX_PAYLOAD * 2 + 8:
                    # oversized garbage, resync on the next delimiter
                    self._buf.clear()
                    self.errors += 1
        return out

    def _process(self) -> bytes | None:
        if not self._buf:
            return None

        buf = bytes(self._buf)
        self._buf.clear()

        try:
            decoded = cobs_decode(buf)
        except ValueError:
            self.errors += 1
            return None

        if len(decoded) < 2:
            self.errors += 1
            return None

        payload, crc_bytes = decoded[:-2], decoded[-2:]
        (crc_rx,) = struct.unpack("<H", crc_bytes)
        if crc16(payload) != crc_rx:
            self.errors += 1
            return None

        self.frames += 1
        return payload
