#!/usr/bin/env python3
"""The font `examples/lettering` ships, made here from nothing.

`blocks.woff` draws every printable ASCII character as one solid block, two ems
wide. No font a browser falls back to is near that width, so a page's text has
one width where the font is used and another where it is not, and a test can
tell them apart by measuring. The font is this repository's own: no part of
it is anyone else's.

WOFF 1.0 (W3C, 2012) around a TrueType font, its tables stored as they are,
which the format allows, so no compressor's version is in its bytes.

    python3 scripts/make_blocks_font.py            writes it
    python3 scripts/make_blocks_font.py --check    says whether it is current
"""

import pathlib
import struct
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FONT = ROOT / "examples/lettering/blocks.woff"

EM = 1000
WIDTH = 2 * EM  # every character's
ASCENT, DESCENT = 800, 200
FIRST, LAST = 0x20, 0x7E
BOX = (0, 0, WIDTH, ASCENT)  # x and y, least and most


def glyph():
    """One contour of four points, its corners, clockwise."""
    x0, y0, x1, y1 = BOX
    corners = [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]
    out = struct.pack(">hhhhh", 1, x0, y0, x1, y1)
    out += struct.pack(">HH", len(corners) - 1, 0)  # its last point; no program
    out += bytes([1] * len(corners))  # each on the curve, two bytes a step
    steps = zip([(0, 0)] + corners, corners)
    dx, dy = zip(*[(b[0] - a[0], b[1] - a[1]) for a, b in steps])
    return out + struct.pack(">4h", *dx) + struct.pack(">4h", *dy)


def cmap():
    """Every character of FIRST..LAST to glyph 1 (format 4: two segments, the
    second the one that must end at 0xFFFF)."""
    count = LAST - FIRST + 1
    segments = 2
    body = struct.pack(">HHHH", segments * 2, 4, 1, 0)
    body += struct.pack(">HH", LAST, 0xFFFF) + struct.pack(">H", 0)
    body += struct.pack(">HH", FIRST, 0xFFFF)
    body += struct.pack(">HH", 0, 1)  # idDelta
    body += struct.pack(">HH", 4, 0)  # idRangeOffset: past the two of these
    body += struct.pack(f">{count}H", *[1] * count)
    table = struct.pack(">HHH", 4, len(body) + 6, 0) + body
    # The same subtable for Unicode and for Windows.
    head = struct.pack(">HH", 0, 2)
    head += struct.pack(">HHL", 0, 3, 20) + struct.pack(">HHL", 3, 1, 20)
    return head + table


def name():
    names = {1: "Pleris Blocks", 2: "Regular", 3: "Pleris Blocks 1", 4: "Pleris Blocks",
             5: "Version 1.0", 6: "PlerisBlocks-Regular"}
    records, strings = b"", b""
    for key, text in names.items():
        data = text.encode("utf-16-be")
        records += struct.pack(">HHHHHH", 3, 1, 0x409, key, len(data), len(strings))
        strings += data
    return struct.pack(">HHH", 0, len(names), 6 + len(records)) + records + strings


def os2():
    x0, y0, x1, y1 = BOX
    return (
        struct.pack(">HhHHH", 4, WIDTH, 400, 5, 0)
        + struct.pack(">11h", 650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0)
        + bytes(10)  # panose
        + struct.pack(">4L", 1, 0, 0, 0)  # Basic Latin
        + b"PLRS"
        + struct.pack(">HHH", 0x40, FIRST, LAST)  # regular
        + struct.pack(">hhhHH", ASCENT, -DESCENT, 0, ASCENT, DESCENT)
        + struct.pack(">LL", 1, 0)  # Latin 1
        + struct.pack(">hhHHH", ASCENT, ASCENT, 0, 0x20, 1)
    )


def tables():
    x0, y0, x1, y1 = BOX
    box = glyph()
    box += bytes(-len(box) % 4)
    made = 3849984000  # seconds from 1904 to 2026, the same at each making
    return {
        b"OS/2": os2(),
        b"cmap": cmap(),
        b"glyf": box * 2,
        b"head": struct.pack(">LLLLHHQQhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 0b11, EM,
                             made, made, x0, y0, x1, y1, 0, 8, 2, 1, 0),
        b"hhea": struct.pack(">LhhhHhhhhhh4hhH", 0x10000, ASCENT, -DESCENT, 0, WIDTH, 0, 0,
                             x1, 1, 0, 0, 0, 0, 0, 0, 0, 2),
        b"hmtx": struct.pack(">HhHh", WIDTH, 0, WIDTH, 0),
        b"loca": struct.pack(">LLL", 0, len(box), 2 * len(box)),
        b"maxp": struct.pack(">LHHHHHHHHHHHHHH", 0x10000, 2, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": name(),
        b"post": struct.pack(">LLhhLLLLL", 0x30000, 0, -100, 50, 1, 0, 0, 0, 0),
    }


def checksum(data):
    data += bytes(-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}L", data)) & 0xFFFFFFFF


def woff():
    made = tables()
    count = len(made)
    power = 1
    while power * 2 <= count:
        power *= 2
    header = struct.pack(">LHHHH", 0x10000, count, power * 16, power.bit_length() - 1,
                         count * 16 - power * 16)
    # The whole font's checksum, over the font as it is outside a WOFF.
    directory, at = b"", 12 + 16 * count
    for tag, data in made.items():
        directory += tag + struct.pack(">LLL", checksum(data), at, len(data))
        at += len(data) + -len(data) % 4
    size = at
    whole = header + directory + b"".join(d + bytes(-len(d) % 4) for d in made.values())
    head = made[b"head"]
    sums = {tag: checksum(data) for tag, data in made.items()}  # `head`'s with none in it
    made[b"head"] = head[:8] + struct.pack(">L", (0xB1B0AFBA - checksum(whole)) & 0xFFFFFFFF) + head[12:]

    entries, body, at = b"", b"", 44 + 20 * count
    for tag, data in made.items():
        entries += tag + struct.pack(">LLLL", at + len(body), len(data), len(data), sums[tag])
        body += data + bytes(-len(data) % 4)
    total = at + len(body)
    return struct.pack(">4sLLHHLHHLLLLL", b"wOFF", 0x10000, total, count, 0, size, 1, 0,
                       0, 0, 0, 0, 0) + entries + body


def main():
    made = woff()
    if "--check" in sys.argv[1:]:
        current = FONT.is_file() and FONT.read_bytes() == made
        print(f"{FONT.relative_to(ROOT)} is {'current' if current else 'not what this script makes'}")
        return 0 if current else 1
    FONT.parent.mkdir(parents=True, exist_ok=True)
    FONT.write_bytes(made)
    print(f"{FONT.relative_to(ROOT)}: {len(made)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
