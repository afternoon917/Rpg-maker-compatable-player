#!/usr/bin/env python3
"""Writes the data of rust/src/engine/font from the built-in fonts and pictures of EasyRPG
Player.

  generate_fonts.py PLAYER/src [OUTPUT]

OUTPUT is rust/src/engine/font when it is left out. The same sources always give the same
files.

There is one file `.bin` for each glyph set (all numbers little endian):
- the number of ranges, 16 bit
- the ranges of code points, sorted, six bytes each, all 16 bit: the first code point, the
  number of further ones (the highest bit is set for wide glyphs) and the number of the
  first glyph of the range
- the pictures of the glyphs, 18 bytes each: 12 rows of 12 bits, the lowest bit on the
  left, two rows in three bytes. Narrow glyphs use 6 bits of a row.

`exfont.png` is the built-in extra font, `logo.png` and `logo2.png` are the pictures of
the first scene, `system.png` is the system graphic for games without one, all with the
bytes of the arrays in the sources.
"""
import re
import struct
import sys
from pathlib import Path

FONTS = {
    "rmg2000": "bitmapfont_rmg2000.h",
    "ttyp0": "bitmapfont_ttyp0.h",
    "shinonome_gothic": "shinonome_gothic.h",
    "shinonome_mincho": "shinonome_mincho.h",
    "wqy": "bitmapfont_wqy.h",
    "baekmuk": "bitmapfont_baekmuk.h",
}
PICTURES = {
    "exfont": ("exfont.h", "exfont_h"),
    "logo": ("generated/logo.h", "easyrpg_logo"),
    "logo2": ("generated/logo2.h", "easyrpg_logo2"),
    "system": ("default_graphics.h", "system_h"),
}
GLYPH = re.compile(r"\{\s*(\d+),\s*(true|false),\s*\{([^{}]*)\}")
COUNT = re.compile(r"std::array<BitmapFontGlyph,\s*(\d+)>")
WIDE = 0x8000
ROWS = 12


def glyphs(header):
    text = header.read_text(encoding="utf-8")
    result = []
    for code, wide, rows in GLYPH.findall(text):
        wide = wide == "true"
        rows = [int(row, 0) for row in rows.split(",")]
        # The engine never looks at the bits beyond the width
        mask = (1 << (12 if wide else 6)) - 1
        result.append((int(code), wide, [row & mask for row in rows]))
    codes = [code for code, _, _ in result]
    if (len(result) != int(COUNT.search(text)[1]) or codes != sorted(set(codes))
            or any(len(rows) != ROWS for _, _, rows in result)):
        sys.exit(f"{header}: glyphs are missing or not sorted")
    return result


def font(header):
    found = glyphs(header)
    ranges = []  # [first, further ones, wide, number of the first glyph]
    pictures = bytearray()
    for number, (code, wide, rows) in enumerate(found):
        last = ranges[-1] if ranges else None
        if last and last[2] == wide and last[0] + last[1] + 1 == code and last[1] + 1 < WIDE:
            last[1] += 1
        else:
            ranges.append([code, 0, wide, number])
        for upper, lower in zip(rows[::2], rows[1::2]):
            pictures += (upper | lower << 12).to_bytes(3, "little")
    data = struct.pack("<H", len(ranges))
    for first, more, wide, number in ranges:
        data += struct.pack("<HHH", first, more | (WIDE if wide else 0), number)
    return data + pictures


def picture(header, name):
    text = header.read_text(encoding="utf-8")
    body = re.search(rf"\b{name}\s*\[\]\s*=\s*\{{([^}}]*)\}}", text)[1]
    data = bytes(int(number, 0) for number in re.findall(r"0x[0-9a-fA-F]+|\d+", body))
    if not data.startswith(b"\x89PNG"):
        sys.exit(f"{header}: not a PNG")
    return data


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    source = Path(sys.argv[1])
    default = Path(__file__).resolve().parent.parent / "src" / "engine" / "font"
    output = Path(sys.argv[2]) if len(sys.argv) == 3 else default
    output.mkdir(parents=True, exist_ok=True)
    for name, header in FONTS.items():
        (output / f"{name}.bin").write_bytes(font(source / "generated" / header))
    for name, (header, array) in PICTURES.items():
        (output / f"{name}.png").write_bytes(picture(source / header, array))


if __name__ == "__main__":
    main()
