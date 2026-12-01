#!/usr/bin/env python3
"""Radio sniffer - listen to all packets on a channel.

Configures the radio modulation parameters, starts continuous reception
and prints every received packet with its metadata.

Examples:
    ./sniffer.py --freq 868.3M --sf 9 --bw 125k
    ./sniffer.py --freq 433.92M --modulation fsk --bitrate 19200 --dev 4800
"""

from __future__ import annotations

import argparse
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "common"))

from radiomodem import RadioModemClient, TransportError  # noqa: E402
from radiomodem.generated import radio_modem_pb2 as pb  # noqa: E402


def parse_frequency(value: str) -> int:
    """Accept Hz, or a number with k/M/G suffix (e.g. 868.3M)."""
    value = value.strip().lower()
    multiplier = 1
    for suffix, mult in (("g", 1_000_000_000), ("m", 1_000_000), ("k", 1_000)):
        if value.endswith(suffix):
            multiplier = mult
            value = value[:-1]
            break
    return int(float(value) * multiplier)


def parse_hz(value: str) -> int:
    return parse_frequency(value)


def build_config(args: argparse.Namespace) -> pb.RadioConfig:
    config = pb.RadioConfig()
    config.frequency = args.freq
    config.tx_power = args.power
    config.tx_ramp = pb.PA_RAMP_200US
    config.rx_boosted_gain = args.rx_gain_boost
    config.preamble_length = args.preamble

    if args.modulation == "lora":
        config.modulation = pb.MODULATION_LORA
        config.lora.spreading_factor = args.sf
        config.lora.bandwidth_hz = args.bw
        config.lora.coding_rate = args.cr - 5
        config.lora.low_data_rate_optimize = args.ldro
        config.lora.sync_word = args.sync_word
        config.lora.crc_enabled = not args.no_crc
    else:
        config.modulation = pb.MODULATION_FSK
        config.fsk.bit_rate = args.bitrate
        config.fsk.frequency_deviation = args.dev
        config.fsk.rx_bandwidth = args.rxbw
        config.fsk.shaping = args.shaping
        config.fsk.preamble_detect = args.preamble_detect
        config.fsk.sync_word = bytes.fromhex(args.sync)
        config.fsk.crc = args.crc
        config.fsk.whitening = not args.no_whitening

    return config


def format_hex(data: bytes) -> str:
    return " ".join(f"{b:02x}" for b in data)


