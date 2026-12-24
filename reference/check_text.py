"""Compares encodings, normalisation of names, INI files, text helpers and the drawing of
texts of the port with the original. Code pages, single characters and the glyphs of all
fonts are compared completely, the rest with hand-made and random cases."""
import itertools
import random
import re
import struct
import sys
import tempfile
import unicodedata
import zlib
from pathlib import Path

from checklib import Check

TWO_BYTE_PAGES = [932, 936, 949, 950]
PAGES = [437, 874, *TWO_BYTE_PAGES, *range(1250, 1259), 20866, 28598, 28599]
CODECS = {20866: "koi8-r", 28598: "iso8859-8", 28599: "iso8859-9"}
# Names that liblcf itself uses, and some that both programs must refuse
NAMES = [
    "", "UTF-8", "utf8", "65001", "windows-65001", "0932", " 949", "949x", "windows-949", "Windows 949",
    "ibm-943_P15A-2003", "windows-949-2000", "windows-936-2000", "ibm-5348_P100-1997", "ibm-5346_P100-1998",
    "ibm-5347_P100-1998", "ibm-9448_X100-2005", "ibm-5349_P100-1998", "ibm-9447_P100-2002", "Big5",
    "KOI8-R", "ISO-8859-8-I", "ISO-8859-9",
    "utf.8", "ibm943p15a2003", "windows--949", "+949", "\t 949", "\v949", "949,1",
    # Numbers beyond the range of int, which wrap
    "4294968228", "-4294966364", "4294967296", "99999999999", "9223372036854775807", "9223372036854775808",
    "0", "1", "-932", "932-", "windows--5", "auto", "nonsense", "windows-1259", "x949", "-", "---",
]
# Known difference: Rust's newer Unicode version no longer takes the first for a letter
# with case and the second for a mark, so a capital sigma next to them becomes the other
# small sigma
SIGMA_DIFFERS = "\u0295\U0001171e"
SCALARS = [chr(c) for c in range(0x110000) if not 0xD800 <= c < 0xE000]


def hex_lines(cases):
    return "".join(c.hex() + "\n" for c in cases).encode()


def utf8_lines(texts):
    return hex_lines(t.encode() for t in texts)


def chunks(items, size):
    return (items[i:i + size] for i in range(0, len(items), size))


def compare(check, name, args, stdin):
    """Like check.same, but the original has to answer every line of stdin: otherwise
    the case would compare less than it says."""
    a, b = (check.run(program, args, stdin) for program in (check.cpp, check.rust))
    if a[0] != 0 or a[1].count(b"\n") < stdin.count(b"\n"):
        sys.exit(f"{name}: the original did not answer everything {a[2][-200:]!r}")
    check.record(name, a[:2], b[:2], a[2], b[2])


def random_bytes(rng, pool, longest):
    return bytes(rng.choice(pool) for _ in range(rng.randrange(1, longest)))


def random_text(rng, pool, longest):
    return "".join(rng.choices(pool, k=rng.randrange(1, longest)))


