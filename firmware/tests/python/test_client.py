"""RadioModemClient tests against a fake device on a pty pair."""

import os
import pty
import threading
import time

import pytest

from radiomodem.client import RadioModemClient, RadioModemError
from radiomodem.framing import FrameDecoder, encode_frame
from radiomodem.generated import radio_modem_pb2 as pb


class FakeDevice:
    """Minimal radio modem emulator on the master side of a pty."""

    def __init__(self, fd: int):
        self.fd = fd
        self.decoder = FrameDecoder()
        self.config: pb.RadioConfig | None = None
        self.rx_active = False
        self.bootloader_requested = False
        self.register_writes: list[tuple[int, bytes]] = []
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, name="fake-device", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()

    def _run(self) -> None:
        while not self._stop.is_set():
            try:
                data = os.read(self.fd, 4096)
            except OSError:
                break
            if data:
                for payload in self.decoder.feed(data):
                    self._handle(payload)

    def _send(self, frame: pb.Frame) -> None:
        os.write(self.fd, encode_frame(frame.SerializeToString()))

    def _event(self) -> pb.Frame:
        frame = pb.Frame()
        return frame

    def _handle(self, payload: bytes) -> None:
        frame = pb.Frame()
        frame.ParseFromString(payload)
        if frame.WhichOneof("frame") != "request":
            return

        request = frame.request
        response = pb.Frame()
        response.response.id = request.id
        response.response.status = pb.STATUS_OK

        which = request.WhichOneof("request")
        if which == "ping":
            response.response.ping.payload = request.ping.payload
        elif which == "get_device_info":
            info = response.response.device_info
            info.protocol_version = 1
            info.firmware_version = "1.0.0"
            info.git_hash = "deadbeef"
            info.target = 170
            info.uid = b"\x01\x02\x03\x04\x05\x06\x07\x08"
            info.max_payload = 255
            info.capabilities = 0x1F
            info.uptime = 12345
            info.freq_min_hz = 150_000_000
            info.freq_max_hz = 960_000_000
            info.power_min_dbm = -9
            info.power_max_dbm = 22
        elif which == "get_radio_config":
            response.response.radio_config.config.CopyFrom(self.config or pb.RadioConfig())
        elif which == "set_radio_config":
            if not request.set_radio_config.HasField("config"):
                response.response.status = pb.STATUS_INVALID_PARAMETER
            else:
                self.config = pb.RadioConfig()
                self.config.CopyFrom(request.set_radio_config.config)
        elif which == "send":
            response.response.send.queue_depth = 1
        elif which == "rx_start":
            self.rx_active = True
        elif which == "rx_stop":
            self.rx_active = False
        elif which == "get_stats":
            stats = response.response.stats
            stats.state = pb.RADIO_STATE_RX if self.rx_active else pb.RADIO_STATE_IDLE
            stats.uptime = 999
            stats.rx_packets = 1
            stats.noise_floor_dbm = -104
        elif which == "reset_stats":
            pass
        elif which == "register_read":
            if request.register_read.length == 0:
                response.response.status = pb.STATUS_INVALID_PARAMETER
            else:
                length = request.register_read.length
                response.response.register_read.data = bytes(
                    (request.register_read.address + i) & 0xFF for i in range(length)
                )
        elif which == "register_write":
            self.register_writes.append(
                (request.register_write.address, bytes(request.register_write.data))
            )
        elif which in ("reset_radio", "sleep"):
            pass
        elif which == "bootloader":
            self.bootloader_requested = True
        else:
            response.response.status = pb.STATUS_UNSUPPORTED

        self._send(response)

        # loop transmitted packets back as tx confirmation and rx event
        if which == "send":
            data = bytes(request.send.data)

            tx_frame = pb.Frame()
            tx_frame.event.tx_done.tx_id = request.send.tx_id
            tx_frame.event.tx_done.timestamp = 1000
            tx_frame.event.tx_done.airtime = 42000
            tx_frame.event.tx_done.status = pb.STATUS_OK
            tx_frame.event.tx_done.queue_depth = 0
            self._send(tx_frame)

            rx_frame = pb.Frame()
            rx = rx_frame.event.rx_packet
            rx.data = data
            rx.rssi = -60.5
            rx.snr = 8.25
            rx.frequency_error = -120
            rx.timestamp = 1010
            rx.crc_ok = True
            rx.sequence = 7
            self._send(rx_frame)