def format_ascii(data: bytes) -> str:
    return "".join(chr(b) if 32 <= b < 127 else "." for b in data)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", help="serial port of the RPC interface (autodetected by default)")
    parser.add_argument("--freq", type=parse_frequency, required=True, help="frequency, Hz or k/M/G suffix")
    parser.add_argument("--modulation", choices=("lora", "fsk"), default="lora")
    parser.add_argument("--power", type=int, default=14, help="tx power in dBm (not used, kept for config completeness)")

    lora = parser.add_argument_group("LoRa parameters")
    lora.add_argument("--sf", type=int, default=9, help="spreading factor 5..12")
    lora.add_argument("--bw", type=parse_hz, default=125_000, help="bandwidth, Hz or k/M suffix")
    lora.add_argument("--cr", type=int, default=5, help="coding rate denominator 5..8")
    lora.add_argument("--ldro", action="store_true", help="force low data rate optimization")
    lora.add_argument("--sync-word", type=lambda s: int(s, 0), default=0x12, help="LoRa sync word byte")
    lora.add_argument("--no-crc", action="store_true", help="disable LoRa payload CRC")

    fsk = parser.add_argument_group("GFSK parameters")
    fsk.add_argument("--bitrate", type=int, default=19_200, help="bit rate in bps")
    fsk.add_argument("--dev", type=int, default=4_800, help="frequency deviation in Hz")
    fsk.add_argument("--rxbw", type=parse_hz, default=29_300, help="rx bandwidth, Hz or k/M suffix")
    fsk.add_argument("--shaping", type=int, choices=(0, 1, 2, 3, 4), default=2, help="0 none, 1..4 = BT 0.3/0.5/0.7/1.0")
    fsk.add_argument("--preamble-detect", type=int, choices=(0, 1, 2, 3, 4), default=2, help="0 off, 1..4 = 8/16/24/32 bits")
    fsk.add_argument("--sync", default="930b51de", help="sync word as hex string (0..8 bytes)")
    fsk.add_argument("--crc", type=int, choices=(0, 1, 2, 3, 4), default=2, help="0 off, 1/2 = 1/2 bytes, 3/4 = inverted")
    fsk.add_argument("--no-whitening", action="store_true", help="disable data whitening")

    common = parser.add_argument_group("common")
    common.add_argument("--preamble", type=int, default=8, help="preamble length (symbols or bits)")
    common.add_argument("--rx-gain-boost", action="store_true", help="enable boosted rx gain")
    common.add_argument("--count", type=int, default=0, help="stop after N packets (0 = run forever)")
    common.add_argument("--timeout", type=float, default=0, help="stop after N seconds (0 = run forever)")

    args = parser.parse_args()

    try:
        client = RadioModemClient(args.port)
    except (TransportError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    with client:
        info = client.get_device_info()
        print(f"device: firmware {info.firmware_version} ({info.git_hash}), uid {info.uid.hex()}")
        print(f"        protocol v{info.protocol_version}, max payload {info.max_payload}")

        # The board's own window, when the firmware reports one. A firmware that
        # predates it answers zeros, and then nothing is enforced here.
        if info.freq_max_hz > info.freq_min_hz and info.freq_min_hz > 0:
            print(
                f"        range {info.freq_min_hz / 1e6:.3f}..{info.freq_max_hz / 1e6:.3f} MHz, "
                f"{info.power_min_dbm}..{info.power_max_dbm} dBm"
            )
            if not info.freq_min_hz <= args.freq <= info.freq_max_hz:
                print(
                    f"error: {args.freq / 1e6:.3f} MHz is outside what the device transmits on "
                    f"({info.freq_min_hz / 1e6:.3f}..{info.freq_max_hz / 1e6:.3f} MHz)",
                    file=sys.stderr,
                )
                return 1
        if info.power_max_dbm > info.power_min_dbm:
            if not info.power_min_dbm <= args.power <= info.power_max_dbm:
                print(
                    f"error: {args.power} dBm is outside what the device transmits at "
                    f"({info.power_min_dbm}..{info.power_max_dbm} dBm)",
                    file=sys.stderr,
                )
                return 1

        config = client.set_radio_config(build_config(args))
        print(f"listening on {config.frequency / 1e6:.6f} MHz ({args.modulation}), Ctrl+C to stop")

        packets = 0
        start = time.monotonic()
        stop_event = threading.Event()

        def on_event(event: pb.Event) -> None:
            nonlocal packets
            if event.WhichOneof("event") != "rx_packet":
                return
            rx = event.rx_packet
            packets += 1
            print(
                f"[{time.monotonic() - start:9.3f}] #{rx.sequence:<5} "
                f"{len(rx.data):3d}B rssi={rx.rssi:6.1f}dBm snr={rx.snr:5.2f}dB "
                f"ferr={rx.frequency_error:6d}Hz crc={'ok ' if rx.crc_ok else 'BAD'} | "
                f"{format_hex(bytes(rx.data))} | {format_ascii(bytes(rx.data))}"
            )
            if args.count and packets >= args.count:
                stop_event.set()

        client.set_event_handler(on_event)
        client.rx_start(timeout_ms=0, single=False)

        try:
            while not stop_event.is_set():
                time.sleep(0.2)
                if args.timeout and (time.monotonic() - start) >= args.timeout:
                    break
        except KeyboardInterrupt:
            pass
        finally:
            client.set_event_handler(None)
            client.rx_stop()

        stats = client.get_stats()
        print(f"done: {packets} packets shown, device stats: rx {stats.rx_packets}, crc errors {stats.rx_crc_errors}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
