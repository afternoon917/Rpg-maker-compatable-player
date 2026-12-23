#!/usr/bin/env python3
"""Writes the tables of rust/src/engine/font from the built-in fonts of EasyRPG Player.

  generate_font_widths.py PLAYER/src/generated [OUTPUT]

OUTPUT is rust/src/engine/font when it is left out. The same fonts always give the same
files.

There is one file for each glyph set, with the code points it has and whether they are
wide, without the pictures. It is a sorted list of ranges of four bytes: the first code
point and the number of further ones, both 16 bit little endian. The highest bit of the
number is set for wide glyphs. A range is as long as possible, so the position of a
glyph in the font is the sum of the lengths before it plus its place in the range.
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
GLYPH = re.compile(r"\{\s*(\d+),\s*(true|false),\s*\{")
COUNT = re.compile(r"std::array<BitmapFontGlyph,\s*(\d+)>")
WIDE = 0x8000


def ranges(header):
    text = header.read_text(encoding="utf-8")
    glyphs = [(int(code), wide == "true") for code, wide in GLYPH.findall(text)]
    codes = [code for code, _ in glyphs]
    if len(glyphs) != int(COUNT.search(text)[1]) or codes != sorted(set(codes)):
        sys.exit(f"{header}: glyphs are missing or not sorted")
    result = []  # [first, further ones, wide]
    for code, wide in glyphs:
        last = result[-1] if result else None
        if last and last[2] == wide and last[0] + last[1] + 1 == code and last[1] + 1 < WIDE:
            last[1] += 1
        else:
            result.append([code, 0, wide])
    return result


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    source = Path(sys.argv[1])
    default = Path(__file__).resolve().parent.parent / "src" / "engine" / "font"
    output = Path(sys.argv[2]) if len(sys.argv) == 3 else default
    output.mkdir(parents=True, exist_ok=True)
    for name, header in FONTS.items():
        data = b"".join(
            struct.pack("<HH", first, more | (WIDE if wide else 0))
            for first, more, wide in ranges(source / header)
        )
        (output / f"{name}.bin").write_bytes(data)


if __name__ == "__main__":
    main()
