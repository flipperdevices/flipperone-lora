#!/usr/bin/env python3
"""Pack GNU Unifont into assets/unifont.bin, the glyphs the app draws for text the panel's
own fonts lack. The file is generated, not kept in git.

    python3 scripts/pack_unifont.py            # fetch the pinned release, check it, pack
    python3 scripts/pack_unifont.py HEX COMBINING OUT

Fetched files are kept in target/unifont/. Kept glyphs: the Basic Multilingual Plane from
U+00A0 without surrogates and private use, and U+1F000..U+1FAFF (cards, emoji, symbols).
Layout, little endian:

    b"UNIF", u32 count
    count x u32: code point in bits 0-20, bit 31 set for a 16-pixel-wide glyph, and in
                 bits 24-26 a combining mark's shift: 0 none, 1..5 drawn 0, 4, 8, 12 or 16
                 pixels left of the pen, taking no room
    count x u32: offset of the glyph's rows in the data that follows
    data: 16 rows of 1 byte (8 wide) or 2 bytes (16 wide), MSB the leftmost pixel
"""
import gzip
import hashlib
import os
import struct
import sys
import urllib.request

VERSION = '17.0.05'
BASE = f'https://ftp.gnu.org/gnu/unifont/unifont-{VERSION}/'
PINNED = {
    f'unifont_all-{VERSION}.hex.gz': '7b182454966046d35482469b979edce7d262fab5c53c2180e9b1fbb5d0b5e574',
    f'unifont-combining-{VERSION}.txt': 'ad1daa3a881bdc064a0e14636ab7f1104f57e6b9e7901fc2a23a51afef7eeaea',
}
SHIFTS = {0: 1, -4: 2, -8: 3, -12: 4, -16: 5}
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def wanted(cp):
    if 0xA0 <= cp <= 0xFFFF:
        return not (0xD800 <= cp <= 0xF8FF)
    return 0x1F000 <= cp <= 0x1FAFF


def fetch():
    """The pinned release files, downloaded once and checked every time."""
    cache = os.path.join(HERE, 'target', 'unifont')
    os.makedirs(cache, exist_ok=True)
    paths = []
    for name, sha in PINNED.items():
        path = os.path.join(cache, name)
        if not os.path.exists(path):
            print(f'fetching {BASE}{name}')
            urllib.request.urlretrieve(BASE + name, path + '.part')
            os.replace(path + '.part', path)
        got = hashlib.sha256(open(path, 'rb').read()).hexdigest()
        if got != sha:
            os.remove(path)
            sys.exit(f'{name}: sha256 {got}, expected {sha}')
        paths.append(path)
    return paths


def pack(src, combining, dst):
    marks = {}
    with open(combining, encoding='ascii') as f:
        for line in f:
            code, _, shift = line.strip().partition(':')
            if code:
                marks[int(code, 16)] = SHIFTS[int(shift)]
    glyphs = []
    opener = gzip.open if src.endswith('.gz') else open
    with opener(src, 'rt', encoding='ascii') as f:
        for line in f:
            code, _, bits = line.strip().partition(':')
            cp = int(code, 16)
            if not wanted(cp) or len(bits) not in (32, 64):
                continue
            glyphs.append((cp, len(bits) == 64, bytes.fromhex(bits)))
    glyphs.sort()
    index, offsets, data = [], [], bytearray()
    for cp, wide, rows in glyphs:
        index.append(cp | (marks.get(cp, 0) << 24) | (0x80000000 if wide else 0))
        offsets.append(len(data))
        data += rows
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    with open(dst, 'wb') as out:
        out.write(b'UNIF' + struct.pack('<I', len(glyphs)))
        out.write(struct.pack('<%dI' % len(index), *index))
        out.write(struct.pack('<%dI' % len(offsets), *offsets))
        out.write(data)
    print(f'{dst}: {len(glyphs)} glyphs, {8 + 8 * len(glyphs) + len(data)} bytes')


if __name__ == '__main__':
    if len(sys.argv) == 4:
        pack(sys.argv[1], sys.argv[2], sys.argv[3])
    else:
        hexfile, combining = fetch()
        pack(hexfile, combining, os.path.join(HERE, 'assets', 'unifont.bin'))
