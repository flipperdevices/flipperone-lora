"""High level RPC client for the Flipper One LoRa Module."""

from __future__ import annotations

import threading
import time
from typing import Callable

from . import framing
from .generated import radio_modem_pb2 as pb
from .transport import SerialTransport, TransportError, find_port


class RadioModemError(RuntimeError):
    """Raised when the device reports a non-OK status."""

    def __init__(self, status: int, message: str = ""):
        self.status = status
        self.message = message
        name = pb.Status.Name(status) if status else "unknown"
        super().__init__(f"{name}: {message}" if message else name)


class RadioModemClient:
    """Request/response RPC client with asynchronous event delivery.

    Event handler is called from the reader thread for every RadioEvent.
    """

    def __init__(self, port: str | None = None):
        self.port = port or find_port("rpc")
        if not self.port:
            raise TransportError("no radio modem found; pass --port or check USB")
        self._transport = SerialTransport(self.port)
        self._cond = threading.Condition()
        self._responses: dict[int, pb.Response] = {}
        self._events: list[pb.Event] = []
        self._event_handler: Callable[[pb.Event], None] | None = None
        self._next_id = 1

    def open(self) -> "RadioModemClient":
        self._transport.set_callback(self._on_frame)
        self._transport.open()
        return self

    @property
    def transport(self) -> SerialTransport:
        """The serial transport, for connection state and frame counters."""
        return self._transport

    def close(self) -> None:
        self._transport.close()

    def __enter__(self) -> "RadioModemClient":
        return self.open()

    def __exit__(self, *exc) -> None:
        self.close()

    def set_event_handler(self, handler: Callable[[pb.Event], None] | None) -> None:
        self._event_handler = handler

    # ------------------------------------------------------------------
    # Frame dispatch
    # ------------------------------------------------------------------

    def _on_frame(self, payload: bytes) -> None:
        frame = pb.Frame()
        try:
            frame.ParseFromString(payload)
        except Exception:
            return

        which = frame.WhichOneof("frame")
        if which == "response":
            with self._cond:
                self._responses[frame.response.id] = frame.response
                self._cond.notify_all()
        elif which == "event":
            handler = self._event_handler
            if handler is not None:
                handler(frame.event)
            else:
                with self._cond:
                    self._events.append(frame.event)
                    self._cond.notify_all()

    # ------------------------------------------------------------------
    # Request plumbing
    # ------------------------------------------------------------------

    def _request(self, request: pb.Request, timeout: float = 3.0) -> pb.Response:
        with self._cond:
            request.id = self._next_id
            self._next_id = (self._next_id % 0xFFFFFFFF) + 1
            request_id = request.id

        frame = pb.Frame()
        frame.request.CopyFrom(request)
        self._transport.send(frame.SerializeToString())

        deadline = time.monotonic() + timeout
        with self._cond:
            while request_id not in self._responses:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TransportError(f"timeout waiting for response id {request_id}")
                self._cond.wait(remaining)
            response = self._responses.pop(request_id)

        if response.status != pb.STATUS_OK:
            raise RadioModemError(response.status, response.error)
        return response

    def _simple(self, name: str, timeout: float = 3.0) -> pb.Response:
        request = pb.Request()
        getattr(request, name).SetInParent()
        return self._request(request, timeout)

    def poll_events(self, timeout: float = 0.0) -> list[pb.Event]:
        """Drain events when no event handler is installed."""
        with self._cond:
            if not self._events and timeout > 0:
                self._cond.wait(timeout)
            events = self._events[:]
            self._events.clear()
            return events

    # ------------------------------------------------------------------
    # RPC methods
    # ------------------------------------------------------------------

    def ping(self, payload: bytes = b"PING", timeout: float = 1.0) -> bytes:
        request = pb.Request()
        request.ping.payload = payload
        response = self._request(request, timeout)
        return bytes(response.ping.payload)

    def get_device_info(self, timeout: float = 2.0) -> pb.DeviceInfo:
        response = self._simple("get_device_info", timeout)
        return response.device_info

    def limits(self, timeout: float = 2.0) -> tuple[int, int, int, int]:
        """The transmit window the device reports.

        A tuple of ``(freq_min_hz, freq_max_hz, power_min_dbm, power_max_dbm)``.
        The firmware refuses a configuration outside it, so a host tunes and sets
        power inside these rather than by a range of its own. A device whose
        firmware predates the report answers zeros; callers treat that as "no
        window" and fall back to what they used before.
        """
        info = self.get_device_info(timeout)
        return (info.freq_min_hz, info.freq_max_hz, info.power_min_dbm, info.power_max_dbm)

    def get_radio_config(self, timeout: float = 2.0) -> pb.RadioConfig:
        response = self._simple("get_radio_config", timeout)
        return response.radio_config.config

    def set_radio_config(self, config: pb.RadioConfig, timeout: float = 3.0) -> pb.RadioConfig:
        """Apply a full configuration, returns the configuration on the device."""
        request = pb.Request()
        request.set_radio_config.config.CopyFrom(config)
        self._request(request, timeout)
        return self.get_radio_config(timeout)

    def send(self, data: bytes, tx_id: int = 0, timeout_ms: int = 0, timeout: float = 3.0) -> int:
        """Queue a payload for transmission, returns the queue depth."""
        if not 1 <= len(data) <= 255:
            raise ValueError(f"payload must be 1..255 bytes, got {len(data)}")
        request = pb.Request()
        request.send.data = data
        request.send.tx_id = tx_id
        request.send.timeout = timeout_ms
        response = self._request(request, timeout)
        return response.send.queue_depth

    def rx_start(self, timeout_ms: int = 0, single: bool = False, timeout: float = 3.0) -> None:
        request = pb.Request()
        request.rx_start.timeout = timeout_ms
        request.rx_start.single = single
        self._request(request, timeout)

    def rx_stop(self, timeout: float = 3.0) -> None:
        self._simple("rx_stop", timeout)

    def get_stats(self, timeout: float = 2.0) -> pb.RadioStats:
        response = self._simple("get_stats", timeout)
        return response.stats

    def set_stats_period(self, period_ms: int, timeout: float = 2.0) -> int:
        """Set the periodic Event.stats push period, 0 disables it.

        Returns the period applied on the device.
        """
        request = pb.Request()
        request.set_stats_period.period_ms = period_ms
        response = self._request(request, timeout)
        return response.stats_period.period_ms

    def reset_stats(self, timeout: float = 2.0) -> None:
        self._simple("reset_stats", timeout)

    def register_read(self, address: int, length: int = 1, timeout: float = 2.0) -> bytes:
        request = pb.Request()
        request.register_read.address = address
        request.register_read.length = length
        response = self._request(request, timeout)
        return bytes(response.register_read.data)

    def register_write(self, address: int, data: bytes, timeout: float = 2.0) -> None:
        request = pb.Request()
        request.register_write.address = address
        request.register_write.data = data
        self._request(request, timeout)

    def reset_radio(self, timeout: float = 5.0) -> None:
        self._simple("reset_radio", timeout)

    def sleep(self, timeout: float = 2.0) -> None:
        self._simple("sleep", timeout)

    def bootloader(self, timeout: float = 2.0) -> None:
        """Reboot the device into the USB bootloader (BOOTSEL)."""
        self._simple("bootloader", timeout)
        time.sleep(0.2)
        self.close()