@pytest.fixture()
def device_link():
    master, slave = pty.openpty()
    device = FakeDevice(master)
    port = os.ttyname(slave)
    client = RadioModemClient(port)
    client.open()
    try:
        yield device, client
    finally:
        client.close()
        device.stop()
        os.close(master)
        os.close(slave)


def test_ping(device_link):
    _, client = device_link
    assert client.ping(b"hello") == b"hello"


def test_device_info(device_link):
    _, client = device_link
    info = client.get_device_info()
    assert info.protocol_version == 1
    assert info.firmware_version == "1.0.0"
    assert info.max_payload == 255
    assert len(info.uid) == 8


def test_device_reports_its_transmit_window(device_link):
    _, client = device_link
    assert client.limits() == (150_000_000, 960_000_000, -9, 22)


def test_radio_config_roundtrip(device_link):
    _, client = device_link

    config = pb.RadioConfig()
    config.modulation = pb.MODULATION_LORA
    config.frequency = 868_300_000
    config.tx_power = 14
    config.preamble_length = 8
    config.lora.spreading_factor = 9
    config.lora.bandwidth_hz = 125_000
    config.lora.coding_rate = pb.LORA_CR_4_5
    config.lora.sync_word = 0x12
    config.lora.crc_enabled = True

    applied = client.set_radio_config(config)
    assert applied.frequency == 868_300_000
    assert applied.lora.spreading_factor == 9
    assert applied.lora.bandwidth_hz == 125_000


def test_send_loopback_events(device_link):
    _, client = device_link

    events: list[pb.Event] = []
    done = threading.Event()

    def handler(event: pb.Event) -> None:
        events.append(event)
        if len(events) >= 2:
            done.set()

    client.set_event_handler(handler)
    payload = b"\x01\x02\x03\x04"
    assert client.send(payload, tx_id=5) == 1

    assert done.wait(2.0), "no loopback events"
    client.set_event_handler(None)

    kinds = [e.WhichOneof("event") for e in events]
    assert "tx_done" in kinds
    assert "rx_packet" in kinds

    tx_done = next(e.tx_done for e in events if e.WhichOneof("event") == "tx_done")
    assert tx_done.tx_id == 5
    assert tx_done.status == pb.STATUS_OK

    rx = next(e.rx_packet for e in events if e.WhichOneof("event") == "rx_packet")
    assert bytes(rx.data) == payload
    assert rx.crc_ok
    assert rx.rssi == pytest.approx(-60.5)


def test_rx_start_stop(device_link):
    device, client = device_link
    client.rx_start(timeout_ms=0, single=False)
    assert device.rx_active
    client.rx_stop()
    assert not device.rx_active


def test_register_access(device_link):
    device, client = device_link
    assert client.register_read(0x06C0, 4) == bytes((0xC0, 0xC1, 0xC2, 0xC3))
    client.register_write(0x06C0, b"\xAA\xBB")
    assert device.register_writes == [(0x06C0, b"\xAA\xBB")]

    with pytest.raises(RadioModemError):
        client.register_read(0x06C0, 0)


def test_stats(device_link):
    _, client = device_link
    stats = client.get_stats()
    assert stats.uptime == 999
    # The background floor is signed: it is a dBm reading, not a magnitude.
    assert stats.noise_floor_dbm == -104


def test_bootloader_request(device_link):
    device, client = device_link
    client.bootloader()
    assert device.bootloader_requested
