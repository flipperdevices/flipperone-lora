"""Serial transport for the radio modem RPC protocol."""

from __future__ import annotations

import threading
from dataclasses import dataclass
from typing import Callable

import serial
from serial.tools import list_ports

from .framing import FrameDecoder, encode_frame

# USB identity, see lib/tusb/usb_descriptors.c
USB_VID = 0x37C1
USB_PID = 0xF132

RPC_INTERFACE_NAME = "Radio Modem RPC"
CLI_INTERFACE_NAME = "Radio Modem CLI"


class TransportError(RuntimeError):
    pass


@dataclass(frozen=True)
class PortInfo:
    device: str
    description: str
    vid: int | None
    pid: int | None
    interface: str | None
    serial_number: str | None


def discover_ports() -> list[PortInfo]:
    ports = []
    for p in list_ports.comports():
        ports.append(
            PortInfo(
                device=p.device,
                description=p.description or "",
                vid=p.vid,
                pid=p.pid,
                interface=p.interface,
                serial_number=p.serial_number,
            )
        )
    ports.sort(key=lambda p: p.device)
    return ports


def find_port(kind: str = "rpc") -> str | None:
    """Return the port of the requested interface (rpc or cli).

    Prefers the USB interface string, then the VID/PID pair.
    """
    interface_name = RPC_INTERFACE_NAME if kind == "rpc" else CLI_INTERFACE_NAME
    ports = discover_ports()

    for p in ports:
        if p.interface == interface_name:
            return p.device

    for p in ports:
        if p.vid == USB_VID and p.pid == USB_PID:
            return p.device

    acm = [p.device for p in ports if "ttyACM" in p.device]
    if len(acm) == 1:
        return acm[0]
    if len(ports) == 1:
        return ports[0].device
    return None


class SerialTransport:
    """Byte transport with one reader thread.

    Decoded frames are passed to the callback from the reader thread.
    """

    def __init__(self, port: str, baudrate: int = 115200):
        self.port = port
        self.baudrate = baudrate
        self._ser: serial.Serial | None = None
        self._decoder = FrameDecoder()
        self._callback: Callable[[bytes], None] | None = None
        self._thread: threading.Thread | None = None
        self._stop = threading.Event()
        self._write_lock = threading.Lock()
        self.connected = False
        self.tx_frames = 0
        self.rx_frames = 0

    def open(self) -> None:
        try:
            self._ser = serial.Serial(self.port, self.baudrate, timeout=0.02, write_timeout=0.5)
        except serial.SerialException as exc:
            raise TransportError(f"cannot open {self.port}: {exc}") from exc

        self._ser.reset_input_buffer()
        self._decoder.reset()
        self.connected = True
        self._stop.clear()
        self._thread = threading.Thread(target=self._reader, name="radio-modem-rx", daemon=True)
        self._thread.start()

    def close(self) -> None:
        self._stop.set()
        if self._thread and self._thread.is_alive():
            self._thread.join(timeout=1.0)
        self.connected = False
        if self._ser is not None:
            try:
                self._ser.close()
            except (serial.SerialException, OSError):
                pass
            self._ser = None

    def __enter__(self) -> "SerialTransport":
        self.open()
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def set_callback(self, callback: Callable[[bytes], None] | None) -> None:
        self._callback = callback

    @property
    def crc_errors(self) -> int:
        """Frames dropped by the decoder (bad CRC or undecodable COBS)."""
        return int(self._decoder.errors)

    def send(self, payload: bytes) -> None:
        if self._ser is None or not self.connected:
            raise TransportError("serial port is not open")

        frame = encode_frame(payload)
        try:
            with self._write_lock:
                self._ser.write(frame)
            self.tx_frames += 1
        except (serial.SerialException, OSError) as exc:
            self.connected = False
            raise TransportError(f"serial write failed: {exc}") from exc

    def _reader(self) -> None:
        ser = self._ser
        assert ser is not None
        while not self._stop.is_set():
            try:
                waiting = ser.in_waiting
                data = ser.read(waiting if waiting else 1)
            except (serial.SerialException, OSError):
                self.connected = False
                break
            if not data:
                continue

            for frame in self._decoder.feed(data):
                self.rx_frames += 1
                callback = self._callback
                if callback is not None:
                    try:
                        callback(frame)
                    except Exception:  # never kill the reader thread
                        pass
