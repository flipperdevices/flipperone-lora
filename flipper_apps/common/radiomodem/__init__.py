"""Flipper One LoRa Module host library.

Framing and RPC client for the protobuf radio modem protocol.
"""

from .framing import (
    DELIMITER,
    crc16,
    cobs_encode,
    cobs_decode,
    encode_frame,
    FrameDecoder,
)
from .transport import SerialTransport, TransportError, find_port
from .client import RadioModemClient, RadioModemError

__all__ = [
    "DELIMITER",
    "crc16",
    "cobs_encode",
    "cobs_decode",
    "encode_frame",
    "FrameDecoder",
    "SerialTransport",
    "TransportError",
    "find_port",
    "RadioModemClient",
    "RadioModemError",
]
