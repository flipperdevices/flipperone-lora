#!/usr/bin/env python3
"""End-to-end: the TUI receives from a second board while recording.

Board A runs the panel with ``--record``, board B keys up with the Rust link, and
the test asserts the panel counted the packets and the WAV holds real audio - the
level and pitch tell a working decode from silence.

    python3 scripts/tui_rx_check.py --rx-port /dev/ttyACM2 --tx-port /dev/ttyACM0
"""

from __future__ import annotations

import argparse
import math
import os
import struct
import subprocess
import sys
import time
import wave

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from tui_hw_check import Panel  # noqa: E402

TUI = os.environ.get("PTTRADIO_TUI", "./target/release/pttradio-tui")
TX = os.environ.get("PTTRADIO_TX", "./target/release/examples/air_check")


def analyse(path: str) -> tuple[float, float, float]:
    """(seconds, loudest-window RMS in dBFS, dominant tone of that window in Hz).

    The pitch comes from the strongest FFT bin, not zero crossings: a 3.2 kbit/s
    vocoder leaves enough high-frequency noise that crossings count the noise and
    report a pitch that is not there.
    """
    with wave.open(path) as wav:
        rate = wav.getframerate()
        frames = wav.getnframes()
        raw = wav.readframes(frames)
    samples = struct.unpack(f"<{len(raw) // 2}h", raw)
    window = rate // 2
    best_rms, best_at = 0.0, 0
    for start in range(0, max(1, len(samples) - window), window // 2):
        chunk = samples[start : start + window]
        if not chunk:
            break
        rms = math.sqrt(sum(float(v) * v for v in chunk) / len(chunk))
        if rms > best_rms:
            best_rms, best_at = rms, start
    chunk = samples[best_at : best_at + window]
    pitch = dominant_hz(chunk, rate)
    dbfs = 20.0 * math.log10(best_rms / 32768.0 + 1e-12)
    return frames / rate, dbfs, pitch


def dominant_hz(chunk: tuple[int, ...], rate: int) -> float:
    """The frequency of the strongest bin, by a textbook DFT of the loud window."""
    n = len(chunk)
    if n == 0:
        return 0.0
    # A Hann window keeps the sidebands from competing with the tone itself.
    windowed = [
        chunk[i] * (0.5 - 0.5 * math.cos(2.0 * math.pi * i / (n - 1))) for i in range(n)
    ]
    # The tone the test injects lives in the speech band, and scanning only that
    # band keeps the transform cheap and free of the vocoder's high-frequency
    # noise, which would otherwise win the peak.
    low_step = int(200 / (rate / n))
    high_step = int(3000 / (rate / n))
    best_power, best_hz = 0.0, 0.0
    for step in range(low_step, high_step):
        omega = 2.0 * math.pi * step / n
        real = imag = 0.0
        for i, sample in enumerate(windowed):
            real += sample * math.cos(omega * i)
            imag -= sample * math.sin(omega * i)
        power = real * real + imag * imag
        if power > best_power:
            best_power, best_hz = power, step * rate / n
    return best_hz


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--rx-port", default="/dev/ttyACM2")
    parser.add_argument("--tx-port", default="/dev/ttyACM0")
    parser.add_argument("--mode", default="high")
    parser.add_argument("--tone", default="1000")
    parser.add_argument("--seconds", default="4")
    parser.add_argument("--wav", default="/tmp/tui_rx.wav")
    args = parser.parse_args()

    if os.path.exists(args.wav):
        os.remove(args.wav)

    print("starting the panel on", args.rx_port)
    panel = Panel([TUI, "--port", args.rx_port, "--audio", "null", "--mode", args.mode,
                   "--record", args.wav])
    results: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        results.append((name, ok, detail))
        print(("PASS " if ok else "FAIL ") + name + (f"   {detail}" if not ok and detail else ""))

    try:
        panel.pump(3.0)

        print("transmitting from", args.tx_port)
        tx = subprocess.run(
            [TX, "--role", "tx", "--port", args.tx_port, "--mode", args.mode,
             "--seconds", args.seconds, "--tone", args.tone],
            capture_output=True, text=True, timeout=60,
        )
        print("  " + (tx.stdout.strip().splitlines() or ["no output"])[-1])
        check("transmitter sent", tx.returncode == 0, tx.stderr.strip()[-200:])

        panel.pump(3.0)
        os.write(panel.master, b"q")
        time.sleep(0.5)

        screen = panel.screen.text()
        check("panel still up", "PTT RADIO" in screen)
        match = [line for line in screen.splitlines() if "pkts" in line and "RX" in line]
        received = 0
        if match:
            parts = match[0].split()
            for index, token in enumerate(parts):
                if token == "pkts" and index:
                    received = int(parts[index - 1])
                    break
        check("packets arrived", received > 0, match[0].strip() if match else "no RX row")

        if os.path.exists(args.wav):
            seconds, dbfs, pitch = analyse(args.wav)
            check("recording written", os.path.getsize(args.wav) > 44,
                  f"{os.path.getsize(args.wav)} bytes")
            check("recording holds audio", dbfs > -45.0, f"{dbfs:.1f} dBFS")
            expected = float(args.tone)
            check("pitch matches the transmitter", abs(pitch - expected) < expected * 0.15,
                  f"{pitch:.1f} Hz vs {expected:.0f} Hz")
            check("recording length is sane", seconds > 2.0, f"{seconds:.2f}s")
        else:
            check("recording written", False, "no file")
    finally:
        panel.close()

    failed = [name for name, ok, _ in results if not ok]
    print("----")
    if failed:
        print("FAILED:", ", ".join(failed))
        return 1
    print(f"RESULT: OK ({len(results)} checks)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
