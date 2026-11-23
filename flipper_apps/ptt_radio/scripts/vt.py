"""A small VT100 screen, enough to read what a ratatui program drew.

A full-screen UI is a stream of cursor moves and partial writes, so grepping the
raw output only ever finds fragments. This replays the stream into a character
grid - cursor addressing, erase, and printable text - which is what a test needs
to assert on whole rows. Colour and other SGR sequences are ignored: the panel's
content is what matters, not its attributes.
"""

from __future__ import annotations

import re


class Screen:
    """A `rows` x `cols` character grid that follows a VT100 byte stream."""

    #: Cursor addressing, the sequences ratatui actually emits.
    CUP = re.compile(r"\x1b\[(\d+);(\d+)H")
    CUP_ROW = re.compile(r"\x1b\[(\d+);H")
    CUP_COL = re.compile(r"\x1b\[;(\d+)H")
    CHA = re.compile(r"\x1b\[(\d+)G")
    VPA = re.compile(r"\x1b\[(\d+)d")
    EL = re.compile(r"\x1b\[(\d*)K")
    ED = re.compile(r"\x1b\[(\d*)J")
    #: Alternate screen on/off (DECSET/DECRST 1049), which a real terminal answers
    #: by swapping in a blank screen.
    ALT_SCREEN = re.compile(r"\x1b\[\?1049([hl])")
    #: Anything else that is escape sequence rather than text.
    OTHER = re.compile(r"\x1b\[[0-9;?]*[a-zA-Z]|\x1b[()][A-B]|\x1b[=>]|\x1b\][^\x07]*(\x07|\x1b\\)")

    def __init__(self, rows: int = 40, cols: int = 120) -> None:
        self.rows = rows
        self.cols = cols
        self.cells = [[" "] * cols for _ in range(rows)]
        self.row = 0
        self.col = 0
        #: The grid as it was at the last complete frame, for diffs.
        self._pending = ""

    # ---------------------------------------------------------------- control

    def clear(self) -> None:
        self.cells = [[" "] * self.cols for _ in range(self.rows)]
        self.row = self.col = 0

    def _put(self, char: str) -> None:
        if char == "\r":
            self.col = 0
            return
        if char == "\n":
            self.row = min(self.rows - 1, self.row + 1)
            return
        if char == "\b":
            self.col = max(0, self.col - 1)
            return
        if self.row < self.rows and self.col < self.cols:
            self.cells[self.row][self.col] = char
        self.col += 1
        if self.col >= self.cols:
            # No auto-wrap replay: ratatui never relies on it, and wrapping would
            # move text the program positioned explicitly.
            self.col = self.cols - 1

    def _erase_line(self, mode: str) -> None:
        if mode == "2":
            self.cells[self.row] = [" "] * self.cols
        elif mode == "1":
            for x in range(0, min(self.col + 1, self.cols)):
                self.cells[self.row][x] = " "
        else:
            for x in range(self.col, self.cols):
                self.cells[self.row][x] = " "

    def _erase_display(self, mode: str) -> None:
        if mode in ("2", "3"):
            self.clear()
        elif mode == "1":
            for y in range(0, self.row):
                self.cells[y] = [" "] * self.cols
            self._erase_line("1")
        else:
            self._erase_line("0")
            for y in range(self.row + 1, self.rows):
                self.cells[y] = [" "] * self.cols

    # ---------------------------------------------------------------- replay

    def feed(self, data: bytes) -> str:
        """Consume one chunk of terminal output; returns the text fed in."""
        text = data.decode("utf-8", "replace")
        index = 0
        length = len(text)
        while index < length:
            char = text[index]
            if char != "\x1b":
                self._put(char)
                index += 1
                continue
            match = self.CUP.match(text, index)
            if match:
                self.row = max(0, int(match.group(1)) - 1)
                self.col = max(0, int(match.group(2)) - 1)
                index = match.end()
                continue
            match = self.CUP_ROW.match(text, index)
            if match:
                self.row = max(0, int(match.group(1)) - 1)
                self.col = 0
                index = match.end()
                continue
            match = self.CUP_COL.match(text, index)
            if match:
                self.col = max(0, int(match.group(1)) - 1)
                index = match.end()
                continue
            match = self.CHA.match(text, index)
            if match:
                self.col = max(0, int(match.group(1)) - 1)
                index = match.end()
                continue
            match = self.VPA.match(text, index)
            if match:
                self.row = max(0, int(match.group(1)) - 1)
                index = match.end()
                continue
            match = self.ALT_SCREEN.match(text, index)
            if match:
                if match.group(1) == "h":
                    self.clear()
                index = match.end()
                continue
            match = self.EL.match(text, index)
            if match:
                self._erase_line(match.group(1))
                index = match.end()
                continue
            match = self.ED.match(text, index)
            if match:
                self._erase_display(match.group(1))
                index = match.end()
                continue
            match = self.OTHER.match(text, index)
            if match:
                index = match.end()
                continue
            index += 1
        return text

    # ---------------------------------------------------------------- reading

    def lines(self) -> list[str]:
        return ["".join(row).rstrip() for row in self.cells]

    def text(self) -> str:
        return "\n".join(self.lines())

    def row_text(self, row: int) -> str:
        return "".join(self.cells[row])

    def find(self, needle: str) -> str | None:
        """The first row containing `needle`, or None."""
        for line in self.lines():
            if needle in line:
                return line
        return None

    def has(self, needle: str) -> bool:
        return self.find(needle) is not None