def check_pages(check, rng, rounds):
    one = [bytes([a]) for a in range(256)]
    two = [bytes([a, b]) for a in range(256) for b in range(256)]
    bmp, others = SCALARS[:0xF800], SCALARS[0xF800:]
    every = bmp + ["a".join(c) for c in chunks(others, 16)]
    every = utf8_lines(every)
    for page in PAGES:
        compare(check, f"decode {page}: one and two bytes", ["text", "decode", page], hex_lines(one + two))
        compare(check, f"encode {page}: every character", ["text", "encode", page], every)

        # Bytes at the borders of the ranges make damaged and cut off pairs; the long
        # strings go over the buffers inside ICU
        borders = b"\x00\x1a\x1c\x20\x3f\x40\x41\x5b\x5c\x7e\x7f\x80\x81\x9f\xa0\xa1\xc9\xdf\xe0\xfc\xfd\xfe\xff"
        damaged = [random_bytes(rng, borders if i % 2 else range(256), 12) for i in range(rounds * 20)]
        damaged += [random_bytes(rng, borders if i % 2 else range(256), 6000) for i in range(rounds // 10)]
        compare(check, f"decode {page}: random bytes", ["text", "decode", page], hex_lines(damaged))

        codec = CODECS.get(page, f"cp{page}")
        known = [t for t in (b.decode(codec, "ignore") for b in one + two) if len(t) == 1]
        pool = known * (1 + 4000 // len(known)) + rng.sample(SCALARS, 1000) + list("\u200b\ufeff\ufffd\uffff\U0001f600")
        texts = [random_text(rng, pool, 12) for _ in range(rounds * 5)]
        texts += [random_text(rng, pool, 5000) for _ in range(rounds // 10)]
        compare(check, f"encode {page}: random texts", ["text", "encode", page], utf8_lines(texts))


def check_utf8(check, rng, rounds):
    borders = b"\x00\x41\x7f\x80\x8f\x90\x9f\xa0\xbf\xc0\xc1\xc2\xdf\xe0\xe1\xec\xed\xee\xef\xf0\xf1\xf3\xf4\xf5\xff"
    cases = [bytes(c) for n in (1, 2, 3) for c in itertools.product(borders, repeat=n)]
    cases += [bytes(c) for c in itertools.product(b"\x41\x80\xbf\xe0\xed\xf0\xf1\xf4\xf5", b"\x41\x80\x8f\x90\xa0\xc2", b"\x41\x80\xbf\xe3", b"\x41\x80\xbf\xc2", b"\x41\x80\xe3")]
    cases += [random_bytes(rng, borders, 12) for _ in range(rounds * 20)]
    cases += [random_bytes(rng, borders, 6000) for _ in range(rounds // 10)]
    cases += [b"\xef\xbb\xbfa", b""]
    for name in ("65001", "windows-65001"):
        valid = utf8_lines(["".join(c) for c in chunks(SCALARS, 16)] + ["\ufeffa"])
        compare(check, f"decode {name}: every character", ["text", "decode", name], valid)
        compare(check, f"encode {name}: every character", ["text", "encode", name], valid)
    compare(check, "decode windows-65001: damaged", ["text", "decode", "windows-65001"], hex_lines(cases))
    compare(check, "characters of damaged UTF-8", ["text", "characters"], hex_lines(cases))

    # The original keeps damaged UTF-8 as it is; the port must give the characters that
    # the original finds in it later
    cases = hex_lines(c for c in cases if 0 not in c)
    original = check.run(check.cpp, ["text", "characters"], cases)
    port = check.run(check.rust, ["text", "decode", "UTF-8"], cases)
    check.record("decode UTF-8: damaged", original[:2], port[:2])


def check_names(check):
    everything = hex_lines([bytes([a]) for a in range(256)] + [bytes([a, b]) for a in range(256) for b in range(256)])
    for name in NAMES:
        # Damaged UTF-8 is compared in check_utf8
        utf8 = name in ("", "UTF-8", "utf8", "utf.8", "65001")
        # Not `compare`: both have to refuse some names
        check.same(f"name {name!r}", ["text", "decode", name], hex_lines([b"abc"]) if utf8 else everything)


def check_normalize(check, rng, rounds):
    def same(name, texts):
        compare(check, f"normalize: {name}", ["text", "normalize"], utf8_lines(texts))

    same("every character", SCALARS)
    # Small sigma has two forms, which depend on the characters around it
    some = [c for c in SCALARS if (ord(c) < 0x20000 or 0xE0000 <= ord(c) < 0xE0200) and c not in SIGMA_DIFFERS]
    same("sigma", [f"{c}Σ a{c}Σ aΣ{c} aΣ{c}b" for c in some])
    # Marks are sorted by class
    same("marks", [f"a\u0301{c}\u0316\u0334" for c in some])

    # Alphabets newer than the original's Unicode version, where two letters join to one
    blocks = [range(0x105C0, 0x105F4), range(0x11380, 0x113E3), range(0x16100, 0x1613A), range(0x16D40, 0x16D7A)]
    same("new letters", [chr(a) + chr(b) for block in blocks for a in block for b in (0x307, *block)])

    special = [c for c in some if unicodedata.combining(c) or unicodedata.normalize("NFKC", c.lower()) != c]
    pools = [
        special,
        [chr(c) for c in (*range(0x1100, 0x1200), *range(0xAC00, 0xAC40), *range(0x3131, 0x3164))],
        [chr(c) for c in (*range(0x3040, 0x3100), *range(0xFF01, 0xFFE0))],
        [chr(c) for c in (*range(0x41, 0x5B), *range(0x300, 0x346), *range(0xC0, 0x180), 0x3A3, 0x130)],
        list("aΣ½ﷺ㍿.\u0301"),
        some,
    ]
    texts = [random_text(rng, pool, 12) for pool in pools for _ in range(rounds * 20)]
    same("random texts", texts)


def check_helpers(check, rng, rounds):
    data = [random_bytes(rng, b"\r\n\0ab\xff", 12) for _ in range(rounds * 5)]
    compare(check, "lines", ["text", "lines"], hex_lines([b"", *data]))

    templates = ["%S", "%%S", "%S%S", " %S%O", "%", "%s의 %V", "%é%S", "%x%S", "%\0%S\0", ""]
    values = ["", "%", "5%", "슬라임", "a%S", "é", "S"]
    lines = ["\t".join([t.encode().hex(), "SO", a.encode().hex(), b.encode().hex()])
             for t in templates for a in values for b in values]
    for _ in range(rounds * 20):
        # Lower case letters and percent signs never match
        letters = "".join(rng.choices("SOVUSOVUso%", k=rng.randrange(6)))
        texts = [random_text(rng, "%%%sSoOvVuUé가 ", 12)]
        # There can be more letters than values and the other way round
        texts += [rng.choice(values) for _ in range(rng.randrange(6))]
        first, *rest = (t.encode().hex() for t in texts)
        lines.append("\t".join([first, letters, *rest]))
    compare(check, "placeholders", ["text", "placeholders"], "".join(l + "\n" for l in lines).encode())


INI_FILES = [
    b"",
    b"\n",
    b"[RPG_RT]\r\nGameTitle=\x83\x5c\x81\r\nMapEditMode=2\r\nFullPackageFlag=1\r\n[EasyRPG]\r\nEncoding=932\r\n",
    b"\xef\xbb\xbf[RPG_RT]\nGameTitle=\xb0\xa1\xb3\xaa\n[EASYRPG]\nencoding = 949 ; Korean",
    b"\xef\xbb\xbf\xef\xbb\xbf[RPG_RT]\nGameTitle=a",
    b"\xef\xbb",
    b"\n\xef\xbb\xbf[RPG_RT]\nGameTitle=a",
    b"[EasyRPG]\nEncoding=UTF-8\n",
    b"[EasyRPG]\nEncoding=65001\n[RPG_RT]\nGameTitle=\xec\x95\xaa\xff\xc7",
    b"[EasyRPG]\nEncoding=1252x\n[RPG_RT]\nGameTitle=\x80\xe9\x81",
    b"[EasyRPG]\nEncoding=0\n[RPG_RT]\nGameTitle=\x80",
    b"[EasyRPG]\nEncoding=-1\n[RPG_RT]\nGameTitle=x",
    b"[EasyRPG]\nEncoding=12345\n[RPG_RT]\nGameTitle=x",
    b"[EasyRPG]\nEncoding=4294968228\n[RPG_RT]\nGameTitle=\x83\x5c",
    b"[EasyRPG]\nEncoding=99999999999\n[RPG_RT]\nGameTitle=x",
    b"[EasyRPG]\nEncoding=-99999999999999999999\n[RPG_RT]\nGameTitle=x",
    b"[EasyRPG]\nEncoding=\n\t+949\n[RPG_RT]\nGameTitle=\xb0\xa1",
    b"[EasyRPG]\nEncoding=\n[RPG_RT]\nGameTitle=\n",
    b"[EasyRPG]\nEncoding=932\nEncoding=949\n[RPG_RT]\nGameTitle=a\nGameTitle=b\n",
    b"a=1\n b\n\tc ; d\n\nA=2\n[a\n]\n[]\n=3\n[s ;]\n=4\n[s;]\nx=5",
    b"a=1\n [s]\n[s]\n b=1\n [t]\nb;c=2\nb ;c=2\nb:3=4\n",
    b"a = 1 ;c;d\na=;c\na= ;c\na=x;c\n;a=9\n#a=9\n ;a=9\n",
    b"a=1\0b\nb\0=2\n\0c=3\n[s\0]\nd=4",
    b"a=1\rb=2\r\rc=3\r",
    b"[" + b"s" * 60 + b"]\n" + b"n" * 60 + b"=1\n 2\n" + b"n" * 49 + b"=3\n" + b"s" * 60 + b"=4",
    b"a=" + b"x" * 300 + b"\nb=2\n" + b" " * 199 + b"c=3\n" + b" " * 198 + b"d\ne=5",
    b"[" + b"s" * 197 + b"]\na=1\n[" + b"s" * 198 + b"]\na=2",
    b"\x0ba\x0c=\x0b1\x0c\n\xa0b\x85=2\n",
    b"a==1\nb=:2\nc:=3\n[a=b]\nc=4\n[x][y]\nd=5\n[z]d=6",
]
NUMBERS = ["1", "0", "-1", "+1", "007", "12.5", "9223372036854775807", "9223372036854775808", "-9223372036854775808", "0x10",
           "--1", "-", "true", "TRUE", "Yes", "on", "off", "No", "false", "truee", "2", "1e3"]


def ini_words(data):
    """What can be the name of a section or of a value in the file, whole and cut."""
    words = {""}
    for line in re.split(rb"[\r\n]", data):
        for part in re.split(rb"[\[\]=:]", line.split(b"\0")[0][:199]):
            for word in (part, part.split(b" ;")[0], part.replace(b"\xef\xbb\xbf", b"")):
                word = word.strip(b" \t\v\f")
                words |= {w.decode(errors="ignore") for w in (word, word[:49]) if b"\t" not in w}
    return sorted(words)


def check_ini(check, rng, rounds):
    files = [*INI_FILES, "".join(f"v{i}={n}\n" for i, n in enumerate(NUMBERS)).encode()]
    parts = [b"[RPG_RT]", b"[EasyRPG]", b"[s]", b"[", b"]", b"GameTitle", b"Encoding", b"a", b"B", b"b", b"=", b"=", b"=", b":",
             b"\n", b"\n", b"\n", b"\r", b"\r\n", b" ", b" ", b"\t", b"\v", b"\f", b";", b" ;", b"#", b"1", b"949", b"932", b"-7", b"yes", b"\0",
             b"\xb0\xa1", b"\x83\x5c", b"\xff", b"\xef\xbb\xbf", b"n" * 48, b"v" * 190,
             b"\xc3\xa9"]
    files += [b"".join(rng.choices(parts, k=rng.randrange(1, 60))) for _ in range(rounds)]
    files += [random_bytes(rng, range(256), 400) for _ in range(rounds // 10)]
    files += [p.read_bytes() for p in sorted(Path(check.options.data).glob("*/*.ini"))]

    sections = ["", "RPG_RT", "easyrpg", "S", "s ;", "a", "a=b", "x", "s" * 60, "s" * 49, "s" * 197, "Player", "none"]
    names = ["", "GameTitle", "ENCODING", "a", "b", "c", "d", "e", "b=c", "n" * 60, "n" * 49, "n" * 48, "WinW", "FullPackageFlag"]
    kinds = [("get", "none"), ("string", "none"), ("integer", "-5"), ("boolean", "1"), ("boolean", "0"), ("has", "")]
    queries = ["error\t\t\t"] + [f"section\t{s}\t\t" for s in sections]
    queries += [f"{kind}\t{s}\t{n}\t{d}" for s in sections for n in names for kind, d in kinds]
    queries += [f"{kind}\t\tv{i}\t{d}" for i in range(len(NUMBERS)) for kind, d in kinds]
    queries = "".join(q + "\n" for q in queries).encode()

    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "RPG_RT.ini"
        check.same("ini: no file", ["text", "ini", file], queries)
        check.same("encoding: no file", ["text", "encoding", file])
        for data in files:
            file.write_bytes(data)
            words = ini_words(data)
            own = "".join(f"get\t{s}\t{n}\tnone\n" for s in words for n in words)
            own += "".join(f"section\t{s}\t\t\n" for s in words)
            compare(check, f"ini: {data[:80]!r}", ["text", "ini", file], queries + own.encode())
            compare(check, f"encoding: {data[:80]!r}", ["text", "encoding", file], b"")


# Encodings with a different choice of fonts: others, Japanese (and Korean), Simplified Chinese
FONTS = ["1252", "932", "949", "936"]
ALIGNS = [0, 1, 2]
LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"


def ranged(rng, first, last, count):
    return "".join(chr(rng.randint(first, last)) for _ in range(count))


def draw_word(rng):
    kind = rng.randrange(14)
    count = rng.randrange(1, 9)
    if kind == 0:
        return ranged(rng, 0x20, 0x7E, count)
    if kind == 1:  # Hangul and its letters
        return ranged(rng, 0xAC00, 0xD7A3, count) + ranged(rng, 0x3131, 0x318E, count // 4)
    if kind == 2:  # kana
        return ranged(rng, 0x3040, 0x30FF, count)
    if kind == 3:  # ideographs
        return ranged(rng, 0x4E00, 0x9FFF, count)
    if kind == 4:  # Latin and Greek
        return ranged(rng, 0xA0, 0x3FF, count)
    if kind == 5:  # Cyrillic
        return ranged(rng, 0x400, 0x4FF, count)
    if kind == 6:  # symbols, box drawing, punctuation
        return ranged(rng, 0x2000, 0x27FF, count)
    if kind == 7:  # wide forms
        return ranged(rng, 0xFF00, 0xFFEF, count) + ranged(rng, 0x3000, 0x303F, count // 3)
    if kind == 8:  # mostly without a glyph
        return "".join(rng.choice([ranged(rng, 0xE000, 0xF8FF, 1), ranged(rng, 0x1F300, 0x1F6FF, 1),
                                   ranged(rng, 0x10000, 0x10FFFF, 1)]) for _ in range(count))
    if kind == 9:  # extra font
        return "".join("$" + rng.choice(LETTERS) for _ in range(count))
    if kind == 10:  # what is almost a symbol of it
        return "".join(rng.choice(["$", "$$", "$1", "$ ", "$[1]", "a$", "$\u00e9", "\\c[1]", "%"]) for _ in range(count))
    if kind == 11:  # control characters
        return "".join(rng.choice("\x00\x01\t\n\r\x1f\x7f\x80\x9f") for _ in range(count))
    return " " * rng.randrange(1, 4)


def draw_text(rng):
    return "".join(draw_word(rng) + rng.choice(["", " "]) for _ in range(rng.choice([0, 1, 2, 3, 5, 12])))


def hexed(text):
    return text.encode().hex() or "-"


def channels(rng):
    return " ".join(str(rng.choice([0, 1, 100, 128, 200, 254, 255])) for _ in range(4))


def pictures(rng, width, height, system=(160, 80)):
    return [f"dest {width} {height} {rng.randrange(2)} {rng.randrange(1000)}",
            f"system {system[0]} {system[1]} {rng.randrange(2)} {rng.randrange(1000)}"]


def draw_same(check, name, lines, exfont=()):
    stdin = "".join(line + "\n" for line in lines).encode()
    a, b = (check.run(program, ["text", "draw", *exfont], stdin, 600) for program in (check.cpp, check.rust))
    if a[0] != 0:
        sys.exit(f"{name}: the original failed {a[2][-300:]!r}")
    check.record(name, a[:2], b[:2], a[2][-300:], b[2][-300:])


def check_glyphs(check, rng):
    """Every code point of the first plane in every font, and some beyond."""
    starts = [*range(0, 0x10000, 256), 0x10000, 0x1F600, 0x2F800, 0xE0000, 0x10FF00]
    for encoding in FONTS:
        for mincho in (0, 1):
            lines = [*pictures(rng, 16, 16), f"font {encoding} {mincho}"]
            lines += [f"chars {first} 256 {rng.randrange(-1, 20)} 0" for first in starts]
            draw_same(check, f"glyphs {encoding} {mincho}", lines)


def exfont_lines(rng):
    lines = ["font 1252 0"]
    for system in [(160, 80), (40, 60)]:
        lines += pictures(rng, 16, 16, system)
        # All places up to 16 columns and 6 rows, then some far away
        for color in (-1, 0, 7, 19):
            lines += [f"chars {row << 8} 16 {color} 1" for row in range(6)]
        lines += [f"chars {first} 4 1 1" for first in (0x0400, 0x00FF, 0xFF00, 0xFFFD)]
    lines += pictures(rng, 40, 20)
    for _ in range(300):
        code = 0xFF0000 | rng.randrange(5) << 8 | rng.randrange(14)
        x, y = rng.randrange(-14, 42), rng.randrange(-14, 22)
        lines.append(rng.choice([f"glyph {x} {y} {rng.randrange(-1, 20)} {code} 1",
                                 f"glyphc {x} {y} {channels(rng)} {code} 1", f"glyphsize {code} 1"]))
    return lines


def check_borders(check, rng, rounds):
    """Colors outside of the system graphic, positions outside of the picture, system
    graphics of other sizes."""
    lines = []
    colors = [*range(-3, 26), 100, 199, 1000, -11, -100, 2147483647, -2147483648]
    for system in [(160, 80), (160, 64), (100, 100), (30, 50), (16, 32), (17, 33), (1, 1), (0, 0), (320, 240)]:
        lines += pictures(rng, 24, 16, system)
        lines.append(f"font {rng.choice(FONTS)} {rng.randrange(2)}")
        for color in colors:
            code = rng.choice([65, 0x3042, 0xAC00, 0x2588, 0x2592, 0xE000])
            lines.append(f"glyph {rng.randrange(-4, 16)} {rng.randrange(-4, 8)} {color} {code} 0")
    for width, height in [(1, 1), (6, 12), (13, 13), (40, 30), (0, 0)]:
        lines += pictures(rng, width, height)
        lines.append("font 932 0")
        xs = [-100000, -33000, -40, -13, -12, -11, -7, -6, -5, -1, 0, 1, width - 13, width - 7, width - 1, width, 33000, 100000]
        ys = [-100000, -13, -12, -11, -1, 0, 1, height - 12, height - 1, height, 100000]
        for x in xs:
            for y in ys:
                code = rng.choice([0x2588, 0x2592, 0x56FD, 77])
                lines.append(rng.choice([f"glyph {x} {y} {rng.randrange(-1, 20)} {code} 0",
                                         f"glyphc {x} {y} {channels(rng)} {code} 0"]))
        for x in xs:
            lines.append(f"text {x} 0 1 {rng.choice(ALIGNS)} {hexed('AB$C')}")
    for _ in range(rounds * 5):
        lines.append(f"glyphc {rng.randrange(-8, 8)} {rng.randrange(-8, 8)} {channels(rng)} {rng.randrange(0x20, 0x3100)} 0")
    draw_same(check, "borders", lines)


def check_texts(check, rng, rounds):
    for part in range(8):
        lines = []
        for i in range(rounds):
            if i % 10 == 0:
                lines += pictures(rng, rng.choice([320, 96, 20]), rng.choice([16, 40, 13]))
                lines.append(f"font {rng.choice(FONTS + ['950', 'UTF-8', '1251'])} {rng.randrange(2)}")
            text = hexed(draw_text(rng))
            x, y = rng.randrange(-60, 200), rng.randrange(-6, 14)
            color = rng.randrange(-1, 20)
            lines.append(f"text {x} {y} {color} {rng.choice(ALIGNS)} {text}")
            lines.append(f"size {text}")
            lines.append(f"textc {x} {y} {channels(rng)} {text}")
            lines.append(f"rectc {x} {y} {rng.randrange(-20, 200)} 16 {channels(rng)} {rng.choice(ALIGNS)} {text}")
            limit = rng.choice([-1, 0, 5, 6, 11, 12, 30, 60, 100, 200, 300, 1000])
            lines.append(f"wrap {limit} {text}")
        draw_same(check, f"texts {part}", lines)
    lines = [*pictures(rng, 64, 16), "font 1252 0"]
    for text in ["", " ", "  ", "a ", " a", "a  b", "$A", "$a$", "$", "\n", "\n\n", "a\nb\n", "\x00", "\x00a"]:
        lines += [f"text 30 0 0 {align} {hexed(text)}" for align in ALIGNS]
        lines += [f"textc 1 1 255 255 255 255 {hexed(text)}", f"size {hexed(text)}"]
        lines += [f"wrap {limit} {hexed(text)}" for limit in (-1, 0, 6, 12, 100)]
    draw_same(check, "short texts", lines)


def png(width, height, depth, kind, rows, extra=()):
    def chunk(name, content):
        return struct.pack(">I", len(content)) + name + content + struct.pack(">I", zlib.crc32(name + content))
    header = struct.pack(">IIBBBBB", width, height, depth, kind, 0, 0, 0)
    data = zlib.compress(b"".join(b"\0" + row for row in rows))
    return b"\x89PNG\r\n\x1a\n" + b"".join(
        [chunk(b"IHDR", header), *(chunk(*c) for c in extra), chunk(b"IDAT", data), chunk(b"IEND", b"")])


def extra_fonts(rng):
    """Files that a game can bring as its extra font: black and white, colored, too small,
    too large, without transparency and damaged ones."""
    palette = bytes([0, 0, 0, 255, 255, 255, 200, 40, 40, 0, 0, 254, 1, 1, 1]) + bytes(3 * 251)

    def indices(width, height, colors):
        # Symbols of one color next to such with several
        return [bytes(rng.choice(colors if (x // 12 + y // 12) % 3 == 0 else [0, 1]) for x in range(width))
                for y in range(height)]

    result = {}
    for name, (width, height) in {"full": (156, 48), "small": (30, 14), "large": (312, 120)}.items():
        result[name + ".png"] = png(width, height, 8, 3, indices(width, height, [0, 1, 2, 3, 4]), [(b"PLTE", palette)])
    rgba = [b"".join(rng.choice([b"\0\0\0\0", b"\xff\xff\xff\xff", b"\x80\x40\x20\xff", b"\xff\xff\xff\x80",
                                 b"\0\0\xff\xff", b"\xff\0\0\xff"]) for _ in range(156)) for _ in range(48)]
    result["colors.png"] = png(156, 48, 8, 6, rgba)
    result["gray.png"] = png(156, 48, 8, 0, [bytes(rng.choice([0, 1, 127, 255]) for _ in range(156)) for _ in range(48)])
    result["opaque.png"] = png(156, 48, 8, 2, [bytes(rng.choice([0, 255]) for _ in range(156 * 3)) for _ in range(48)])
    rows = indices(156, 48, [0, 1, 2, 4])
    info = struct.pack("<IiiHHIIiiII", 40, 156, 48, 1, 8, 0, 0, 0, 0, 256, 0)
    colors = b"".join(palette[i:i + 3][::-1] + b"\0" for i in range(0, 768, 3))
    pixels = b"".join(reversed(rows))
    start = 14 + len(info) + len(colors)
    result["font.bmp"] = b"BM" + struct.pack("<IHHI", start + len(pixels), 0, 0, start) + info + colors + pixels
    result["font.xyz"] = b"XYZ1" + struct.pack("<HH", 156, 48) + zlib.compress(palette + b"".join(rows))
    # A depth that no PNG has
    result["damaged.png"] = png(156, 48, 7, 3, [], [(b"PLTE", palette)])
    result["text.png"] = b"not a picture"
    result["empty.png"] = b""
    return result


def check_exfont(check, rng):
    draw_same(check, "built-in exfont", exfont_lines(rng))
    with tempfile.TemporaryDirectory() as folder:
        for name, content in extra_fonts(rng).items():
            path = Path(folder, name)
            path.write_bytes(content)
            draw_same(check, f"exfont {name}", exfont_lines(rng), [str(path)])


def check_draw(check, rng, rounds):
    check_glyphs(check, rng)
    check_exfont(check, rng)
    check_borders(check, rng, rounds)
    check_texts(check, rng, rounds)


def main():
    check = Check.from_args(__doc__)
    rng = random.Random(check.options.seed)
    rounds = check.options.rounds or 200
    check_pages(check, rng, rounds)
    check_utf8(check, rng, rounds)
    check_names(check)
    check_normalize(check, rng, rounds)
    check_helpers(check, rng, rounds)
    check_ini(check, rng, rounds)
    check_draw(check, rng, rounds)
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
