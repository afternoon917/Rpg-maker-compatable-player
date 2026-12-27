#!/usr/bin/env python3
"""Random small games for fonts, translations, the debug menu and module and GUS music, to compare an
engine with the original one (the programs need FreeType, HarfBuzz, libxmp and WildMidi).

Every numbered game is made from its kind and number only.

  extra_games.py run     --engine HEADLESS --out DIR [--kind KIND] [--count N] [--first 0] [--jobs 4]
                         [--games GAMES] [--fonts DIR] [--testgames DIR] [--only TEXT] [--part 1/3]
                         [-- driver options]
  extra_games.py make    --games GAMES [--kind KIND] [--count N] [--first 0] [--jobs 4] [--fonts DIR]
  extra_games.py compare DIR_A DIR_B [--show 20] [--common]

Kinds (and their themes, which take turns):
  fonts         a folder Font in the game (TTF, OTF, TTC, WOFF, FON, FNT, BDF, embedded bitmaps,
                colour emoji, damaged files, only one of the two): messages with control codes,
                choices, names, shop, inn, menus, number input, battles, pictures of text of the
                Maniac Patch (messages, strings, options)
  translations  a folder Language (meta.ini variants, .po files of the database, map tree and
                maps, pictures, music and fonts of a language): language chosen at the start, from the
                title, in the settings, by an event or with --language, changed while events run,
                saving and loading, syntax errors. Some games are walks of TestGame-2000 and
                TestGame-EasyRPG with their own translations (start, title, settings, events, option,
                switch, save, errors, testgame)
  debug         the debug menu: every entry of its main menu on the map and in battle,
                then random keys. In made games (2000, 2003, Maniac, EasyRPG), in copies of the test games
                and in their battle tests. --test-play does nothing with the headless driver, so test
                play is switched on by the Maniac Patch command 3018
  music         MOD, XM, S3M and IT files and MIDI files with GUS patches (wildmidi.cfg in the game):
                fades, tempo, balance, loops, memorized music, sound effects, the settings
                (modules, midi, mixed, settings). The sound is part of the trace

Fonts are not part of the repository. --fonts (or the environment variable EXTRA_FONTS) names a folder
with the files of FONT_FILES; only the kinds "fonts" and "translations" need it. --testgames (or
TESTGAMES) is the folder with TestGame-2000 and the others, which are not changed. lcf2xml is taken
from --lcf2xml or LCF2XML.

Both engines have to use the same folder of games (--games): some messages name a file, and they are
drawn on the screen.

Left out, because the original crashes or its result depends on the computer:
- --language with a folder name in another case than the folder has (an assert, without it undefined)
- a change of the language during a battle: the original crashes (use after free in the battle animation)
- damaged fonts that FreeType opens but cannot draw from: only files that it opens well or not at all
- damaged module files and patches (the libraries are compared on their own)
"""
import argparse
import concurrent.futures
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

import battle_games as battle
import draw_maps as draw
import patch_games as patch
import random_maps as base
import scenarios
import sound_cases
from random_maps import Random, Text, struct_xml

KINDS = ["fonts", "translations", "debug", "music"]
COUNTS = {"fonts": 112, "translations": 108, "debug": 80, "music": 96}
THEMES = {
    "fonts": ["messages", "strings", "options", "strings"],
    "translations": ["start", "title", "settings", "events", "option", "switch", "save", "errors", "testgame"],
    "debug": ["made", "made", "made", "testgame"],
    "music": ["modules", "midi", "mixed", "settings"],
}
VERSIONS = ["2003e", "2003", "2000"]
TESTGAMES = ["2000", "2003", "Maniac", "EasyRPG"]

# Files of --fonts, all free fonts. The .fon files are those of Wine, the .bdf files are X11's and spleen
FONT_FILES = [
    "DejaVuSans.ttf", "DejaVuSans-Bold.ttf", "DejaVuSerif.ttf", "LiberationSerif-Regular.ttf", "LiberationSerif-Bold.ttf",
    "LiberationSerif-Italic.ttf", "LiberationSerif-BoldItalic.ttf", "Inter-Regular.otf", "Loma.otf", "wqy-zenhei.ttc", "NotoColorEmoji.ttf",
    "gulim.ttf", "NanumGothic.ttf", "VL-Gothic-Regular.ttf", "jvgasys.fon", "vgafix.fon", "sserifer.fon", "courer.fon", "smae1256.fon",
    "vgas874.fon", "6x13.bdf", "clR6x12.bdf", "spleen-6x12.bdf",
]

SCRIPTS = {
    "latin": ["Hello", "a", "The hero", "of", "gold!", "What?", "(...)", "100%", "AVATAR", "To.", "fi", "ffl", "WAVE", "gjpqy", "Il1", "~^_`{|}"],
    "western": ["Ärger", "déjà", "façade", "¿Qué?", "Øre", "straße", "cœur", "€5", "½", "“q”", "…", "—"],
    "cyrillic": ["Привет", "мир", "ёж", "Щука", "да!", "№1"],
    "greek": ["Ω", "αβγ", "Ψυχή", "ΰ"],
    "japanese": ["勇者", "は", "を手に入れた。", "「はい」", "ﾊﾟﾜｰ", "……", "扉", "が開いた", "１２３", "！"],
    "korean": ["용사", "는", "문을 열었다.", "안녕!", "열쇠", "아이템을", "100원"],
    "chinese": ["勇者", "获得了", "金币。", "你好！", "龘", "门打开了"],
    "arabic": ["مرحبا", "بالعالم", "البطل", "١٢٣", "لا", "الله"],
    "hebrew": ["שלום", "עולם", "(אבג)", "שָׁלוֹם"],
    "thai": ["สวัสดี", "ผู้กล้า", "น้ำ", "ที่", "ปู่"],
    "combining": ["e\u0301", "a\u030a\u0301", "n\u0303", "\u0301x", "Z\u0351\u036b\u0343", "o\u20dd", "क्षि", "\u200d", "\u00ad", "\u00a0", "\u3000"],
    "emoji": ["😀", "🎉", "❤", "🇯🇵", "👨‍👩‍👧", "✔", "☃", "1️⃣", "👍🏽"],
    "odd": ["\U00010348", "\ufffd", "\t", "\u202eabc", "ﬁ"],
}
def xml_text(string):
    """lcf2xml reads the bytes below 32 from the characters U+E000 and up (XML has no place for them)"""
    return Text("".join(chr(0xE000 + ord(c)) if c < " " and c != "\n" else c for c in string))


# Codepage of the game, scripts that it can hold
ENCODINGS = [
    ("65001", list(SCRIPTS)), ("65001", ["latin", "western", "emoji", "combining"]), ("65001", ["latin", "arabic", "hebrew", "thai", "odd"]),
    ("1252", ["latin", "western"]), ("932", ["latin", "japanese"]), ("949", ["latin", "korean"]), ("936", ["latin", "chinese"]),
    ("1251", ["latin", "cyrillic"]),
]


def fonts_dir(options):
    folder = options.fonts or os.environ.get("EXTRA_FONTS")
    if not folder or not all((Path(folder) / name).exists() for name in FONT_FILES):
        missing = [name for name in FONT_FILES if not folder or not (Path(folder) / name).exists()]
        raise SystemExit(f"--fonts DIR (or EXTRA_FONTS) with these files is needed: {', '.join(missing)}")
    return Path(folder)


def testgames_dir(options):
    folder = options.testgames or os.environ.get("TESTGAMES")
    if not folder or not (Path(folder) / "TestGame-2000").is_dir():
        raise SystemExit("--testgames DIR (or TESTGAMES) with TestGame-2000 and the others is needed")
    return Path(folder).resolve()


# ---------------------------------------------------------------- font files that are made here


def sfnt_tables(data, at=0):
    count = struct.unpack_from(">H", data, at + 4)[0]
    return [struct.unpack_from(">4sIII", data, at + 12 + 16 * i) for i in range(count)]


def woff(data):
    tables = sfnt_tables(data)
    directory, body = [], b""
    start = 44 + 20 * len(tables)
    for tag, checksum, offset, length in tables:
        plain = data[offset:offset + length]
        packed = zlib.compress(plain, 6)
        if len(packed) >= length:
            packed = plain
        directory.append(struct.pack(">4sIIII", tag, start + len(body), len(packed), length, checksum))
        body += packed + bytes(-len(packed) % 4)
    size = 12 + 16 * len(tables) + sum((t[3] + 3) & ~3 for t in tables)
    header = struct.pack(">4s4sIHHIHHIIIII", b"wOFF", data[:4], start + len(body), len(tables), 0, size, 1, 0, 0, 0, 0, 0, 0)
    return header + b"".join(directory) + body


def ttc(*fonts):
    """A collection of TrueType fonts; only the first one is used by the engine"""
    header = 12 + 4 * len(fonts)
    sizes = [12 + 16 * len(sfnt_tables(f)) for f in fonts]
    offsets = [header + sum(sizes[:i]) for i in range(len(fonts))]
    body_at = header + sum(sizes)
    directories, body = b"", b""
    for font in fonts:
        tables = sfnt_tables(font)
        directories += font[:12]
        for tag, checksum, offset, length in tables:
            directories += struct.pack(">4sIII", tag, checksum, body_at + len(body), length)
            body += font[offset:offset + length] + bytes(-length % 4)
    return struct.pack(">4sII", b"ttcf", 0x10000, len(fonts)) + struct.pack(f">{len(fonts)}I", *offsets) + directories + body


def read_bdf(data):
    """{code: (advance, (width, height, x, y), rows)}, ascent, descent"""
    glyphs, ascent, descent, box = {}, None, 0, (8, 8, 0, 0)
    code, advance, bbx, rows = None, 0, box, None
    for line in data.decode("latin-1").split("\n"):
        words = line.split()
        if not words:
            continue
        key = words[0]
        if key == "FONT_ASCENT":
            ascent = int(words[1])
        elif key == "FONT_DESCENT":
            descent = int(words[1])
        elif key == "FONTBOUNDINGBOX":
            box = tuple(map(int, words[1:5]))
        elif key == "ENCODING":
            code = int(words[1])
        elif key == "DWIDTH":
            advance = int(words[1])
        elif key == "BBX":
            bbx = tuple(map(int, words[1:5]))
        elif key == "BITMAP":
            rows = []
        elif key == "ENDCHAR":
            glyphs[code] = (advance, bbx, rows)
            rows = None
        elif rows is not None:
            rows.append(key)
    if ascent is None:
        ascent, descent = box[1] + box[3], -box[3]
    return glyphs, ascent, descent


