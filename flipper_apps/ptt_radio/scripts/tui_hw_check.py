#!/usr/bin/env python3
"""Drive the Rust TUI on a real board and check what it draws.

The panel is a full-screen program, so this runs it under a pseudo-terminal,
presses keys, replays the output into a VT100 screen (``scripts/vt.py``) and
asserts on whole rows: the mode row, PTT state, the TX counter that only moves
when a link is really running, and the log.

    python3 scripts/tui_hw_check.py --port /dev/ttyACM0 [--audio null]
"""

from __future__ import annotations

import argparse
import fcntl
import os
import pty
import re
import struct
import subprocess
import sys
import termios
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vt import Screen  # noqa: E402

BIN = os.environ.get("PTTRADIO_TUI", "./target/release/pttradio-tui")


class Panel:
    """The TUI running under a pseudo-terminal."""

    def __init__(self, cmd: list[str], rows: int = 40, cols: int = 120) -> None:
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        env = dict(os.environ, TERM="xterm-256color", COLUMNS=str(cols), LINES=str(rows))

        def make_controlling_tty() -> None:
            # crossterm asks `/dev/tty` for the window size, not its own stdout. A
            # child that merely inherits the pty as fd 0/1/2 still has the *device's*
            # console as `/dev/tty` (80x24 there), so the panel would lay itself out
            # for a size nobody asked for. setsid drops the inherited controlling
            # terminal and TIOCSCTTY adopts this pty as the child's own.
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.proc = subprocess.Popen(
            cmd,
            stdin=slave,
            stdout=slave,
            stderr=slave,
            env=env,
            close_fds=True,
            preexec_fn=make_controlling_tty,
        )
        os.close(slave)
        os.set_blocking(self.master, False)
        self.screen = Screen(rows, cols)

    def pump(self, seconds: float) -> Screen:
        end = time.time() + seconds
        while time.time() < end:
            try:
                chunk = os.read(self.master, 65536)
            except BlockingIOError:
                time.sleep(0.02)
                continue
            except OSError:
                break
            if not chunk:
                break
            self.screen.feed(chunk)
        return self.screen

    def press(self, key: bytes, settle: float = 0.8) -> Screen:
        os.write(self.master, key)
        return self.pump(settle)

    def close(self) -> int:
        try:
            os.write(self.master, b"q")
        except OSError:
            pass
        try:
            return self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            return -9


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", default="/dev/ttyACM0")
    parser.add_argument("--audio", default="null")
    parser.add_argument("--record", default=None)
    args = parser.parse_args()

    cmd = [BIN, "--port", args.port, "--audio", args.audio, "--no-dsp"]
    if args.record:
        cmd += ["--record", args.record]
    print("running:", " ".join(cmd))

    results: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        results.append((name, ok, detail))
        print(("PASS " if ok else "FAIL ") + name + (f"   {detail}" if not ok and detail else ""))

    panel = Panel(cmd)
    try:
        screen = panel.pump(2.5)
        check("panel draws", screen.has("PTT RADIO"), screen.text()[:300])
        check("port and firmware", screen.has(args.port), screen.find(args.port) or "")
        check(
            "mode row lists every mode",
            all(mode in screen.text() for mode in ("Lowest", "Low", "Medium", "High", "Highest")),
        )
        check("frequency row", screen.has("MHz"), screen.find("Frequency") or "")
        check("PTT at rest", screen.has("PTT: receive"))
        check("DSP starts off", screen.has("DSP: off"))
        check("RF counters drawn", screen.has("RSSI") and screen.has("TX"), "")

        screen = panel.press(b"4")
        check("key 4 selects High", screen.has("PTT: receive") and screen.has("GFSK"), screen.find("Mode:") or "")
        check("mode description follows", screen.has("Opus 6 kbps"), screen.find("Opus") or "")

        screen = panel.press(b"d")
        check("d turns the DSP on", screen.has("DSP: on"), screen.find("DSP") or "")

        panel.press(b" ")
        screen = panel.pump(2.5)
        check("space keys the transmitter", screen.has("PTT: TRANSMITTING"), screen.find("PTT") or "")

        match = re.search(r"TX\s+(\d+)\s+pkts", screen.text())
        check(
            "TX packets climb while keyed",
            bool(match) and int(match.group(1)) > 0,
            match.group(0) if match else "no TX row",
        )

        panel.press(b" ")
        screen = panel.pump(1.5)
        check("space again returns to receive", screen.has("PTT: receive") or screen.has("draining queue"))

        screen = panel.press(b"r")
        check("r resets the counters", screen.has("statistics reset"), screen.find("reset") or "")

        check("the log records the session", screen.has("link started"), screen.text()[-300:])
    finally:
        code = panel.close()

    check("quitting exits cleanly", code in (0, -15), f"exit {code}")

    failed = [name for name, ok, _ in results if not ok]
    print("----")
    if failed:
        print("FAILED:", ", ".join(failed))
        print("final screen:")
        print(panel.screen.text())
        return 1
    print(f"RESULT: OK ({len(results)} checks)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