def fnt(bdf, version=0x200, widths=None):
    """A Windows FNT font with the characters 32 to 255 of a BDF font"""
    glyphs, ascent, descent = read_bdf(bdf)
    height = ascent + descent
    pictures = []
    for code in range(32, 256):
        advance, (bw, bh, bx, by), rows = glyphs.get(code, (4, (0, 0, 0, 0), []))
        width = (widths or {}).get(chr(code), advance)
        pitch = (width + 7) // 8
        columns = bytearray(pitch * height)
        for r in range(min(bh, len(rows))):
            y = ascent - by - bh + r
            bits, total = int(rows[r], 16), len(rows[r]) * 4
            for x in range(bw):
                at = x + bx
                if 0 <= y < height and 0 <= at < width and x < total and bits >> (total - 1 - x) & 1:
                    columns[at // 8 * height + y] |= 0x80 >> at % 8
        pictures.append((width, bytes(columns)))
    header, entry = (148, "<HI") if version == 0x300 else (118, "<HH")
    start = header + struct.calcsize(entry) * (len(pictures) + 1)
    table, body = b"", b""
    for width, data in pictures:
        table += struct.pack(entry, width, start + len(body))
        body += data
    table += struct.pack(entry, 8, start + len(body))
    body += bytes(height)
    name_at = start + len(body)
    name = b"made\0"
    widest = max(w for w, _ in pictures)
    head = struct.pack("<HI60sHHHHHHHBBBHBHHBHHBBBBHIIII", version, name_at + len(name), b"made", 0, 9, 96, 96, ascent, 0, 0, 0, 0, 0, 400, 0,
                       0, height, 0x30, widest, widest, 32, 255, 31, 0, 0, 0, name_at, 0, start)
    return head + bytes(header - len(head)) + table + body + name


def fon(*fonts):
    """A 16 bit library with FNT resources"""
    shift = 4
    stub = bytearray(64)
    stub[0:2] = b"MZ"
    struct.pack_into("<I", stub, 60, 64)
    resources_size = 2 + 8 + 12 * len(fonts) + 2
    start = (64 + 64 + resources_size + 16 + 15) & ~15
    entries, body = b"", b""
    for data in fonts:
        data += bytes(-len(data) % 16)
        entries += struct.pack("<HHHHI", (start + len(body)) >> shift, len(data) >> shift, 0, 0, 0)
        body += data
    resources = struct.pack("<H", shift) + struct.pack("<HHI", 0x8008, len(fonts), 0) + entries + struct.pack("<H", 0) + b"fontnames"
    header = bytearray(64)
    header[0:2] = b"NE"
    struct.pack_into("<HH", header, 36, 64, 64 + len(resources))
    result = bytes(stub) + bytes(header) + resources
    return result + bytes(start - len(result)) + body


def rm2000_bdf(bdf):
    """The same BDF under the name that the engine knows: it gets the fixed advance of 6"""
    lines = [line for line in bdf.decode("latin-1").split("\n") if not line.startswith("FAMILY_NAME")]
    at = next(i for i, line in enumerate(lines) if line.startswith("STARTPROPERTIES"))
    lines[at] = f"STARTPROPERTIES {int(lines[at].split()[1]) + 1}"
    lines.insert(at + 1, 'FAMILY_NAME "RM2000"')
    return "\n".join(lines).encode("latin-1")


class Fonts:
    """Font files by a short name: (ending, how to get the bytes: a file of --fonts, or a function of its folder)"""

    def __init__(self, folder):
        self.folder = folder

    def read(self, name):
        return (self.folder / name).read_bytes()

    MADE = {
        "woff": ("woff", lambda f: woff(f.read("DejaVuSerif.ttf"))),
        "woffotf": ("woff", lambda f: woff(f.read("Loma.otf"))),
        "ttc": ("ttc", lambda f: ttc(f.read("LiberationSerif-Regular.ttf"), f.read("DejaVuSans.ttf"))),
        "fnt2": ("fnt", lambda f: fnt(f.read("6x13.bdf"))),
        "fnt3": ("fnt", lambda f: fnt(f.read("clR6x12.bdf"), 0x300)),
        "fonne": ("fon", lambda f: fon(fnt(f.read("spleen-6x12.bdf")), fnt(f.read("6x13.bdf"), 0x300))),
        # The widths by which the engine knows copies of the broken font of RPG Maker 2000
        "rmfnt": ("fnt", lambda f: fnt(f.read("6x13.bdf"), widths={"h": 6, "l": 4, "I": 15, " ": 15})),
        "rmbdf": ("bdf", lambda f: rm2000_bdf(f.read("6x13.bdf"))),
        "short": ("ttf", lambda f: f.read("DejaVuSans.ttf")[:700]),
        "garbage": ("ttf", lambda f: b"This is no font." * 40),
        "empty": ("otf", lambda f: b""),
        "shortwoff": ("woff", lambda f: woff(f.read("DejaVuSerif.ttf"))[:300]),
        "shortfon": ("fon", lambda f: f.read("vgafix.fon")[:200]),
        "shortbdf": ("bdf", lambda f: f.read("6x13.bdf")[:1500]),
        "notwoff2": ("woff2", lambda f: b"wOF2" + bytes(100)),
    }
    DAMAGED = ["short", "garbage", "empty", "shortwoff", "shortfon", "shortbdf", "notwoff2"]
    FILES = {
        "sans": "DejaVuSans.ttf", "serif": "DejaVuSerif.ttf", "liberation": "LiberationSerif-Regular.ttf", "inter": "Inter-Regular.otf",
        "loma": "Loma.otf", "zenhei": "wqy-zenhei.ttc", "emoji": "NotoColorEmoji.ttf", "gulim": "gulim.ttf", "nanum": "NanumGothic.ttf",
        "vl": "VL-Gothic-Regular.ttf", "jvga": "jvgasys.fon", "vgafix": "vgafix.fon", "sserif": "sserifer.fon", "courier": "courer.fon",
        "arabicfon": "smae1256.fon", "thaifon": "vgas874.fon", "bdf": "6x13.bdf", "clean": "clR6x12.bdf", "spleen": "spleen-6x12.bdf",
    }
    ALL = [*FILES, "woff", "woffotf", "ttc", "fnt2", "fnt3", "fonne", "rmfnt", "rmbdf", *DAMAGED]

    def put(self, root, path, key):
        """Writes the font as root/path.ending. Large ones are hard links"""
        if key in self.FILES:
            source = self.folder / self.FILES[key]
            target = root / f"{path}{source.suffix}"
            target.parent.mkdir(parents=True, exist_ok=True)
            target.unlink(missing_ok=True)
            try:
                os.link(source, target)
            except OSError:
                shutil.copyfile(source, target)
        else:
            ending, make = self.MADE[key]
            target = root / f"{path}.{ending}"
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(make(self))
        return target


# ---------------------------------------------------------------- event commands


class Events:
    """A list of event commands"""

    def __init__(self):
        self.out, self.indent = [], 0

    def add(self, code, *parameters, string=""):
        self.out.append(struct_xml("EventCommand", {"code": code, "indent": self.indent, "string": xml_text(string), "parameters": list(parameters)}))

    def block(self, *commands):
        self.indent += 1
        for command in commands:
            command()
        self.add(10)
        self.indent -= 1

    def message(self, lines):
        self.add(10110, string=lines[0])
        for line in lines[1:]:
            self.add(20110, string=line)

    def choice(self, names, cancel=1):
        self.add(10140, cancel, string="/".join(names))
        for i, name in enumerate(names):
            self.add(20140, i, string=name)
            self.block(lambda: self.variable(5, i + 1))
        self.add(20141)

    def variable(self, number, value, operation=0):
        self.add(10220, 0, number, number, operation, 0, value, 0)

    def switch(self, number, operation=0):
        self.add(10210, 0, number, number, operation)

    def wait(self, tenths):
        self.add(11410, tenths, 0)

    def picture(self, number, name, x=160, y=120, transparency=0):
        self.add(11110, number, 0, x, y, 0, 100, transparency, 1, 100, 100, 100, 100, 0, 0, string=name)

    def string_picture(self, number, text, x, y, font="", system="sys0", size=12, spaces=(0, 0), look=0, width=0, height=0,
                       zoom=100, transparency=0, origin=0, transparent=1, layer=7):
        self.add(3007, origin << 24, number, x, y, zoom, transparency, 100, 100, 100, 100, 0, 0, 0, look,
                 transparent | spaces[0] << 8 | spaces[1] << 16, layer, 0, 0, width, height, size, 1, 0,
                 string=f"\x01{text}\x01{system}\x01{font}")

    def music(self, name, fade=0, volume=100, tempo=100, balance=50):
        self.add(11510, fade, volume, tempo, balance, string=name)

    def sound(self, name, volume=100, tempo=100, balance=50):
        self.add(11550, volume, tempo, balance, string=name)

    def xml(self):
        return "".join(self.out)  # lcf2xml ends the list itself

    def load_if_chosen(self):
        """Loads slot 1 only when asked to: a load on every pass would go round for ever"""
        self.add(10140, 2, string="stay/load")
        for i, name in enumerate(("stay", "load")):
            self.add(20140, i, string=name)
            self.indent += 1
            if i:
                self.add(3003, 0, 1, 0)
            self.add(10)
            self.indent -= 1
        self.add(20141)


# ---------------------------------------------------------------- a game


# The battle games leave these out: without them the title screen and the menu have no words
TITLE_TERMS = {"new_game": "New Game", "load_game": "Continue", "exit_game": "End", "menu_save": "Save", "menu_quit": "Quit",
               "menu_equipment": "Equip"}


class Game(battle.Game):
    """The database of the battle games, and maps of its own"""

    def __init__(self, kind, number, vocabulary=("latin",), version=None, encoding="1252"):
        rng = Random("extra", kind, number)
        version = version or rng.weighted([(3, "2003e"), (1, "2003"), (2, "2000")])
        self.vocabulary = list(vocabulary)
        super().__init__(number * len(battle.KINDS) + battle.KINDS.index(version))
        self.number, self.rng, self.encoding = number, rng, encoding
        self.folder = f"{kind}{number:04}-{THEMES[kind][number % len(THEMES[kind])]}"
        self.battle_test = self.wanders = self.extended = self.old_system = False
        self.menus, self.fights = True, False
        self.common_events, self.terms, self.troop_pages = {}, {}, {}
        self.patch = self.theme = "none"  # what patch_games.py asks about its own games
        self.files, self.ini = {}, {}
        self.terms = dict(TITLE_TERMS)
        self.second_map = False

    def word(self):
        rng = self.rng
        return rng.pick(SCRIPTS[rng.pick(self.vocabulary)])

    def words(self, low=1, high=3):
        return " ".join(self.word() for _ in range(self.rng.between(low, high)))


def map_xml(events, chipset=1):
    """events: [(id, x, y, [page xml, ...])] on a map of 20x15"""
    body = "".join(struct_xml("Event", {"name": Text(f"EV{number:04}"), "x": x, "y": y, "pages": "".join(pages)}, number)
                   for number, x, y, pages in events)
    lower = [5000 + (7 * i + i // 20) % 20 for i in range(300)]
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": chipset, "width": 20, "height": 15, "lower_layer": lower, "upper_layer": [10000] * 300, "events": body}) + "</LMU>\n"


def tree_xml(names):
    root = struct_xml("MapInfo", {"name": Text("Game"), "type": 0}).replace("<MapInfo>", '<MapInfo id="0000">')
    maps = "".join(struct_xml("MapInfo", {"name": Text(name), "parent_map": 0, "indentation": 1, "type": 1, "background_type": 2,
                                          "background_name": Text("back2"), "teleport": 1, "escape": 1, "save": 1}, i)
                   for i, name in enumerate(names, 1))
    start = struct_xml("Start", {"party_map_id": 1, "party_x": 9, "party_y": 7})
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMT>\n' + struct_xml("TreeMap", {
        "maps": root + maps, "tree_order": list(range(len(names) + 1)), "active_node": 1, "start": start}) + "</LMT>\n"


def page(number, script, trigger=0, switch=0, character="", **fields):
    return patch.page_xml(number, script, trigger, switch, character, **fields)


def npcs(game, texts=True):
    """Figures with something to say"""
    result = []
    for number, (x, y) in enumerate(((7, 5), (12, 9), (5, 10)), 3):
        script = Events()
        if texts:
            script.message([game.words(2, 5)])
        second = Events()
        second.message([f"page two {number}"])
        result.append((number, x, y, [page(1, script.xml(), 0, 0, "chara0", character_direction=2, move_type=1 if number == 3 else 0),
                                      page(2, second.xml(), 0, 9, "chara0")]))
    return result


def system_png(variant):
    """A system graphic on which text can be read: the ones of the other games are noise"""
    colours = bytearray(768)

    def colour(i, r, g, b):
        colours[3 * i:3 * i + 3] = bytes((r % 256, g % 256, b % 256))

    for i in range(8):  # the background, a gradient
        colour(1 + i, 10 + 30 * variant, 20 + 4 * i, 60 + 10 * i)
    colour(9, 200, 200, 220)  # frame
    colour(10, 120, 120, 150)
    colour(11, 8, 8, 8)  # shadow
    bright = [(255, 255, 255), (80, 160, 255), (255, 80, 80), (80, 255, 80), (255, 255, 80), (255, 80, 255), (80, 255, 255), (255, 160, 60),
              (160, 160, 160), (255, 190, 200), (190, 255, 160), (160, 190, 255), (255, 230, 150), (150, 230, 200), (230, 150, 255),
              (200, 120, 60), (120, 200, 60), (60, 120, 200), (240, 240, 190), (100, 100, 100)]
    for n, (r, g, b) in enumerate(bright):
        for shade in range(4):
            colour(20 + 4 * n + shade, r - 18 * shade * (variant + 1), g - 14 * shade, b - 9 * shade)
    rows = []
    for y in range(80):
        row = bytearray(160)
        for x in range(160):
            if y >= 48:
                row[x] = 20 + 4 * ((y - 48) // 16 * 10 + x // 16) + (y % 16) // 4
            elif x < 32 and y < 32:
                row[x] = 1 + y // 4
            elif x < 64 and y < 32:
                edge = min(x - 32, 63 - x, y, 31 - y)
                row[x] = 9 if edge in (1, 2) else 10 if edge == 3 else 0
            elif x < 96 and y < 32:
                row[x] = 10 if (x + y) % 16 < 2 else 0
            elif 16 <= x < 32 and 32 <= y < 48:
                row[x] = 11
            elif x >= 128 and y >= 32:
                row[x] = 9 if (x - y) % 5 == 0 else 0
        rows.append(bytes(row))
    return draw.png(rows, bytes(colours), "png8")


def write_game(root, game, maps, names, lcf2xml, database=None):
    """Writes database, map tree, maps and the usual files of a game"""
    files = {"RPG_RT.edb": database or patch.database_xml(game), "RPG_RT.emt": tree_xml(names)}
    for i, text in enumerate(maps, 1):
        files[f"Map{i:04}.emu"] = text
    with tempfile.TemporaryDirectory() as temporary:
        paths = []
        for name, text in files.items():
            path = Path(temporary) / name
            path.write_text(text, encoding="utf-8")
            paths.append(str(path))
        done = subprocess.run([lcf2xml, "--2k3" if game.is_2k3 else "--2k", "--encoding", game.encoding, *paths],
                              cwd=root, capture_output=True, text=True)
        made = ["RPG_RT.ldb", "RPG_RT.lmt", *(f"Map{i:04}.lmu" for i in range(1, len(maps) + 1))]
        if done.returncode or not all((root / name).exists() for name in made):
            raise SystemExit(f"{game.folder}: {done.stdout}{done.stderr}")
    data = {f"{path}.{ending}": content for path, (ending, content) in {**patch.pictures(game), **battle.pictures(game)}.items()}
    data.update({f"{path}.wav": content for path, content in {**battle.SOUNDS, **battle.MORE_SOUNDS}.items()})
    if not game.folder.startswith("music"):
        data.update({"System/sys0.png": system_png(0), "System/sys1.png": system_png(1)})
    data["RPG_RT.ini"] = b"[RPG_RT]\r\nGameTitle=Extra " + game.folder.split("-")[0].encode() + b"\r\nFullPackageFlag=1\r\n"
    if game.kind == "2003e":
        data["ultimate_rt_eb.dll"] = b""
    if game.ini:
        data["EasyRPG.ini"] = patch.ini_text(game.ini)
    data.update(game.files)
    for path, content in data.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(content)


def engine_flags(testgame):
    return "--2k" if testgame.name == "TestGame-2000" else "--2k3"


def test_play(script):
    """Switches test play on. --test-play does nothing with the headless driver: its front end
    (libretro) sets the flag from a setting of its own after the command line. The command of the
    Maniac Patch that sets game options can still do it"""
    script.add(3018, 0, 1, 0, 2)


def injected(root, testgame, map_id, script, lcf2xml, maniac=False):
    """A copy of a test game (hard links) with one more event on a map: it runs when the map is entered,
    then removes itself"""
    def link(source, target):
        try:
            os.link(source, target)
        except OSError:
            shutil.copyfile(source, target)

    shutil.copytree(testgame, root, copy_function=link, dirs_exist_ok=True)
    name = f"Map{map_id:04}"
    with tempfile.TemporaryDirectory() as temporary:
        temporary = Path(temporary)
        shutil.copyfile(testgame / f"{name}.lmu", temporary / f"{name}.lmu")

        def convert(path):
            done = subprocess.run([lcf2xml, engine_flags(testgame), "--encoding", "1252", path], cwd=temporary, capture_output=True, text=True)
            if done.returncode:
                raise SystemExit(f"{testgame}: {done.stdout}{done.stderr}")

        convert(f"{name}.lmu")
        tree = ET.parse(temporary / f"{name}.emu")
        events = tree.getroot().find("Map/events")
        number = 1 + max((int(e.get("id")) for e in events), default=0)
        script.add(12320)
        events.append(ET.fromstring(struct_xml("Event", {"name": Text("extra"), "x": 0, "y": 0, "pages": page(1, script.xml(), 3)}, number)))
        tree.write(temporary / f"{name}.emu", encoding="utf-8", xml_declaration=True)
        (temporary / f"{name}.lmu").unlink()
        convert(f"{name}.emu")
        (root / f"{name}.lmu").unlink()
        shutil.copyfile(temporary / f"{name}.lmu", root / f"{name}.lmu")
    if maniac:
        ini = root / "EasyRPG.ini"
        text = ini.read_text("latin-1") if ini.exists() else ""
        if "Maniac=" not in text:
            text = text.replace("[Patch]", "[Patch]\nManiac=1") if "[Patch]" in text else text + "\n[Patch]\nManiac=1\n"
            ini.unlink(missing_ok=True)
            ini.write_text(text, "latin-1")


def event_ids(testgame, map_id):
    """The events of a map, from the engine-independent copy that lcf2xml makes"""
    with tempfile.TemporaryDirectory() as temporary:
        shutil.copyfile(testgame / f"Map{map_id:04}.lmu", Path(temporary) / "m.lmu")
        subprocess.run([os.environ["LCF2XML_USED"], engine_flags(testgame), "--encoding", "1252", "m.lmu"], cwd=temporary,
                       capture_output=True, check=True)
        return [int(e.get("id")) for e in ET.parse(Path(temporary) / "m.emu").getroot().find("Map/events")]


def log_of(presses, last, before=()):
    """before: [(frame, button)] on screens before the game starts, where the frames count from the start"""
    lines = [scenarios.HEADER]
    lines += [f"F {frame},{button}\n" for frame, button in before]
    for frame in sorted(presses):
        lines.append(f"F {frame},{','.join(presses[frame])}\n")
    lines.append(f"F {last}\n")
    return "".join(lines)


def case(game, rng, log, args, frames, folder=None):
    return {"name": game if isinstance(game, str) else game.folder, "game": "made", "folder": folder or (game if isinstance(game, str) else game.folder),
            "encoding": None if isinstance(game, str) else game.encoding, "seed": str(1 + rng.below(1000)),
            # A configuration folder with a fixed name: saving the settings shows its path on the screen
            "args": [*args, "--config-path", "config", "--max-frames", str(frames)], "timeout": 120, "log": log}


def random_presses(rng, first, last, extra=()):
    """The decision button again and again, sometimes something else"""
    presses, frame = {}, first
    while frame < last:
        kind = rng.weighted([(12, ["DECISION"]), (2, ["DOWN"]), (1, ["UP"]), (1, ["LEFT"]), (1, ["RIGHT"]), (2, ["CANCEL"]),
                             (2, ["DOWN", "DECISION"]), (1, ["UP", "LEFT", "DECISION", "DECISION"]), *extra])
        for button in kind:
            presses[frame] = [button]
            frame += rng.between(3, 9)
        frame += rng.between(1, 14)
    return presses


# ---------------------------------------------------------------- fonts


def control_line(game):
    """A line of a message with control codes, in the scripts of the game"""
    rng = game.rng
    out = []
    for _ in range(rng.between(1, 6)):
        out.append(game.word())
        if rng.percent(55):
            n = rng.weighted([(8, rng.between(0, 9)), (3, rng.between(10, 19)), (1, 99)])
            out.append(rng.pick([
                f"\\c[{n}]", f"\\C[{n}]", f"\\s[{n}]", f"\\S[{n}]", f"\\n[{rng.below(5)}]", f"\\N[{n % 6}]", f"\\v[{rng.between(1, 4)}]",
                f"\\V[{n}]", "\\v[\\v[1]]", "\\$", "\\!", "\\.", "\\|", "\\^", "\\>fast\\<", "\\>", "\\<", "\\_", "\\\\", "$A", "$z", "$B$c",
                "$$", "$1", "\\c[25]", "\\x", "\\c", "\\v[", "\\",
            ]))
        if rng.percent(60):
            out.append(" ")
    if rng.percent(6):
        out.append(" " + "".join(game.word() for _ in range(rng.between(10, 25))))  # longer than the window
    return ("\\$" if rng.percent(4) else "") + "".join(out)


def talk(game, script):
    """One step of the messages of a font game"""
    rng = game.rng
    what = rng.weighted([(10, "message"), (3, "choice"), (2, "number"), (2, "face"), (1, "options"), (3, "font"), (1, "name"), (2, "hero"),
                         (1, "shop"), (1, "inn"), (1, "menu"), (1, "save"), (1, "picture"), (1, "battle"), (1, "title"), (1, "game"), (1, "teleport")])
    if what == "message":
        script.message([control_line(game) for _ in range(rng.weighted([(2, 1), (2, 2), (1, 3), (2, 4), (1, 6)]))])
    elif what == "choice":
        if rng.percent(50):
            script.message([control_line(game)])
        script.choice([game.words(1, 2).replace("/", "|") or "x" for _ in range(rng.between(2, 4))])
    elif what == "number":
        if rng.percent(50):
            script.message([control_line(game)])
        script.add(10150, rng.between(1, 6), rng.between(1, 4))
    elif what == "face":
        script.add(10130, rng.below(16), rng.below(2), rng.below(2), string=rng.weighted([(3, "face0"), (1, "")]))
        script.message([control_line(game), control_line(game)])
    elif what == "options":
        script.add(10120, rng.below(2), rng.below(3), rng.below(2), rng.below(2))
    elif what == "font":
        script.add(10680, rng.below(2), rng.below(2), string=rng.pick(["sys0", "sys1"]))
    elif what == "name":
        script.add(10740, rng.between(1, 3), rng.below(2), rng.below(2))
    elif what == "hero":
        actor = rng.between(1, 4)
        script.add(10610, actor, string=game.words(1, 3))
        script.add(10620, actor, string=game.words(1, 3))
        script.message([f"\\n[{actor}]: {game.words()}"])
    elif what == "shop":
        script.add(10720, rng.below(3), rng.below(3), 0, 0, *[rng.between(1, battle.ITEMS) for _ in range(rng.between(1, 7))])
    elif what == "inn":
        script.add(10730, rng.below(2), rng.between(0, 500), 0)
    elif what == "menu":
        script.add(11950)
    elif what == "save":
        script.add(11910)
    elif what == "picture":
        script.picture(rng.between(1, 5), rng.pick(["pic0", "pic1", "nothing"]), rng.below(320), rng.below(240))
    elif what == "battle":
        # A warning or a battle message may follow: both are drawn with the font of the game
        script.add(10710, 0, rng.between(1, battle.TROOPS), 0, 1, 1, 0, 0, 0, 1, 0, string="back1")
    elif what == "title":
        script.picture(rng.between(6, 9), "no such picture " + game.words(1, 2).replace("/", ""), 100, 100)
    elif what == "game":
        script.add(10320, 0, 0, rng.between(1, battle.ITEMS), 0, rng.between(1, 20))
        script.add(10310, 0, 0, rng.between(1, 99999))
    else:
        script.wait(rng.below(5))


FAMILIES = {
    # name in Font/: {suffix: file}. The engine tries -Bold (and so on), then -Regular, then the name alone
    "Full": {"-Regular": "liberation", "-Bold": "LiberationSerif-Bold.ttf", "-Italic": "LiberationSerif-Italic.ttf",
             "-BoldItalic": "LiberationSerif-BoldItalic.ttf"},
    "Heavy": {"": "sans", "-Bold": "DejaVuSans-Bold.ttf"},
    "Both": {"": "serif", "-Regular": "inter"},
}


def font_picture(game, script, names):
    rng = game.rng
    number = rng.between(1, 12)
    text = "\r\n".join(" ".join(control_line(game).replace("\\!", "").replace("\x01", "") for _ in range(1))
                       if rng.percent(35) else game.words(1, 5) for _ in range(rng.weighted([(4, 1), (2, 2), (1, 3), (1, 5)])))
    look = (rng.percent(12) | rng.weighted([(6, 0), (1, 1), (1, 2), (1, 3)]) << 8 | rng.percent(30) << 12 | rng.percent(35) << 13
            | rng.percent(35) << 14 | rng.percent(30) << 15 | rng.percent(20) << 16)
    automatic = rng.percent(75)
    script.string_picture(
        number, text, rng.between(0, 320), rng.between(0, 240), rng.pick(names), rng.weighted([(5, "sys0"), (2, "sys1"), (1, "")]),
        rng.weighted([(5, 12), (10, rng.between(6, 40)), (1, 6), (1, 40)]),
        (rng.weighted([(4, 0), (2, rng.between(1, 3)), (1, 12)]), rng.weighted([(4, 0), (2, rng.between(1, 6)), (1, 30)])), look,
        0 if automatic else rng.between(1, 300), 0 if automatic else rng.between(1, 200),
        rng.weighted([(6, 100), (1, 50), (1, 175)]), rng.weighted([(5, 0), (1, 40)]), rng.below(9), rng.below(2), rng.between(1, 9))


def make_fonts(root, number, fonts, lcf2xml):
    theme = THEMES["fonts"][number % 4]
    encoding, vocabulary = ENCODINGS[(number // 3) % len(ENCODINGS)]
    game = Game("fonts", number, vocabulary, encoding=encoding)
    rng = game.rng
    every = Fonts.ALL
    first = every[number % len(every)]
    second = every[(number * 7 + 11) % len(every)]
    which = rng.weighted([(5, "both"), (2, "first"), (2, "second"), (1, "none" if theme != "messages" else "first")])
    args = ["--new-game"]
    if which in ("both", "first"):
        fonts.put(root, "Font/Font", first)
    if which in ("both", "second"):
        fonts.put(root, "Font/Font2", second if which == "both" else first)
    if rng.percent(10):
        fonts.put(root, "Font/Font", rng.pick(["vgafix", "fnt2"]))  # two files with the name Font
    if theme == "options":
        for i, option in enumerate(("--font1", "--font2")):
            if rng.percent(75):
                path = fonts.put(root, f"opt/font{i + 1}", every[(number // 4 * 3 + i * 17) % len(every)])
                args += [option, str(path.resolve())]
            if rng.percent(60):
                args += [option + "-size", str(rng.weighted([(4, rng.between(6, 24)), (1, 12), (1, 40)]))]
        if which != "none" and rng.percent(60):
            shutil.rmtree(root / "Font", ignore_errors=True)  # fonts of the game would win
    names = []
    if theme == "strings":
        game.ini["Patch"] = {"Maniac": 1}
        for name, files in FAMILIES.items():
            if rng.percent(70):
                for suffix, source in files.items():
                    if suffix == "" or rng.percent(85):
                        if source in Fonts.FILES:
                            fonts.put(root, f"Font/{name}{suffix}", source)
                        else:
                            target = root / f"Font/{name}{suffix}.ttf"
                            target.parent.mkdir(parents=True, exist_ok=True)
                            os.link(fonts.folder / source, target) if not target.exists() else None
                names.append(name)
        for i, key in enumerate([every[(number // 2 + j * 9) % len(every)] for j in range(4)]):
            fonts.put(root, f"Font/x{i}", key)
            names.append(f"x{i}")
        names += ["Font", "Font2", "", "", "nothing here", "FONT", "x0"]
    script = Events()
    steps = 40
    script.add(10220, 0, 2, 2, 0, 0, 12345, 0)
    script.variable(1, rng.between(-99999, 999999))
    script.variable(3, 2)
    for _ in range(steps):
        if theme == "strings" or theme == "options" and rng.percent(5):
            if theme == "strings":
                for _ in range(rng.between(1, 3)):
                    font_picture(game, script, names)
                script.wait(rng.below(4))
                if rng.percent(10):
                    script.add(11130, rng.between(1, 12))
                if rng.percent(4):
                    script.add(3002, 0, 1, 0, 0)  # save, the fonts of the pictures are in the saved game
                    script.wait(1)
                    script.load_if_chosen()
                if rng.percent(30):
                    talk(game, script)
        else:
            talk(game, script)
    map_text = map_xml([(1, 0, 0, [page(1, script.xml(), 3)]), *npcs(game)])
    write_game(root, game, [map_text], [game.words(1, 2) or "map"], lcf2xml)
    last = 1100 if theme != "strings" else 700
    presses = random_presses(rng, 12, last)
    return case(game, rng, log_of({5: ["DECISION"], **presses}, last), args, last + 500)


# ---------------------------------------------------------------- translations

# folder: (scripts of its words, Code, what else its meta.ini has)
LANGUAGES = {
    "de": (["western", "latin"], "de_DE", {"Name": "Deutsch", "Description": "Auf Deutsch spielen.", "Term": "Sprache", "GameTitle": "Ein Spiel"}),
    "Ja": (["japanese"], "ja_JP", {"Name": "日本語", "Description": "日本語で遊ぶ", "Term": "言語", "GameTitle": "ゲーム"}),
    "ko": (["korean"], "ko_KR", {"Name": "한국어", "Term": "언어", "Description": "한국어"}),
    "zh": (["chinese"], "zh_CN", {"Name": "中文", "GameTitle": "游戏"}),
    "ru": (["cyrillic"], "ru_RU", {"Name": "Русский", "Description": "Играть по-русски", "Term": "Язык"}),
    "pl": (["western", "greek"], "", {}),
    "ar": (["arabic", "hebrew"], "ar", {"Name": "العربية", "Term": "لغة"}),
    "TW": (["chinese"], "zh_TW", {"Name": "繁體"}),
    "builtin": (["japanese", "latin"], "ja_JP", {"Name": "Built-in", "Font": "BuiltIn"}),
    "emoji": (["emoji", "combining", "thai"], "th_TH", {"Name": "Emoji 😀"}),
    "bare": (["western"], None, None),  # without meta.ini
    "empty": (["latin"], "en_US", {"Name": "Nothing translated"}),
}


def spelled(rng, name):
    """The name of a file in any case"""
    return rng.weighted([(6, name), (1, name.upper()), (1, name.lower()), (1, name.title())])


def po_string(rng, keyword, text):
    def escaped(part):
        return part.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")

    if ("\n" in text or len(text) > 30) and rng.percent(60) or rng.percent(4):
        parts = [p for p in text.replace("\n", "\n\0").split("\0") if p] or [""]
        if rng.percent(30):
            parts = [text[i:i + 7] for i in range(0, len(text), 7)] or [""]
        return keyword + ' ""\n' + "".join(f'"{escaped(p)}"\n' for p in parts)
    space = rng.weighted([(12, " "), (1, "   "), (1, "")])
    return f'{keyword}{space}"{escaped(text)}"\n'


def po_file(rng, entries, header=True):
    """entries: [(context, original, translation)]"""
    out = []
    if header:
        out.append('# A translation\nmsgid ""\nmsgstr ""\n"Project-Id-Version: x\\n"\n"Content-Type: text/plain; charset=UTF-8\\n"\n\n')
    for context, original, translation in entries:
        text = ""
        if rng.percent(25):
            text += rng.pick(["# comment\n", "#. ID 1, Page 1, Line 2\n", "#, fuzzy\n", "#: map.cpp:1\n", "\n", "#| msgid \"old\"\n"])
        if context:
            text += po_string(rng, "msgctxt", context)
        text += po_string(rng, "msgid", original) + po_string(rng, "msgstr", translation)
        out.append(text + rng.weighted([(12, "\n"), (1, "\n\n"), (1, "# after\n")]))
    result = "".join(out)
    if rng.percent(10):
        result = result.rstrip("\n")  # no newline at the end
    if rng.percent(8):
        result = result.rstrip("\n") + '\n\nmsgid "without an end"\n'
    if rng.percent(20):
        result = result.replace("\n", "\r\n")
    if rng.percent(5):
        result = "\ufeff" + result
    return result.encode()


BROKEN = [
    'msgid Hello\nmsgstr "x"\n', 'msgid "Hello"\nmsgstr "a\\tb"\n', 'msgid "Hello\nmsgstr "x"\n', 'msgid \nmsgstr "x"\n',
    'msgctxt "actors.name"\nmsgid "a"\nmsgstr x\n', 'msgid "a"\n# comment inside\nmsgstr "b"\n\n', 'msgid "a"\nmsgstr "b"\nmsgid "c"\nmsgstr "d"\n',
]


class Translator:
    def __init__(self, game, folder):
        scripts, _, _ = LANGUAGES[folder]
        self.game, self.rng, self.scripts, self.folder = game, game.random("language " + folder), scripts, folder

    def word(self):
        return self.rng.pick(SCRIPTS[self.rng.pick(self.scripts)])

    def words(self, low=1, high=3):
        return " ".join(self.word() for _ in range(self.rng.between(low, high)))

    def text(self, original):
        """The translation of a name or a term"""
        rng = self.rng
        return rng.weighted([(10, self.words(1, 2)), (4, f"{self.folder}:{original}"), (1, ""), (1, self.words(4, 9))])

    def box(self, original):
        """The translation of a message: more or fewer lines, more pages, or none"""
        rng = self.rng
        lines = original.split("\n")
        if rng.percent(8):
            return ""
        if rng.percent(7):
            return "<easyrpg:delete_page>" + rng.pick(["", "\nnot this"])

        def some(count):
            return "\n".join(f"{self.words(1, 3)} {line[:12]}".strip() if rng.percent(60) else self.words(1, 4) for line in (lines * 3)[:count])

        count = rng.weighted([(5, len(lines)), (2, max(1, len(lines) - 1)), (2, len(lines) + 1), (1, 1), (1, 4), (1, 7)])
        result = some(count)
        while rng.percent(14):
            result += "\n<easyrpg:new_page>\n" + some(rng.between(1, 5))
        result += rng.weighted([(12, ""), (1, "\n<easyrpg:new_page>"), (1, "\n"), (1, "\n\nlast")])
        if rng.percent(3):
            result = "<easyrpg:new_page>\n" + result
        if rng.percent(3):
            result += "\n<easyrpg:delete_page>"
        return result


def command_texts(xml):
    """(messages and choices, names of heroes, titles, texts of string pictures) of the commands of a list"""
    messages, names, titles, pictures = [], [], [], []
    commands = list(ET.fromstring(f"<r>{xml}</r>").iter("EventCommand"))
    for i, command in enumerate(commands):
        code = int(command.findtext("code"))
        string = "".join(chr(ord(c) - 0xE000) if "\ue000" <= c < "\ue020" else c for c in command.findtext("string") or "")
        if code == 10110:
            lines = [string]
            for other in commands[i + 1:]:
                if other.findtext("code") != "20110":
                    break
                lines.append(other.findtext("string") or "")
            messages.append("\n".join(lines))
        elif code == 10140:
            messages.append("\n".join(string.split("/")))
        elif code == 10610:
            names.append(string)
        elif code == 10620:
            titles.append(string)
        elif code == 3007:
            pictures.append(string.split("\x01")[1].replace("\r\n", "\n"))
    return messages, names, titles, pictures


def command_entries(translator, xml):
    rng = translator.rng
    messages, names, titles, pictures = command_texts(xml)
    result = []
    for message in messages:
        message = message[:-1] if message.endswith("\n") else message
        if message and rng.percent(85):
            result.append(("", message, translator.box(message)))
    for context, texts in (("actors.name", names), ("actors.title", titles), ("strpic", pictures)):
        for text in texts:
            if text and rng.percent(75):
                result.append((context, text, translator.box(text) if context == "strpic" else translator.text(text)))
    return result


def database_entries(translator, database):
    rng = translator.rng
    # Names of files are strings of the database too; translating one mostly ends on a white screen
    files = {"chara0", "chip0", "chip1", "sys0", "sys1", "sys2b", "back1", "back2", "face0", "title", "Frame", "frame", "(OFF)",
             *(f"{stem}{i}" for stem in ("mon", "battle", "pic", "snd", "mus") for i in range(6))}
    result = []
    for table in ET.fromstring(database.split("?>", 1)[1]).find("Database"):
        items = [item for item in table if item.get("id")]
        rows = [(int(item.get("id")), item) for item in items] if items else [(None, table[0] if len(table) == 1 else table)]
        for number, row in rows:
            for field in row:
                text = (field.text or "").strip("\n")
                if len(field) or not text or text in ("T", "F") or all(c in "-0123456789 TF" for c in text):
                    continue
                if not rng.percent(55) or text in files and not rng.percent(2):
                    continue
                context = rng.weighted([(5, f"{table.tag}.{field.tag}"), (3, f"{table.tag}.{number}.{field.tag}" if number else f"{table.tag}.{field.tag}"),
                                        (1, ""), (1, f"{table.tag}.{(number or 1) + 1}.{field.tag}")])
                result.append((context, text, translator.text(text)))
    return result


def meta_ini(rng, folder):
    _, code, keys = LANGUAGES[folder]
    if keys is None:
        return None
    keys = {**keys}
    if code:
        keys["Code"] = code
    for name in ("Description", "GameTitle", "Term", "Name"):
        if name in keys and rng.percent(8):
            del keys[name]
    text = "[Language]\n" + "".join(f"{spelled(rng, key)}={value}\n" for key, value in keys.items())
    if rng.percent(8):
        text = rng.pick(["", "; nothing\n", "[Other]\nName=x\n", "garbage\n" + text, text.replace("=", " = ")])
    return (text.replace("\n", "\r\n") if rng.percent(30) else text).encode()


def translation_script(game, maps, battles):
    """A round through everything that has text"""
    rng = game.rng
    script = Events()

    def line():
        return rng.weighted([(3, game.words(1, 4)), (1, game.words(1, 3) + " \\n[1] \\v[1]"), (1, 'say "a\\b" now'), (1, "\\c[2]" + game.words())])

    script.variable(1, rng.between(0, 99))
    for step in range(30):
        what = rng.weighted([(8, "message"), (3, "choice"), (2, "hero"), (2, "picture"), (2, "common"), (1, "shop"), (1, "menu"), (1, "battle"),
                             (2, "teleport" if maps > 1 else "message"), (1, "image"), (1, "music"), (1, "name"), (1, "number")])
        script.variable(2, step)
        if what == "battle" and not battles:
            what = "menu"
        if what == "message":
            script.message([line() for _ in range(rng.between(1, 4))])
        elif what == "choice":
            if rng.percent(40):
                script.message([line()])
            script.choice([game.words(1, 2).replace("/", "") or "x" for _ in range(rng.between(2, 4))])
        elif what == "hero":
            actor = rng.between(1, 3)
            name = game.words(1, 1)
            script.add(10610, actor, string=name)
            script.add(10620, actor, string=game.words(1, 2))
            script.add(12010, 5, actor, 1, 0, 0, 0, string=name)
            script.block(lambda: script.message([f"\\n[{actor}] {game.words()}"]))
            script.add(22011)
        elif what == "picture":
            text = "\r\n".join(game.words(1, 3) for _ in range(rng.between(1, 3)))
            script.string_picture(rng.between(2, 5), text, rng.between(60, 260), rng.between(40, 200), size=rng.pick([12, 12, 16]))
            script.wait(3)
        elif what == "common":
            script.add(12330, 0, rng.between(4, 6), 0)
        elif what == "shop":
            script.add(10720, 0, rng.below(3), 0, 0, *[rng.between(1, battle.ITEMS) for _ in range(rng.between(1, 4))])
        elif what == "menu":
            script.add(11950)
        elif what == "battle":
            script.add(10710, 0, rng.between(1, battle.TROOPS), 0, 1, 1, 0, 0, 0, 1, 0, string="back1")
        elif what == "teleport":
            script.add(10810, rng.between(1, maps), rng.between(3, 15), rng.between(3, 11))
        elif what == "image":
            script.picture(1, rng.pick(["pic0", "pic1", "sheet"]), rng.between(40, 280), rng.between(40, 200))
            script.wait(3)
        elif what == "music":
            script.music(rng.pick(["mus0", "mus1"]), 0, 80)
            script.sound("snd0")
        elif what == "name":
            script.add(10740, rng.between(1, 3), rng.below(2), rng.below(2))
        else:
            script.add(10150, 3, 4)
    return script


def make_translations(root, number, fonts, lcf2xml, testgames):
    theme = THEMES["translations"][number % 9]
    if theme == "testgame":
        return testgame_translation(root, number, testgames, lcf2xml)
    game = Game("translations", number)
    rng = game.rng
    game.ini["Patch"] = {"Maniac": 1, "EasyRPG": 1}
    order = ["de", "Ja", "ko", "zh", "ru", "pl", "ar", "TW", "builtin", "emoji", "bare", "empty"]
    patch_order = [order[(number + i) % len(order)] for i in range(len(order))]
    chosen = sorted(patch_order[:rng.weighted([(4, rng.between(2, 4)), (2, 1), (2, rng.between(9, 12))])], key=str.lower)
    if theme == "events":
        game.ini["Patch"]["Maniac"] = 1
    map_count = 3
    scripts = []
    for i in range(map_count):
        # The original crashes when the language changes during a battle (a battle animation keeps a pointer
        # into the database that was read again), so the games that change it at any time have no battles
        scripts.append(translation_script(game, map_count, theme not in ("settings", "switch")))
    if theme in ("events", "switch", "save"):
        # The language menu comes up again and again between the other things
        for script in scripts:
            step = rng.between(4, 7)
            for at in range(len(script.out) - 1, 0, -1):
                top = "<indent>0</indent>" in script.out[at]
                if at % step == 0 and top and not any(f"<code>{c}</code>" in script.out[at] for c in (20110, 20140, 20141, 22011, 10)):
                    extra = Events()
                    if theme != "save" or rng.percent(60):
                        extra.add(11910, 207, 0, 0, 0, 0)
                    else:
                        if rng.percent(65):
                            extra.add(3002, 0, 1, 0, 0)
                        else:
                            extra.load_if_chosen()
                    script.out[at:at] = extra.out
    for i, name in ((4, "four"), (5, "five"), (6, "six")):
        common = Events()
        common.message([game.words(1, 4), game.words(1, 3)])
        if rng.percent(50):
            common.choice([game.words(1, 1), "no"])
        game.common_events[i] = (5, 0, common)
    if rng.percent(40):
        parallel = Events()
        parallel.string_picture(8, game.words(2, 4), 160, 20)
        parallel.wait(17)
        game.common_events[1] = (4, 0, parallel)
    map_texts = [map_xml([(1, 0, 0, [page(1, script.xml(), 3)]), *npcs(game)]) for script in scripts]
    names = [f"{game.word()} {i}" for i in range(1, map_count + 1)]
    database = patch.database_xml(game)

    # Files of the languages
    languages = root / ("Language" if rng.percent(80) else rng.pick(["language", "LANGUAGE"]))
    folders = [*chosen]
    if rng.percent(45):
        folders.append("default")
    broken = None
    if theme == "errors":
        broken = rng.pick(chosen)
    for folder in folders:
        target = languages / folder
        target.mkdir(parents=True, exist_ok=True)
        if folder == "default":
            keys = {"Name": "Original", "Description": "As made", "Term": "Speech"}
            text = "[Language]\n" + "".join(f"{k}={v}\n" for k, v in keys.items() if rng.percent(80))
            if rng.percent(85):
                (target / "meta.ini").write_text(text)
            continue
        translator = Translator(game, folder)
        r = translator.rng
        meta = meta_ini(r, folder)
        if meta is not None:
            (target / spelled(r, "meta.ini")).write_bytes(meta)
        if folder == "empty" and r.percent(50):
            continue
        common = "".join(game.common_events[i][2].xml() for i in game.common_events)
        troops = ET.fromstring(database.split("?>", 1)[1]).find("Database/troops")
        battle_commands = "".join(ET.tostring(c, encoding="unicode") for c in troops.iter("EventCommand"))
        files = {
            "RPG_RT.ldb.po": database_entries(translator, database),
            "RPG_RT.ldb.common.po": command_entries(translator, common),
            "RPG_RT.ldb.battle.po": command_entries(translator, battle_commands),
            "RPG_RT.lmt.po": [("", name, translator.text(name)) for name in names if r.percent(80)],
            **{f"Map{i:04}.po": command_entries(translator, script.xml()) for i, script in enumerate(scripts, 1)},
        }
        for name, entries in files.items():
            if r.percent(88):
                (target / spelled(r, name)).write_bytes(po_file(r, entries, header=r.percent(94)))
        if folder == broken:
            name = r.pick(list(files))
            for old in target.glob("*"):
                if old.name.lower() == name.lower():
                    old.unlink()
            (target / name).write_bytes(('msgid ""\nmsgstr ""\n\n' + BROKEN[number // 9 % len(BROKEN)]).encode())
        # Pictures, music and fonts of the language replace those of the game
        if r.percent(60):
            (target / "Picture").mkdir(exist_ok=True)
            for name in ("pic0", "sheet"):
                if r.percent(60):
                    (target / "Picture" / f"{name}.png").write_bytes(draw.image("picture", 96, 72, r.below(3), r.pick(["png8", "png24"]))[1])
        if r.percent(25):
            (target / "System").mkdir(exist_ok=True)
            (target / "System" / "sys0.png").write_bytes(system_png(2 + r.below(2)))
        if r.percent(20):
            (target / "ChipSet").mkdir(exist_ok=True)
            (target / "ChipSet" / "chip1.png").write_bytes(draw.image("chipset", 480, 256, r.below(3), "png8")[1])
        if r.percent(25):
            (target / "Music").mkdir(exist_ok=True)
            (target / "Music" / "mus0.wav").write_bytes(battle.SOUNDS["Sound/snd0"])
        if r.percent(30):
            fonts.put(target, "Font/Font", r.pick(["sans", "gulim", "vl", "zenhei", "emoji", "bdf", "fnt2", "garbage"]))
        if r.percent(20):
            fonts.put(target, "Font/Font2", r.pick(["serif", "nanum", "jvga", "loma"]))
    if rng.percent(10):
        fonts.put(root, "Font/Font", rng.pick(["serif", "bdf"]))
    write_game(root, game, map_texts, names, lcf2xml, database)

    # What the player does
    folders = sorted((f for f in folders if f != "default"), key=str.lower)
    if (languages / "default").is_dir() and not (languages / "default" / "meta.ini").exists():
        folders = sorted([*folders, "default"], key=str.lower)
    entries = len(folders) + 1
    # In a game with a broken file the language with it has to be chosen
    target = folders.index(broken) + 1 if broken else 1 + rng.below(len(folders))
    last = 1400
    args = ["--new-game"]
    before = []
    presses = random_presses(rng, 14, last)

    def choose(frame, index, button="DECISION"):
        steps = [*(["DOWN"] * index if index <= entries // 2 else ["UP"] * (entries - index)), button]
        for i, step in enumerate(steps):
            presses[frame + 6 * i] = [step]
        return frame + 6 * len(steps)

    def at_start(index):
        nonlocal before
        steps = [*(["DOWN"] * index), "DECISION"]
        before = [(70 + 8 * i, step) for i, step in enumerate(steps)]

    if theme in ("start", "errors"):
        at_start(target)
    elif theme == "title":
        args = []
        presses = {f: b for f, b in presses.items() if f > 420}
        # Language menu at the start (original language), then the title: New, Continue, Language, Exit
        before = [(70, "DECISION"), (110, "DOWN"), (118, "DOWN"), (126, "DECISION")]
        before += [(160 + 6 * i, "DOWN") for i in range(target)] + [(160 + 6 * target, "DECISION")]
        at = 180 + 6 * target
        second = rng.below(entries)
        before += [(at + 40, "DECISION")]  # the cursor is still on "Language"
        before += [(at + 70 + 6 * i, "DOWN") for i in range(second)] + [(at + 70 + 6 * second, "DECISION")]
        at += 70 + 6 * second
        before += [(at + 40, "UP"), (at + 48, "UP"), (at + 56, "DECISION")]  # new game
        presses = {f: b for f, b in random_presses(rng, 20, last).items()}
    elif theme == "settings":
        at_start(rng.below(entries))
        frame = 60
        for _ in range(3):
            presses = {f: b for f, b in presses.items() if not frame - 10 <= f < frame + 220}
            # F1: Video, Audio, Input, Language
            for i, button in enumerate(["SETTINGS_MENU", "DOWN", "DOWN", "DOWN", "DECISION"]):
                presses[frame + 8 * i] = [button]
            end = choose(frame + 60, rng.below(entries))
            for i, button in enumerate(["CANCEL", "CANCEL"]):
                presses[end + 20 + 10 * i] = [button]
            frame += rng.between(300, 420)
    elif theme == "option":
        args += ["--language", rng.weighted([(12, chosen[number // 9 % len(chosen)]), (1, "default"), (1, "nothing")])]
        if args[-1] == "default":
            at_start(target)
    else:  # events, switch, save: the script opens the language menu
        at_start(rng.below(entries))
        extra = [(8, ["DOWN", "DOWN", "DECISION"]), (6, ["UP", "DECISION"]), (8, ["DOWN", "DECISION"]), (3, ["CANCEL"])]
        presses = random_presses(rng, 14, last, extra)
        if theme == "switch":
            frame = 100
            while frame < last - 200:
                presses = {f: b for f, b in presses.items() if not frame - 10 <= f < frame + 160}
                for i, button in enumerate(["SETTINGS_MENU", "DOWN", "DOWN", "DOWN", "DECISION"]):
                    presses[frame + 8 * i] = [button]
                end = choose(frame + 60, rng.below(entries))
                presses[end + 16] = ["CANCEL"]
                presses[end + 28] = ["CANCEL"]
                frame += rng.between(230, 360)
    return case(game, rng, log_of(presses, last, before), args, last + 700)


def testgame_translation(root, number, testgames, lcf2xml):
    """TestGame-2000 has a French translation, TestGame-EasyRPG one of its tenth map and of a chipset.
    A copy of the game gets an event that calls the events of one map, one after the other."""
    rng = Random("extra", "translations", number)
    turn = number // 9
    which = "EasyRPG" if turn % 4 == 3 else "2000"
    testgame = testgames / f"TestGame-{which}"
    map_id = 10 if which == "EasyRPG" else 1 + (turn * 7 + 1) % 30
    ids = event_ids(testgame, map_id)
    script = Events()
    script.wait(10)
    start = turn * 3 % max(1, len(ids))
    for event in (ids[start:] + ids[:start])[:14]:
        script.add(12330, 1, event, 1)
    injected(root, testgame, map_id, script, lcf2xml)
    args = ["--new-game", "--start-map-id", str(map_id)]
    before = [(70, "DOWN"), (80, "DECISION")]
    last = 1500
    presses = random_presses(rng, 30, last)
    if turn % 3 == 1:
        args += ["--language", "fr" if which == "2000" else "test"]
        before = []
    elif turn % 3 == 2:
        before = [(70, "DECISION")]  # the original language, changed in the settings while the events run
        presses = {f: b for f, b in presses.items() if not 150 <= f < 330}
        for i, button in enumerate(["SETTINGS_MENU", "DOWN", "DOWN", "DOWN", "DECISION"]):
            presses[160 + 10 * i] = [button]
        for i, button in enumerate(["DOWN", "DECISION", "CANCEL", "CANCEL"]):
            presses[260 + 16 * i] = [button]
    result = case(root.name, rng, log_of(presses, last, before), args, last + 700)
    result["encoding"] = "1252"
    return result


# ---------------------------------------------------------------- the debug menu

ENTRIES = ["save", "load", "switches", "variables", "gold", "items", "battle", "map", "heal", "level", "speed", "common", "mapevent",
           "battleevent", "strings", "pictures", "interpreter", "menu"]


class Keys:
    """What the player presses, one button after the other, and where the cursor of the debug menu is"""

    def __init__(self, rng, first=12):
        self.rng, self.frame, self.presses = rng, first, {}
        self.cursor = 0  # entry of the main menu

    def press(self, *buttons, pause=4):
        for button in buttons:
            self.presses[self.frame] = [button]
            self.frame += pause

    def wait(self, frames):
        self.frame += frames

    def wander(self, pages=30):
        """Moves in a list: pages and rows"""
        rng = self.rng
        for _ in range(rng.weighted([(5, 0), (3, 1), (2, 2), (1, 4)])):
            self.press(rng.weighted([(pages, "RIGHT"), (pages // 2, "LEFT"), (40, "DOWN"), (15, "UP")]))

    def rows(self, most=4):
        for _ in range(self.rng.below(most)):
            self.press("DOWN")

    def number(self, digits=3):
        """The window for numbers"""
        rng = self.rng
        for _ in range(rng.between(0, 2 * digits)):
            self.press(rng.weighted([(3, "UP"), (2, "DOWN"), (2, "LEFT"), (1, "RIGHT")]))

    def go(self, entry):
        """From the main menu to an entry, and chooses it"""
        target = ENTRIES.index(entry)
        if target // 10 != self.cursor // 10:
            self.press(self.rng.pick(["RIGHT", "LEFT"]))
        step = (target % 10 - self.cursor % 10) % 10
        if step > 5:
            self.press(*["UP"] * (10 - step))
        else:
            self.press(*["DOWN"] * step)
        self.cursor = target
        self.press("DECISION", pause=6)


def debug_action(keys, entry, battle_running=False, safe=False):
    """In the main menu of the debug scene. Returns True when the menu is still open after it.
    safe: a game of which nothing is known, take no risks with the party"""
    rng = keys.rng
    keys.go(entry)
    if entry == "switches":
        keys.wander()
        keys.press("DECISION")
        keys.wander()
        keys.press("DECISION")
        for _ in range(rng.between(1, 4)):
            keys.rows()
            keys.press("DECISION")
        keys.press("CANCEL", "CANCEL", "CANCEL")
    elif entry == "variables":
        keys.wander()
        keys.press("DECISION")
        keys.wander()
        keys.press("DECISION")
        for _ in range(rng.between(1, 3)):
            keys.rows()
            keys.press("DECISION", pause=6)
            keys.number(6)
            keys.press("DECISION", pause=6)
        keys.press("CANCEL", "CANCEL", "CANCEL")
    elif entry in ("gold", "speed"):
        keys.number(6 if entry == "gold" else 1)
        keys.press(rng.weighted([(5, "DECISION"), (1, "CANCEL")]), pause=6)
    elif entry == "items":
        keys.wander()
        keys.press("DECISION")
        keys.wander()
        keys.press("DECISION")
        for _ in range(rng.between(1, 3)):
            keys.rows()
            keys.press("DECISION", pause=6)
            keys.number(2)
            keys.press("DECISION", pause=6)
        keys.press("CANCEL", "CANCEL", "CANCEL")
    elif entry == "battle":
        if battle_running:
            keys.press("CANCEL")  # it was not open: only the buzzer
            return True
        keys.press("DECISION")
        keys.wander(3)
        keys.press("DECISION", pause=10)
        return False
    elif entry == "map":
        if battle_running:
            keys.press("CANCEL")
            return True
        keys.press("DECISION")
        keys.rows(3)
        keys.press("DECISION", pause=6)
        keys.number(2)
        keys.press("DECISION", pause=6)
        keys.number(1)
        keys.press("DECISION", pause=10)
        return False
    elif entry == "heal":
        keys.rows(3)
        keys.press("DECISION")
        keys.press("CANCEL")
    elif entry == "level":
        keys.rows(1 if safe else 3)
        keys.press("DECISION", pause=6)
        keys.number(2)
        keys.press("DECISION", pause=6)
        keys.press("CANCEL")
    elif entry == "common":
        keys.press("DECISION")
        keys.rows(6)
        keys.press("DECISION", pause=10)
        return False
    elif entry == "mapevent":
        if battle_running:
            keys.press("DECISION")
            keys.press("DECISION")
            keys.rows(4)
            keys.press("DECISION", pause=6)
            keys.press("DECISION", pause=10)
            return False
        keys.press("DECISION")
        keys.press("DECISION")
        keys.rows(4)
        keys.press("DECISION", pause=6)
        keys.number(1)
        keys.press("DECISION", pause=10)
        return False
    elif entry == "battleevent":
        if not battle_running:
            keys.press("CANCEL")
            return True
        keys.number(1)
        keys.press("DECISION", pause=10)
        return False
    elif entry == "strings":
        keys.press("SHIFT", "DOWN")
        keys.wander()
        if rng.percent(50):
            keys.press("SHIFT")
        keys.press("DECISION")
        keys.rows(3)
        keys.press("DECISION", pause=8)
        keys.press(*[rng.pick(["DOWN", "UP", "RIGHT", "DECISION"]) for _ in range(rng.below(8))])
        keys.press("CANCEL", "CANCEL", "CANCEL")
    elif entry == "pictures":
        keys.press("DECISION")
        keys.wander(10)
        keys.press("DECISION")
        keys.rows(5)
        keys.press("DECISION", pause=12)
        keys.press("CANCEL", "CANCEL", "CANCEL")
    elif entry == "interpreter":
        keys.rows(4)
        keys.press("DECISION", pause=8)
        keys.press(*[rng.pick(["DOWN", "UP", "RIGHT", "LEFT"]) for _ in range(rng.below(10))])
        keys.press("DECISION", pause=8)
        keys.press("CANCEL", "CANCEL", "CANCEL")
    elif entry == "save":
        keys.wait(10)
        keys.rows(3)
        keys.press("DECISION", pause=40)
        return False
    elif entry == "load":
        if battle_running:
            keys.press("CANCEL", pause=20)
            return True
        keys.wait(10)
        keys.press("DECISION", pause=60)
        return False
    elif entry == "menu":
        if battle_running:
            keys.press("CANCEL")
            return True
        keys.wait(20)
        keys.press(*[rng.pick(["DOWN", "UP"]) for _ in range(rng.below(6))])
        keys.press("CANCEL", pause=20)
        keys.press("CANCEL", pause=20)  # the debug menu, then the map
        return False
    return True


def debug_session(keys, entries, battle_running=False, safe=False):
    """Opens the debug menu, does so much, closes it"""
    keys.press("DEBUG_MENU", pause=12)
    for entry in entries:
        if not debug_action(keys, entry, battle_running, safe):
            return
    if keys.rng.percent(30):
        keys.press("RIGHT", "RIGHT")
    keys.press("CANCEL", pause=14)


def debug_keys(rng, number, made):
    """Every entry on the map, then a battle and every entry there, then random keys"""
    keys = Keys(rng, 40)
    on_map = [e for e in ENTRIES if e not in ("battleevent",)]
    # Each game begins at another entry, so that all are reached even when a walk goes wrong
    start = number % len(on_map)
    order = on_map[start:] + on_map[:start]
    if rng.percent(50):
        battle.shuffle(rng, order)
    closing = ["save", "battle", "map", "common", "mapevent", "menu", "load"]
    session = []
    battles = number % 3 == 0
    if battles:
        # The battle first: what is left of the walk can go wrong
        debug_session(keys, ["battle"])
        battle_part(keys, made)
    for entry in order:
        if entry == "battle" and not battles or entry == "battle":
            continue
        session.append(entry)
        if entry in closing or len(session) >= rng.between(2, 5):
            debug_session(keys, session, safe=not made)
            keys.wait(30)
            if entry in ("common", "mapevent"):
                for _ in range(rng.between(2, 6)):
                    keys.press("DECISION", pause=12)
            session = []
    if session:
        debug_session(keys, session, safe=not made)
    if not battles:
        keys.wait(20)
        debug_session(keys, ["battle"])
        battle_part(keys, made)
    # Anything
    end = keys.frame + 500
    while keys.frame < end:
        keys.press(rng.weighted([(8, "DECISION"), (5, "CANCEL"), (6, "DOWN"), (3, "UP"), (3, "LEFT"), (3, "RIGHT"), (4, "DEBUG_MENU"),
                                 (2, "SHIFT"), (1, "N1"), (1, "DEBUG_SAVE"), (1, "DEBUG_THROUGH"), (1, "DEBUG_ABORT_EVENT"),
                                 (1, "DEBUG_MESSAGE_FAST_FORWARD")]), pause=rng.between(3, 12))
    return keys


def battle_part(keys, made):
    rng = keys.rng
    keys.wait(110)
    keys.press("DECISION", "DECISION", pause=20)
    inside = [e for e in ENTRIES if e not in ("battle", "map", "menu", "load")]
    battle.shuffle(rng, inside)
    # Those that close the menu get a session of their own
    session = []
    for entry in inside + [rng.pick(["battle", "map", "menu"]), "load"]:
        session.append(entry)
        if entry in ("save", "common", "mapevent", "battleevent") or len(session) >= 4:
            if "save" in session:
                session.remove("save")  # it is switched off in battles and only buzzes
                session.insert(0, "switches")
            debug_session(keys, session, True, safe=not made)
            for _ in range(rng.between(1, 4)):
                keys.press("DECISION", pause=15)
            session = []
    if session:
        debug_session(keys, session, True, safe=not made)


def battle_part_test(keys):
    """In a battle test, where test play is on: the entries that work in a battle"""
    rng = keys.rng
    inside = [e for e in ENTRIES if e not in ("battle", "map", "menu", "load", "save", "mapevent", "common")]
    battle.shuffle(rng, inside)
    debug_session(keys, inside[:rng.between(2, 4)], True)
    for _ in range(rng.between(1, 3)):
        keys.press("DECISION", pause=15)
    debug_session(keys, [rng.pick(["common", "battleevent", "save"])], True)
    for _ in range(rng.between(2, 5)):
        keys.press("DECISION", pause=15)


def debug_content(game):
    """A game where every view of the debug menu has something to show"""
    rng = game.rng
    maniac = bool(game.ini.get("Patch", {}).get("Maniac"))
    setup = Events()
    if maniac:
        test_play(setup)
    for i in range(1, 12):
        setup.variable(i, rng.between(-5000, 999999))
        if rng.percent(50):
            setup.switch(i)
    setup.switch(20)
    setup.variable(120, 7)
    setup.add(10320, 0, 0, 1, 0, 5)
    setup.add(10320, 0, 0, 2, 0, 3)
    setup.add(10310, 0, 0, 1234)
    for i in range(1, 7):
        setup.picture(i, rng.pick(["pic0", "pic1", "sheet", "picX"]), rng.below(320), rng.below(240), rng.below(60))
    setup.add(11110, 7, 0, 100, 100, 1, 50, 30, 0, 200, 50, 100, 30, 2, 5, string="pic2")
    if maniac:
        texts = ["short", "a much longer string that has to be wrapped somewhere in the view of strings " * 2, "line one\nline two\nline three\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17\n18",
                 '{"a":[1,2,{"b":"c"}],"d":null}', "[1,2,3]", game.words(3, 8), "tab\there and 100%", "x" * 90]
        for i, text in enumerate(texts, 1):
            setup.add(3020, 0, i, 0, 0, 0, 0, 0, 0, string=text)
        setup.string_picture(8, "text\r\npicture", 100, 60)
    setup.add(10210, 0, 30, 30, 0)
    main = Events()
    main.wait(30)
    main.variable(12, 1, 1)
    parallel = Events()
    parallel.variable(13, 1, 1)
    parallel.wait(rng.between(3, 20))
    parallel.add(12330, 0, 5, 0)
    events = [(1, 0, 0, [page(1, setup.xml(), 3), page(2, "", switch=30)]), (2, 1, 0, [page(1, parallel.xml(), 4, 30)]), *npcs(game)]
    events += [(number, 2 + number % 15, 1, [page(1, main.xml(), 4, 30, "chara0" if number % 2 else "")]) for number in range(6, 6 + rng.pick([2, 9, 14]))]
    for number in (1, 2, 3, 4, 5, 6):
        script = Events()
        if number == 1:
            script.variable(14, 1, 1)
            script.wait(8)
        elif number == 2:
            script.wait(200)
            script.add(11130, 9)
        else:
            script.variable(15, number)
            if number % 2:
                script.message([f"common {number} " + game.words()])
        game.common_events[number] = (4 if number < 3 else 5, 30 if number < 3 else 0, script)
    far = Events()
    far.message(["another map"])
    maps = [map_xml(events), map_xml([(1, 3, 3, [page(1, far.xml(), 0, 0, "chara0")])], 2)]
    return maps, ["first map", "second map"]


def make_debug(root, number, lcf2xml, testgames):
    theme = THEMES["debug"][number % 4]
    rng = Random("extra", "debug", number)
    if theme == "testgame":
        turn = number // 4
        which = TESTGAMES[turn % len(TESTGAMES)]
        testgame = testgames / f"TestGame-{which}"
        if turn % 8 >= 4:
            # A battle test is the other way into test play: the debug menu in battle
            keys = Keys(rng, 150)
            for _ in range(6):
                battle_part_test(keys)
            troop = 1 + rng.below(20)
            root.joinpath("uses.txt").write_text(f"TestGame-{which}\n")
            before = [(70, "DECISION")] if (testgame / "Language").is_dir() else []
            result = case(f"debug{number:04}-testgame", rng, log_of(keys.presses, keys.frame + 20, before), ["--battle-test", str(troop)],
                          keys.frame + 900, str(testgame))
        else:
            map_id = 1 + turn // 8 * 3 % 12
            script = Events()
            test_play(script)
            injected(root, testgame, map_id, script, lcf2xml, maniac=True)
            keys = debug_keys(rng, turn, False)
            before = [(70, "DECISION")] if (testgame / "Language").is_dir() else []  # the language menu
            result = case(root.name, rng, log_of(keys.presses, keys.frame + 20, before),
                          ["--new-game", "--start-map-id", str(map_id)], keys.frame + 1500)
        result["encoding"] = "1252"
        return result
    flavour = ["2000", "2003", "Maniac", "EasyRPG"][(number // 4 + number % 4) % 4]
    version = {"2000": "2000", "2003": "2003"}.get(flavour, "2003e")
    game = Game("debug", number, version=version)
    # Test play comes from a command of the Maniac Patch, so that patch is always on
    game.ini["Patch"] = {"Maniac": 1, "EasyRPG": 1} if flavour == "EasyRPG" else {"Maniac": 1}
    maps, names = debug_content(game)
    write_game(root, game, maps, names, lcf2xml)
    keys = debug_keys(rng, number, True)
    return case(game, rng, log_of(keys.presses, keys.frame + 20), ["--new-game"], keys.frame + 1500)


# ---------------------------------------------------------------- music


def wave(rng, length, signed_bits=8):
    """Samples of one of a few shapes, -1 to 1"""
    shape = rng.below(4)
    period = rng.pick([16, 32, 64, 100])
    result = []
    for i in range(length):
        t = (i % period) / period
        if shape == 0:
            v = math.sin(2 * math.pi * t)
        elif shape == 1:
            v = 1.0 if t < 0.5 else -1.0
        elif shape == 2:
            v = 2 * t - 1
        else:
            v = ((i * 7919 + 13) % 255 - 127) / 127
        result.append(v * 0.7)
    return result


def pcm(values, bits=8, signed=True):
    top = (1 << (bits - 1)) - 1
    numbers = [round(v * top) + (0 if signed else top + 1) for v in values]
    return struct.pack(f"<{len(numbers)}{('b' if signed else 'B') if bits == 8 else ('h' if signed else 'H')}", *numbers)


def cells(rng, rows, channels, instruments, effects, density=30):
    """(row, channel, note 0..95 or None, instrument or None, volume or None, effect, parameter)"""
    for row in range(rows):
        for channel in range(channels):
            if rng.percent(density) or row == 0:
                note = rng.between(36, 72) if rng.percent(85) else None
                effect, parameter = (0, 0)
                if rng.percent(35):
                    effect, parameter = rng.pick(effects)(rng)
                yield row, channel, note, (1 + rng.below(instruments)) if note is not None and rng.percent(90) else None, \
                    rng.below(65) if rng.percent(20) else None, effect, parameter


def byte_effect(number, low=0, high=255):
    return lambda rng: (number, rng.between(low, high))


# Effects that keep a module within its patterns: no jumps back, which would make it loop in odd ways
MOD_EFFECTS = [byte_effect(0), byte_effect(1, 0, 16), byte_effect(2, 0, 16), byte_effect(3, 0, 32), byte_effect(4), byte_effect(5),
               byte_effect(6), byte_effect(7), byte_effect(8), byte_effect(9, 0, 8), byte_effect(10), byte_effect(12, 0, 64),
               lambda rng: (14, rng.pick([0x10, 0x20, 0x40, 0x70, 0x90, 0xA0, 0xB0, 0xC0, 0xD0, 0x30, 0x50]) | rng.below(8)),
               byte_effect(15, 2, 8), byte_effect(15, 90, 200)]


def mod(rng):
    orders = rng.between(1, 4)
    patterns = rng.between(1, 3)
    samples = rng.between(1, 4)
    out = b"made".ljust(20, b"\0")
    bodies = []
    for i in range(31):
        if i < samples:
            words = rng.pick([32, 64, 500, 1500])
            loop = rng.percent(60)
            bodies.append(pcm(wave(rng, words * 2)))
            out += struct.pack(">22sHBBHH", b"sample", words, rng.below(16), rng.between(30, 64), 0, words if loop else 1)
        else:
            out += struct.pack(">22sHBBHH", b"", 0, 0, 0, 0, 1)
    out += struct.pack(">BB", orders, 127) + bytes(rng.below(patterns) if i < orders else 0 for i in range(128))
    out = out[:950] + struct.pack(">BB", orders, 127) + bytes([rng.below(patterns) for _ in range(orders)]).ljust(128, b"\0") + b"M.K."
    used = max(out[952:952 + 128]) + 1
    periods = [int(428 * 2 ** ((48 - n) / 12)) for n in range(96)]
    for _ in range(used):
        data = bytearray(64 * 16)
        for row, channel, note, instrument, _, effect, parameter in cells(rng, 64, 4, samples, MOD_EFFECTS):
            period = 0 if note is None else max(113, min(856, periods[note]))
            instrument = instrument or 0
            struct.pack_into(">BBBB", data, row * 16 + channel * 4, (instrument & 0xF0) | period >> 8, period & 255,
                             (instrument & 15) << 4 | effect, parameter)
        out += bytes(data)
    return out + b"".join(bodies)


XM_EFFECTS = MOD_EFFECTS[:-2] + [byte_effect(15, 2, 8), byte_effect(16, 0, 64), byte_effect(17), byte_effect(21, 0, 30), byte_effect(25),
                                 byte_effect(27), byte_effect(29), byte_effect(33, 0x10, 0x2F)]


def xm(rng):
    channels = rng.pick([2, 4, 6, 8])
    patterns = rng.between(1, 3)
    orders = [rng.below(patterns) for _ in range(rng.between(1, 4))]
    instruments = rng.between(1, 3)
    out = b"Extended Module: " + b"made".ljust(20, b" ") + b"\x1a" + b"FastTracker v2.00".ljust(20, b" ") + struct.pack("<H", 0x104)
    out += struct.pack("<IHHHHHHHH", 276, len(orders), rng.below(len(orders)), channels, patterns, instruments, rng.below(2),
                       rng.between(3, 8), rng.between(90, 180)) + bytes(orders).ljust(256, b"\0")
    for _ in range(patterns):
        rows = rng.pick([16, 32, 64])
        grid = {(row, channel): (note, instrument, volume, effect, parameter)
                for row, channel, note, instrument, volume, effect, parameter in cells(rng, rows, channels, instruments, XM_EFFECTS)}
        data = b""
        for row in range(rows):
            for channel in range(channels):
                if (row, channel) not in grid:
                    data += b"\x80"
                    continue
                note, instrument, volume, effect, parameter = grid[row, channel]
                key = 0 if note is None else note - 11
                if rng.percent(4):
                    key = 97
                column = 0 if volume is None else rng.weighted([(5, 0x10 + volume), (1, rng.between(0x60, 0xFF))])
                data += bytes((key, instrument or 0, column, effect, parameter))
        out += struct.pack("<IBHH", 9, 0, rows, len(data)) + data
    for _ in range(instruments):
        length = rng.pick([64, 256, 3000])
        sixteen = rng.percent(40)
        loop = rng.below(3)
        out += struct.pack("<I22sBH", 263, b"instrument", 0, 1)
        envelope = struct.pack("<12H", 0, 64, 8, 40, 30, 32, 80, 0, 0, 0, 0, 0) + bytes(24)
        out += struct.pack("<I96s", 40, bytes(96)) + envelope + envelope
        out += bytes((4, 4, 2, 1, 2, 2, 1, 2, rng.pick([0, 1, 3, 5, 7]), rng.pick([0, 0, 1, 3]), rng.below(4), rng.below(64),
                      rng.below(16), rng.below(32)))
        out += struct.pack("<H", rng.pick([0, 512, 2048])) + bytes(22)
        size = 2 if sixteen else 1
        out += struct.pack("<IIIBbBBbB22s", length * size, length // 4 * size, length // 2 * size if loop else 0, rng.between(40, 64),
                           rng.between(-128, 127), loop | (16 if sixteen else 0), rng.below(256), rng.between(-12, 12), 0, b"sample")
        numbers = [round(v * (32767 if sixteen else 127)) for v in wave(rng, length)]
        last, deltas = 0, []
        for n in numbers:
            bits = 16 if sixteen else 8
            d = (n - last + (1 << (bits - 1))) % (1 << bits) - (1 << (bits - 1))
            deltas.append(d)
            last = n
        out += struct.pack(f"<{len(deltas)}{'h' if sixteen else 'b'}", *deltas)
    return out


# S3M: A speed, C break, D volume slide, E F slides, G porta, H vibrato, I tremor, J arpeggio, O offset, Q retrigger, R tremolo,
# S special, T tempo, U fine vibrato, V global volume
S3M_EFFECTS = [byte_effect(1, 2, 8), byte_effect(3, 0, 0), byte_effect(4), byte_effect(5), byte_effect(6), byte_effect(7, 0, 32),
               byte_effect(8), byte_effect(9), byte_effect(10), byte_effect(15, 0, 4), byte_effect(17), byte_effect(18),
               lambda rng: (19, rng.pick([0x10, 0x20, 0x30, 0x40, 0x80, 0xC0, 0xD0]) | rng.below(8)),
               byte_effect(20, 90, 200), byte_effect(21), byte_effect(22, 20, 64), byte_effect(24, 0, 0x80)]


def s3m(rng):
    channels = rng.pick([2, 4, 8])
    instruments = rng.between(1, 3)
    patterns = rng.between(1, 3)
    orders = [rng.below(patterns) for _ in range(rng.between(1, 4))]
    orders += [255] * (len(orders) % 2 or 2)
    header_size = 0x60 + len(orders) + 2 * instruments + 2 * patterns + 32
    header_size = (header_size + 15) & ~15
    blocks, instrument_at, pattern_at = b"", [], []

    def place(data):
        nonlocal blocks
        at = header_size + len(blocks)
        blocks += data + bytes(-len(data) % 16)
        return at // 16

    for _ in range(instruments):
        length = rng.pick([64, 500, 3000])
        loop = rng.percent(50)
        sixteen = rng.percent(30)
        sample_at = place(pcm(wave(rng, length), 16 if sixteen else 8, False))
        head = struct.pack("<B12sBHIIIBBBBI12s28s4s", 1, b"sample", sample_at >> 16, sample_at & 0xFFFF, length, length // 3, length,
                           rng.between(40, 64), 0, 0, int(loop) | (4 if sixteen else 0), rng.pick([8363, 11025, 22050]), bytes(12), b"sample", b"SCRS")
        instrument_at.append(place(head))
    for _ in range(patterns):
        grid = {}
        for row, channel, note, instrument, volume, effect, parameter in cells(rng, 64, channels, instruments, S3M_EFFECTS):
            grid[row, channel] = (note, instrument, volume, effect, parameter)
        data = b""
        for row in range(64):
            for channel in range(channels):
                if (row, channel) not in grid:
                    continue
                note, instrument, volume, effect, parameter = grid[row, channel]
                what, body = channel, b""
                if note is not None:
                    what |= 32
                    body += bytes(((note // 12 - 0) << 4 | note % 12 if rng.percent(96) else 254, instrument or 0))
                if volume is not None:
                    what |= 64
                    body += bytes((volume,))
                if effect:
                    what |= 128
                    body += bytes((effect, parameter))
                if what != channel:
                    data += bytes((what,)) + body
            data += b"\0"
        pattern_at.append(place(struct.pack("<H", len(data) + 2) + data))
    out = struct.pack("<28sBB2xHHHHHH4sBBBBB11x", b"made", 0x1A, 16, len(orders), instruments, patterns, 0, 0x1320, 2, b"SCRM",
                      rng.between(32, 64), rng.between(3, 8), rng.between(90, 180), 0xB0, 0xFC)
    out = out[:0x40] + bytes([(i // 2 % 2) * 8 + i % 8 if i < channels else 255 for i in range(32)])
    out += bytes(orders) + struct.pack(f"<{instruments}H", *instrument_at) + struct.pack(f"<{patterns}H", *pattern_at)
    out += bytes(32 + rng.below(16) if i < channels else 0 for i in range(32))
    return out + bytes(header_size - len(out)) + blocks


IT_EFFECTS = S3M_EFFECTS + [byte_effect(13, 0, 64), byte_effect(14), byte_effect(16), byte_effect(23), byte_effect(26, 0, 0x7F)]


def it(rng):
    channels = rng.pick([2, 4, 8])
    samples = rng.between(1, 3)
    patterns = rng.between(1, 3)
    orders = [rng.below(patterns) for _ in range(rng.between(1, 4))] + [255]
    header_size = 0xC0 + len(orders) + 4 * samples + 4 * patterns
    blocks, sample_at, pattern_at = b"", [], []

    def place(data):
        nonlocal blocks
        at = header_size + len(blocks)
        blocks += data
        return at

    for _ in range(samples):
        length = rng.pick([64, 500, 3000])
        sixteen = rng.percent(40)
        loop = rng.below(3)
        body = place(pcm(wave(rng, length), 16 if sixteen else 8))
        flags = 1 | (2 if sixteen else 0) | (16 if loop else 0) | (64 if loop == 2 else 0)
        sample_at.append(place(struct.pack("<4s12sBBBB26sBBIIIIIIIBBBB", b"IMPS", b"sample", 0, rng.between(40, 64), flags, rng.between(40, 64),
                                           b"sample", 1, rng.weighted([(2, 0), (1, 128 + rng.between(0, 64))]), length, length // 4,
                                           length // 2 + 2, rng.pick([8363, 22050, 44100]), 0, 0, body, rng.below(64), rng.below(32),
                                           rng.below(64), rng.below(4))))
    for _ in range(patterns):
        rows = rng.pick([32, 64])
        grid = {}
        for row, channel, note, instrument, volume, effect, parameter in cells(rng, rows, channels, samples, IT_EFFECTS):
            grid[row, channel] = (note, instrument, volume, effect, parameter)
        data = b""
        for row in range(rows):
            for channel in range(channels):
                if (row, channel) not in grid:
                    continue
                note, instrument, volume, effect, parameter = grid[row, channel]
                mask, body = 0, b""
                if note is not None:
                    mask |= 1
                    body += bytes((note if rng.percent(95) else rng.pick([254, 255]),))
                if instrument:
                    mask |= 2
                    body += bytes((instrument,))
                if volume is not None:
                    mask |= 4
                    body += bytes((rng.weighted([(5, volume), (1, rng.between(65, 212))]),))
                if effect:
                    mask |= 8
                    body += bytes((effect, parameter))
                if mask:
                    data += bytes((channel + 1 | 128, mask)) + body
            data += b"\0"
        pattern_at.append(place(struct.pack("<HH4x", len(data), rows) + data))
    out = struct.pack("<4s26sHHHHHHHHHBBBBBBHII", b"IMPM", b"made", 0x1004, len(orders), 0, samples, patterns, 0x214, 0x214,
                      1 | rng.below(2) * 8, 0, 128, rng.between(32, 64), rng.between(3, 8), rng.between(90, 180), 128, 0, 0, 0, 0)
    out += bytes([rng.pick([0, 16, 32, 48, 64]) for _ in range(64)]) + bytes([64] * 64)
    out += bytes(orders) + struct.pack(f"<{samples}I", *sample_at) + struct.pack(f"<{patterns}I", *pattern_at)
    return out + blocks


MODULES = {"mod": mod, "xm": xm, "s3m": s3m, "it": it}


def gus_patch(rng):
    """A GUS patch file with a few samples that divide the keys between them"""
    count = rng.pick([1, 1, 2, 3])
    header = bytearray(239)
    header[:22] = b"GF1PATCH110\0ID#000002\0"
    header[198] = count
    edges = [0, *sorted(rng.between(100000, 900000) for _ in range(count - 1)), 12543850]
    body = b""
    for i in range(count):
        sixteen = rng.percent(30)
        unsigned = rng.percent(50)
        loop = rng.percent(65)
        length = rng.pick([200, 1000, 8000])
        values = wave(rng, length)
        data = pcm(values, 16 if sixteen else 8, not unsigned)
        size = 2 if sixteen else 1
        head = bytearray(96)
        head[7] = 0
        struct.pack_into("<III", head, 8, len(data), length // 4 * size, (length - 10) * size)
        struct.pack_into("<H", head, 20, rng.pick([44100, 22050, 11025]))
        struct.pack_into("<III", head, 22, edges[i], edges[i + 1], rng.pick([261625, 440000, 130812]))
        for stage in range(6):
            head[37 + stage] = rng.between(20, 63) if stage < 3 else rng.between(10, 63)
            head[43 + stage] = [255, 230, 200, 200, 100, 0][stage]
        # 16 bit, unsigned, loop, back and forth, sustain, envelope
        head[55] = int(sixteen) | unsigned * 2 | loop * 4 | (loop and rng.percent(20)) * 8 | 32 | rng.percent(60) * 64
        struct.pack_into("<HH", head, 56, 60, 1024)
        body += bytes(head) + data
    return bytes(header) + body


def midi_file(rng):
    division = rng.pick([96, 120, 480])
    events = bytearray()

    def delta(n):
        out = [n & 0x7F]
        while n > 127:
            n >>= 7
            out.append(0x80 | n & 0x7F)
        events.extend(reversed(out))

    def put(wait, *data):
        delta(wait)
        events.extend(data)

    tempo = rng.between(200000, 900000)
    put(0, 0xFF, 0x51, 3, *tempo.to_bytes(3, "big"))
    channels = [0, 1, 2, 9][: rng.between(1, 4)]
    for channel in channels:
        if channel != 9:
            put(0, 0xC0 | channel, rng.below(6))
        put(0, 0xB0 | channel, 7, rng.between(60, 127))
    if rng.percent(40):
        put(rng.below(division), 0xFF, 6, 9, *b"loopStart")
    for _ in range(rng.between(4, 40)):
        channel = rng.pick(channels)
        note = rng.between(35, 50) if channel == 9 else rng.between(36, 84)
        kind = rng.weighted([(8, "note"), (2, "control"), (1, "bend"), (1, "tempo"), (1, "program")])
        if kind == "note":
            put(rng.below(division // 2), 0x90 | channel, note, rng.between(30, 127))
            put(rng.between(division // 8, division), 0x80 | channel, note, 64)
        elif kind == "control":
            put(rng.below(division), 0xB0 | channel, rng.pick([1, 7, 10, 11, 64, 91, 93]), rng.below(128))
        elif kind == "bend":
            put(rng.below(division), 0xE0 | channel, rng.below(128), rng.below(128))
        elif kind == "tempo":
            put(rng.below(division), 0xFF, 0x51, 3, *rng.between(200000, 900000).to_bytes(3, "big"))
        else:
            put(rng.below(division), 0xC0 | channel, rng.below(8))
    put(rng.below(division * 2), 0xFF, 0x2F, 0)
    return b"MThd" + struct.pack(">IHHH", 6, 0, 1, division) + b"MTrk" + struct.pack(">I", len(events)) + bytes(events)


def wildmidi_files(rng):
    """wildmidi.cfg in the game folder and its patches; some programs and drums have none"""
    files = {f"patches/p{i}.pat": gus_patch(rng) for i in range(6)}
    lines = ["dir patches" if rng.percent(70) else "dir patches/", "bank 0"]

    def entry(number):
        name = f"p{rng.below(6)}" + rng.pick(["", ".pat"])
        options = " ".join(rng.pick(["amp=%d" % rng.between(20, 200), "note=%d" % rng.below(128), "env_time0=%d" % rng.between(1, 500),
                                     "keep=loop", "keep=env", "remove=sustain", "pan=%d" % rng.between(0, 6)])
                           for _ in range(rng.weighted([(6, 0), (2, 1), (1, 2)])))
        return f"{number} {name} {options}".rstrip()

    lines += [entry(i) for i in range(8) if rng.percent(85)]
    lines.append("drumset 0")
    lines += [entry(i) for i in range(35, 51) if rng.percent(75)]
    if rng.percent(10):
        lines.append(rng.pick(["reverb_room_width 20", "# comment", "guspat_editor_author_cant_read_so_fix_release_time_for_me", "auto_amp", "auto_amp_with_amp"]))
    files["wildmidi.cfg"] = (rng.pick(["\n", "\r\n"]).join(lines) + "\n").encode()
    return files


def make_music(root, number, lcf2xml):
    theme = THEMES["music"][number % 4]
    game = Game("music", number)
    rng = game.rng
    game.ini["Patch"] = {"Maniac": 1}
    kinds = list(MODULES)
    songs, sounds = [], []
    if theme in ("modules", "mixed", "settings"):
        for i in range(4 if theme == "modules" else 2):
            kind = kinds[(number // 4 + i) % 4]
            extension = kind if rng.percent(85) else rng.pick(["wav", "mid", "mod", "mp3"])  # what counts is what is in it
            game.files[f"Music/song{i}.{extension}"] = MODULES[kind](game.random(f"module {i}"))
            songs.append(f"song{i}")
        kind = kinds[number // 4 % 4]
        game.files[f"Sound/tune.{kind}"] = MODULES[kind](game.random("sound"))
        sounds.append("tune")
    if theme in ("midi", "mixed", "settings"):
        for i in range(4 if theme == "midi" else 2):
            game.files[f"Music/midi{i}.{rng.pick(['mid', 'mid', 'midi'])}"] = midi_file(game.random(f"midi {i}"))
            songs.append(f"midi{i}")
        if not (theme == "settings" and rng.percent(20)):
            game.files.update(wildmidi_files(game.random("patches")))
    if theme == "mixed":
        songs += ["mus0", "mus1"]
    script = Events()
    for step in range(60):
        script.variable(1, step)
        what = rng.weighted([(10, "play"), (3, "fade"), (2, "memorize"), (2, "recall"), (2, "sound"), (2, "once"), (1, "stop"), (1, "battle"),
                             (1, "system"), (1, "save"), (1, "menu")])
        if what == "play":
            song = rng.pick(songs)
            if rng.percent(25) and hasattr(script, "last"):
                song = script.last  # the same again with other values
            script.last = song
            script.music(song, rng.weighted([(5, 0), (2, rng.between(100, 2000)), (1, 10000)]), rng.weighted([(3, 100), (4, rng.between(0, 100))]),
                         rng.weighted([(4, 100), (3, rng.between(50, 200)), (1, rng.pick([10, 300]))]),
                         rng.weighted([(3, 50), (3, rng.between(0, 100))]))
        elif what == "fade":
            script.add(11520, rng.pick([0, 100, 500, 2000]))
        elif what == "memorize":
            script.add(11530)
        elif what == "recall":
            script.add(11540)
        elif what == "sound":
            script.sound(rng.pick(sounds + ["snd0", "snd1"]), rng.between(30, 100), rng.pick([50, 100, 150]), rng.between(0, 100))
        elif what == "once":
            # Waits for a while, then asks whether the music has been played once
            script.wait(rng.between(10, 40))
            script.add(12010, 9, 0, 0, 0, 0, 1)
            script.block(lambda: script.variable(2, step))
            script.add(22010)
            script.block(lambda: script.variable(3, step))
            script.add(22011)
        elif what == "stop":
            script.music(rng.pick(["(OFF)", "", "no such song"]) if rng.percent(60) else "(OFF)")
        elif what == "battle":
            script.add(10660, 0, 0, 100, 100, 50, string=rng.pick(songs))
            script.add(10710, 0, rng.between(1, battle.TROOPS), 0, 1, 1, 0, 0, 0, 1, 0, string="back1")
        elif what == "system":
            script.add(10660, rng.below(7), rng.pick([0, 500]), rng.between(50, 100), rng.between(50, 150), rng.between(0, 100), string=rng.pick(songs))
        elif what == "save":
            script.add(3002, 0, 1, 0, 0)
            script.wait(rng.below(20))
            if rng.percent(50):
                script.load_if_chosen()
        else:
            script.add(11950)
        script.wait(rng.weighted([(4, rng.between(1, 10)), (2, rng.between(10, 30)), (1, 0)]))
    write_game(root, game, [map_xml([(1, 0, 0, [page(1, script.xml(), 3)]), *npcs(game)])], ["map"], lcf2xml)
    last = 1100
    presses = random_presses(rng, 20, last)
    if theme == "settings":
        presses = {}
        frame = 40
        # The settings (F1), their pages of audio (with the WildMidi line) and the licenses
        while frame < last - 260:
            steps = ["SETTINGS_MENU", "DOWN", "DECISION"]
            steps += [rng.pick(["DOWN", "DOWN", "UP", "RIGHT", "LEFT", "DECISION"]) for _ in range(rng.between(4, 16))]
            steps += ["CANCEL", "CANCEL"]
            if rng.percent(40):
                steps += ["SETTINGS_MENU", "UP", "UP", "DECISION", *["DOWN"] * rng.between(3, 16), "DECISION", "DOWN", "DOWN", "CANCEL", "CANCEL", "CANCEL"]
            for button in steps:
                presses[frame] = [button]
                frame += rng.between(5, 9)
            frame += rng.between(30, 90)
    return case(game, rng, log_of({5: ["DECISION"], **presses}, last), ["--new-game"], last + 500)


# ---------------------------------------------------------------- program


def generator():
    sources = (__file__, battle.__file__, base.__file__, draw.__file__, scenarios.__file__, patch.__file__, sound_cases.__file__)
    return f"{zlib.crc32(b''.join(Path(source).read_bytes() for source in sources)):08x}"


def make_game(kind, number, games, lcf2xml, fonts, testgames):
    """Makes the game if it is not there and returns its case"""
    os.environ["LCF2XML_USED"] = lcf2xml
    theme = THEMES[kind][number % len(THEMES[kind])]
    root = Path(games) / f"{kind}{number:04}-{theme}"
    stamp = root.parent / (root.name + ".json")  # written last, beside the game: a game folder holds only the game
    version = f"{generator()} {fonts} {testgames}"
    if stamp.exists():
        kept = json.loads(stamp.read_text())
        if kept["generator"] == version:
            return kept["case"]
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    font_files = Fonts(Path(fonts)) if fonts else None
    if kind == "fonts":
        result = make_fonts(root, number, font_files, lcf2xml)
    elif kind == "translations":
        result = make_translations(root, number, font_files, lcf2xml, Path(testgames))
    elif kind == "debug":
        result = make_debug(root, number, lcf2xml, Path(testgames))
    else:
        result = make_music(root, number, lcf2xml)
    stamp.write_text(json.dumps({"generator": version, "case": result}))
    return result


def make(options, wanted):
    lcf2xml = options.lcf2xml or os.environ.get("LCF2XML")
    if not lcf2xml or not Path(lcf2xml).exists():
        raise SystemExit("where is lcf2xml? --lcf2xml PROGRAM tells it")
    kinds = {kind for kind, _ in wanted}
    fonts = str(fonts_dir(options).resolve()) if kinds & {"fonts", "translations"} else ""
    testgames = str(testgames_dir(options)) if kinds & {"translations", "debug"} else ""
    games = Path(options.games).resolve()
    games.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        jobs = [pool.submit(make_game, kind, number, str(games), os.path.abspath(lcf2xml), fonts, testgames) for kind, number in wanted]
        return [job.result() for job in jobs]


def numbers_of(options):
    return [(kind, number) for kind in ([options.kind] if options.kind else KINDS)
            for number in range(options.first, options.first + (options.count or COUNTS[kind]))]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "make"):
        sub = commands.add_parser(name)
        sub.add_argument("--count", type=int, help="so many games of every kind (default: the numbers of the reference)")
        sub.add_argument("--first", type=int, default=0, help="number of the first game")
        sub.add_argument("--kind", choices=KINDS)
        sub.add_argument("--lcf2xml")
        sub.add_argument("--fonts", help="folder with the font files")
        sub.add_argument("--testgames", help="folder with TestGame-2000 and the others")
        sub.add_argument("--games", required=name == "make", help="folder of the games")
        if name == "run":
            sub.add_argument("--engine", required=True)
            sub.add_argument("--out", required=True)
            scenarios.run_options(sub)
        else:
            sub.add_argument("--jobs", type=int, default=4)
    sub = commands.add_parser("compare")
    sub.add_argument("a")
    sub.add_argument("b")
    sub.add_argument("--show", type=int, default=20)
    sub.add_argument("--common", action="store_true")
    options = parser.parse_args()
    if options.command == "compare":
        return max(scenarios.compare(options), patch.compare_logs(options))
    wanted = numbers_of(options)
    if options.command == "make":
        make(options, wanted)
        return 0
    options.games = options.games or str(Path(options.out).resolve()) + ".games"
    part, parts = options.part
    named = [(kind, number) for kind, number in wanted
             if options.only in f"{kind}{number:04}-{THEMES[kind][number % len(THEMES[kind])]}"]
    cases = make(options, named[part::parts])
    options.only, options.part = "", (0, 1)
    # The sound is traced only where there is music
    result = 0
    Path(options.out).mkdir(parents=True, exist_ok=True)
    extra = list(options.extra)
    sounding = [c for c in cases if c["name"].startswith("music")]
    silent = [c for c in cases if not c["name"].startswith("music")]
    problems = {}
    for chosen, layers in ((silent, ["--layers", "state,pixels"]), (sounding, ["--layers", "state,pixels,sound", "--audio"])):
        if chosen:
            options.extra = [*layers, "--state-every", "1", *extra]
            scenarios.run_all(chosen, options)
            problems.update(json.loads((Path(options.out) / "problems.json").read_text()))
    (Path(options.out) / "problems.json").write_text(json.dumps(problems, indent=1, sort_keys=True))
    # The player's own log has the time of day in it
    for log in Path(options.out).glob("*/config/EasyRPG-Player.log"):
        log.unlink()
    return result


if __name__ == "__main__":
    sys.exit(main())
