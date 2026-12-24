#!/usr/bin/env python3
"""Small random games for comparing the pictures of an engine with the original one.

The games of random_maps.py have no images. These have their own images of every kind and
use what decides how a frame looks: the tile map, characters, panoramas, pictures, screen
effects, weather, transitions, messages, timers, battle animations on the map and the
title screen.

  draw_maps.py make     --lcf2xml PROGRAM --out GAMES [--games 180] [--first 0]
  random_maps.py run    --games GAMES --engine HEADLESS --out DIR [--jobs N] -- --layers state,pixels --state-every 1
  random_maps.py trim   --games GAMES --out DIR
  scenarios.py compare  DIR_A DIR_B
  pixel_diff.py set     DIR_A DIR_B --a HEADLESS --b OTHER --games GAMES --out DIR

Every map has one parallel event that does one thing after the other, so a walk shows much
without the party having to find it. Every fifth game has a fourth walk that begins on the
title screen. Every game depends only on its number. The images have the same pixels on
every computer; how small zlib packs them may differ.

A warning that the engine shows on the screen is part of the picture. Damaged images are
chosen so that the warning about them does not name the folder of the games.

Left out: what random_maps.py leaves out, and what only EasyRPG's extensions have, like
large charsets (the name that asks for one is used) and the language menu.

Whoever changes what the games contain has to remove the entry "draw" from scenario_ends.json,
make the games, run them with the original and call `trim`.
"""

import argparse
import json
import os
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

import random_maps as base
from random_maps import PLAYER, BOAT, AIRSHIP, THIS_EVENT, Random, Text, struct_xml

KINDS = ["2k3e", "2k3", "2k", "2k3e", "2k3old", "2ke", "2k3e", "2k3", "2k150", "2k3e"]
ENCODINGS = ["1252", "932", "949", "1252", "936", "949", "932", "950", "1251", "1250"]
CHIPSETS, TERRAINS, ACTORS, ANIMATIONS, VARIABLES, SWITCHES, FRAMES = 3, 8, 4, 8, 30, 30, 700
SCREENS = {5: (416, 240), 7: (480, 272), 9: (360, 270), 11: (240, 208)}  # by the number of the game, modulo 16
PICTURES = [("pic0", 320, 240), ("pic1", 96, 80), ("pic2", 33, 57), ("pic3", 1, 1), ("pic4", 640, 480),
            ("pic5", 16, 16), ("pic6", 201, 199), ("sheet", 128, 96)]
PANORAMAS = [("sky0", 320, 240), ("sky1", 640, 480), ("sky2", 160, 160), ("sky3", 333, 97), ("sky4", 80, 80), ("sky5", 481, 321)]

# ---------------------------------------------------------------- images

WORDS = {
    "1252": ["Hello", "a", "The hero", "Ärger", "déjà", "Œuvre", "™", "‰", "ß", "¿qué?", "µ", "øþ", "€5", "WWWWWW", "iii.", "100%"],
    "932": base.WORDS["932"] + ["ﾊﾝｶｸ", "①②", "Ⅳ", "㈱", "纊", "々〆", "ＷＷ"],
    "949": base.WORDS["949"] + ["ㅋㅋ", "㉠", "韓國", "ⓐ", "뷁", "똠", "♥", "ＡＢ"],
    "936": ["勇者", "得到了", "金币", "。", "“是”", "门", "打开了", "ＡＢＣ", "①", "……", "囧", "龘", "test", "你好！"],
    "950": ["勇者", "得到了", "金幣", "「好」", "門", "打開了", "㊣", "龘", "囧", "test", "！"],
    "1251": ["Герой", "получил", "золото", "!", "Да", "Нет", "ёж", "«ключ»", "№5", "…", "ЩЮЯ", "test"],
    "1250": ["Żółć", "příliš", "kůň", "łódź", "őű", "test", "Š€", "…"],
}

_images = {}


def palette(variant):
    """256 colours. Colour 0 is the transparent one."""
    rng = Random("palette", variant)
    colours = bytearray([255, 0, 255]) + bytes(rng.below(256) for _ in range(765))
    for index in range(40, 256, 41):
        colours[3 * index:3 * index + 3] = colours[:3]
    return bytes(colours)


def tile(width, height, colour, holes):
    """One cell of an image. It is not symmetric, so a mirrored or shifted copy differs.
    holes: 0 none, 1 all outside of an ellipse, 2 chequered, 3 all, 4 stripes in the lower half"""
    rows = []
    for y in range(height):
        row = bytearray()
        for x in range(width):
            v = colour
            if x == 0 or y == 0:
                v += 1
            elif x == y:
                v += 2
            elif y < 4 and width // 2 < x < width // 2 + 4:
                v += 3
            if (holes == 3 or (holes == 2 and (x // 2 + y // 2) % 2) or (holes == 4 and y >= height // 2 and x % 3)
                    or (holes == 1 and ((2 * x + 1 - width) * height) ** 2 + ((2 * y + 1 - height) * width) ** 2 > (width * height) ** 2)):
                v = 0
            row.append(v)
        rows.append(bytes(row))
    return rows


def grid(width, height, cw, ch, cell):
    """Rows of an image of cells. cell(column, row) gives colour and holes."""
    rows = []
    for top in range(0, height, ch):
        cells = [tile(cw, ch, *cell(left // cw, top // ch)) for left in range(0, width, cw)]
        rows += [b"".join(c[y] for c in cells)[:width] for y in range(min(ch, height - top))]
    return rows


def mix(*numbers):
    n = 0x811C9DC5
    for v in numbers:
        n = ((n ^ v) * 0x01000193) & 0xFFFFFFFF
    return n ^ (n >> 15)


def colour_of(*numbers):
    return 1 + mix(*numbers) % 250


def content(what, width, height, variant):
    if what == "charset":
        return grid(width, height, 24, 32, lambda x, y: (colour_of(x, y, variant), 1))
    if what == "chipset":
        def cell(x, y):
            x8, y8 = x // 2, y // 2
            if (x8, y8) == (18, 8):
                return 1, 3  # the upper tile that means nothing
            holes = [0, 0, 0, 0, 0, 0, 1, 2, 3, 4][mix(x8, y8, variant, 7) % 10]
            return colour_of(x, y, variant), holes
        return grid(width, height, 8, 8, cell)
    if what == "faceset":
        return grid(width, height, 48, 48, lambda x, y: (colour_of(x, y, variant), (x + y + variant) % 2))
    if what == "battle":
        size = width // 5
        return grid(width, height, size, size, lambda x, y: (colour_of(x, y, variant), [1, 1, 2, 4][(x + y) % 4]))
    if what == "frame":
        return grid(width, height, 16, 16, lambda x, y: (colour_of(x, y, variant), 3 if 0 < x < 19 and 0 < y < 14 else mix(x, y, variant) % 3))
    if what == "exfont":
        return grid(width, height, 12, 12, lambda x, y: (colour_of(x, y), 2 if x % 2 else 1))
    if what == "system":
        rows = []
        for y in range(height):
            row = bytearray()
            for x in range(width):
                v = colour_of(x // 16, y // 16, variant) + (y % 16) // 4  # the gradient of the text colours
                if x < 32 and y < 32:
                    v = 0 if (x - y) % 13 == 0 else colour_of(x // 8, y // 8, variant) + (x + y) % 3
                elif x < 64 and y < 32:
                    v = 0 if 40 <= x < 56 and 8 <= y < 24 else colour_of(x // 4, y // 4, variant)
                elif x < 160 and y < 32 and (x % 32 + y) % 11 == 0:
                    v = 0
                row.append(v & 255)
            rows.append(bytes(row))
        return rows
    if what == "picture":
        size = max(1, min(width // 4, 40))
        return grid(width, height, size, size, lambda x, y: (colour_of(x, y, variant), [0, 0, 1, 2, 0, 4][mix(x, y, variant) % 6]))
    # panorama, title, system2
    return grid(width, height, 40, 24, lambda x, y: (colour_of(x, y, variant), 0))


def chunk(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))


def png(rows, colours, form):
    width, height = len(rows[0]), len(rows)
    depth, kind = 8, 3
    if form in ("png1", "png2", "png4"):
        depth = int(form[3])
        per_byte = 8 // depth
        packed = []
        for row in rows:
            values = [v % (1 << depth) for v in row] + [0] * per_byte
            packed.append(bytes(sum(values[i + k] << (8 - depth * (k + 1)) for k in range(per_byte)) for i in range(0, width, per_byte)))
        rows, colours = packed, colours[:3 << depth]
    elif form == "gray":
        kind = 0
    elif form == "graya":  # keeps its alpha channel, the only way to half transparent pixels in an image
        kind = 4
        alpha = bytes([0] + [128 if v % 5 == 0 else 255 for v in range(1, 256)])
        rows = [bytes(b for v in row for b in (v, alpha[v])) for row in rows]
    elif form in ("rgb", "rgba"):
        kind = 2 if form == "rgb" else 6
        pixels = [colours[3 * v:3 * v + 3] + (b"" if form == "rgb" else b"\0" if v == 0 else b"\xc0") for v in range(256)]
        rows = [b"".join(pixels[v] for v in row) for row in rows]
    out = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, depth, kind, 0, 0, 0))
    if kind == 3:
        out += chunk(b"PLTE", colours)
    return out + chunk(b"IDAT", zlib.compress(b"".join(b"\0" + row for row in rows), 6)) + chunk(b"IEND", b"")


def bmp(rows, colours, form):
    width, height = len(rows[0]), len(rows)
    depth = 4 if form == "bmp4" else 8
    if depth == 4:
        rows = [bytes(((row[i] % 16) << 4) | (row[i + 1] % 16 if i + 1 < width else 0) for i in range(0, width, 2)) for row in rows]
    padding = b"\0" * (-len(rows[0]) % 4)
    pixels = b"".join(row + padding for row in (rows if form == "bmpdown" else reversed(rows)))
    count = 1 << depth
    if form == "bmpcore":
        table = b"".join(colours[i:i + 3][::-1] for i in range(0, count * 3, 3))
        header = struct.pack("<IHHHH", 12, width, height, 1, depth)
    else:
        table = b"".join(colours[i:i + 3][::-1] + b"\0" for i in range(0, count * 3, 3))
        header = struct.pack("<IiiHHIIiiII", 40, width, -height if form == "bmpdown" else height, 1, depth, int(form == "bmprle"), len(pixels),
                             0, 0, 0 if form in ("bmp4", "bmp8") else count, 0)
    start = 14 + len(header) + len(table)
    data = b"BM" + struct.pack("<IHHI", start + len(pixels), 0, 0, start) + header + table + pixels
    return data + b"\0" * max(0, 64 - len(data))  # the engine wants 64 bytes


def encode(rows, colours, form):
    """File name ending and bytes"""
    width, height = len(rows[0]), len(rows)
    if form == "xyz":
        return "xyz", b"XYZ1" + struct.pack("<HH", width, height) + zlib.compress(colours + b"".join(rows), 6)
    if form.startswith("bmp"):
        return "bmp", bmp(rows, colours, form)
    if form == "cut":  # ends in the middle of the pixels
        data = png(rows, colours, "png8")
        return "png", data[:len(data) * 2 // 3]
    if form == "badxyz":
        return "xyz", b"XYZ1" + struct.pack("<HH", width, height) + b"not a zlib stream"
    if form == "shortxyz":
        return "xyz", b"XYZ1"
    if form == "shortbmp":
        return "bmp", b"BM" + bytes(20)
    if form == "bmprle":  # says that it is compressed
        return "bmp", bmp(rows, colours, form)
    if form == "badbmp":  # 24 bit
        return "bmp", b"BM" + struct.pack("<IHHIIiiHH", 90, 0, 0, 54, 40, 4, 4, 1, 24) + bytes(60)
    return "png", png(rows, colours, form)


FORMS = [(46, "png8"), (14, "xyz"), (12, "bmp8"), (5, "bmp4"), (2, "bmpdown"), (2, "bmpcore"), (5, "png4"), (1, "png2"), (1, "png1"),
         (4, "gray"), (6, "graya")]
BAD_FORMS = [(2, "rgb"), (3, "rgba"), (2, "cut"), (1, "badxyz"), (1, "shortxyz"), (1, "badbmp"), (1, "shortbmp"), (1, "bmprle")]


def image(what, width, height, variant, form):
    key = what, width, height, variant, form
    if key not in _images:
        colours = palette(variant)
        if what == "exfont" and variant % 2 == 0:  # black and white, otherwise the engine takes the colours of the image
            colours = colours[:3] + b"\xff" * 765
        _images[key] = encode(content(what, width, height, variant), colours, form)
    return _images[key]


# ---------------------------------------------------------------- game


class Game:
    """What all parts of one game share. It has what random_maps.Script asks of a game."""

    def __init__(self, number):
        self.number = number
        rng = self.rng = Random("draw", number)
        self.kind = KINDS[number % len(KINDS)]
        self.is_2k3 = self.kind.startswith("2k3")
        self.english = self.kind == "2k3e"
        self.encoding = ENCODINGS[(number + number // len(KINDS)) % len(ENCODINGS)]
        self.screen = SCREENS.get(number % 16, (320, 240))
        self.counters = 0
        self.lossy = number % 4 == 1  # uses images that do not exist
        self.title = number % 5 == 2
        self.maps = []
        for map_id in (1, 2, 3):
            tiles_x, tiles_y = (self.screen[0] + 15) // 16, (self.screen[1] + 15) // 16
            if map_id == 1:
                width, height, scroll = max(20, tiles_x), max(15, tiles_y), rng.weighted([(3, 0), (1, 3)])
            elif map_id == 2:
                width, height, scroll = rng.between(tiles_x + 2, tiles_x + 20), rng.between(tiles_y + 2, tiles_y + 15), rng.below(4)
            else:
                width, height, scroll = rng.weighted([(2, (rng.between(6, 18), rng.between(5, 13))), (1, (20, 15)), (1, (41, 16))]) + (rng.weighted([(3, 0), (1, 3), (1, 1)]),)
            self.maps.append({"id": map_id, "width": width, "height": height, "scroll": scroll,
                              "events": {e: (rng.below(width), rng.below(height)) for e in range(2, rng.between(6, 14))},
                              "palette": [0, 1, 2], "pages": {}, "chipset": rng.between(1, CHIPSETS)})
        self.files = {}

    # what random_maps.Script uses
    def switch(self):
        return self.rng.between(1, SWITCHES)

    def variable(self):
        return self.rng.between(1, VARIABLES)

    def seconds10(self):
        return self.rng.weighted([(2, 0), (6, self.rng.between(1, 8)), (3, self.rng.between(9, 25))])

    def colour(self):
        return self.rng.weighted([(5, 100), (4, self.rng.between(0, 200)), (1, 0), (1, 200)])

    def charset(self):
        return Text(self.rng.weighted([(20, f"chara{self.rng.below(3)}"), (2, "$big"), (1, "small"), (int(self.lossy), "missing"), (2, "")]))

    def missing(self, weight):
        """Weight of a name that does not exist"""
        return weight * self.lossy, "missing"

    def name(self):
        return Text(self.words(1, 2))

    def words(self, low=1, high=4):
        return " ".join(self.rng.pick(WORDS[self.encoding]) for _ in range(self.rng.between(low, high)))

    def message(self, codes=45):
        rng = self.rng
        out = []
        for _ in range(rng.weighted([(1, 0), (6, rng.between(1, 5)), (1, rng.between(10, 16))])):
            out.append(rng.pick(WORDS[self.encoding]))
            if rng.percent(codes):
                out.append(rng.weighted([
                    (8, f"\\c[{rng.below(20)}]"), (3, f"\\s[{rng.between(1, 20)}]"), (2, f"\\v[{self.variable()}]"),
                    (2, f"\\n[{rng.between(1, ACTORS)}]"), (6, "$" + chr(rng.pick([65, 97]) + rng.below(26))), (1, "$$"),
                    (2, "\\!"), (2, "\\."), (1, "\\|"), (1, "\\^"), (2, "\\>"), (2, "\\<"), (3, "\\_"), (1, "\\$"), (1, "\\\\"),
                    (1, f"\\c[{rng.between(20, 60)}]"), (1, "\t"), (1, "  "), (1, "\\x"), (1, "\\e[1]"),
                ]))
            if rng.percent(70):
                out.append(" ")
        return "".join(out)


# ---------------------------------------------------------------- the script of a map


class Show(base.Script):
    """One thing after the other: what the parallel event of a map does"""

    def pause(self, low=1, high=12):
        self.add(11410, self.rng.between(low, high))

    def options(self):
        rng = self.rng
        self.add(10120, int(rng.percent(30)), rng.below(3), rng.below(2), rng.below(2))

    def my_face(self):
        rng, game = self.rng, self.game
        name = rng.weighted([(8, f"face{rng.below(2)}"), game.missing(2), (3, "")])
        self.add(10130, rng.below(16), rng.below(2), int(rng.percent(30)), string=name)

    def talk(self):
        rng, game = self.rng, self.game
        if rng.percent(50):
            self.options()
        if rng.percent(55):
            self.my_face()
        kind = rng.weighted([(12, "text"), (3, "choice"), (2, "number"), (1, "inn")])
        if kind == "inn":
            self.add(10730, rng.below(2), rng.between(0, 500), 0)
            return
        if kind == "text" or rng.percent(50):
            for _ in range(rng.weighted([(5, 1), (2, 2)])):
                self.add(10110, string=game.message())
                # four lines leave no room for choices or a number: they come on a new page
                for _ in range(rng.below(4) if kind == "text" or rng.percent(60) else 3):
                    self.add(20110, string=game.message())
        if kind == "choice":
            names = [game.message(25).replace("/", "") for _ in range(rng.between(1, 4))]
            self.add(10140, rng.below(len(names) + 1), string="/".join(names))
            for i, name in enumerate(names):
                self.add(20140, i, string=name)
                self.indent += 1
                self.add(10)
                self.indent -= 1
            self.add(20141)
        elif kind == "number":
            self.add(10150, rng.between(1, 7 if game.is_2k3 else 6), game.variable())

    def counters(self):
        """Gold, timers and variables that messages show"""
        rng, game = self.rng, self.game
        self.add(10220, 0, *[game.variable()] * 2, 0, 0, rng.weighted([(3, rng.between(0, 99)), (1, 9999999), (1, -999999)]), 0)
        if rng.percent(50):
            self.add(10310, rng.below(2), 0, rng.between(0, 999999))

    def timers(self):
        rng = self.rng
        for timer in [0, 1][:1 + int(self.game.is_2k3)]:
            if rng.percent(70):
                extra = [timer] if self.game.is_2k3 else []
                self.add(10230, 0, 0, rng.pick([3, 9, 61, 599, 3600, 5999, 12]), 0, 0, *extra)
                self.add(10230, 1, 0, 0, int(rng.percent(85)), 0, *extra)
            elif rng.percent(50):
                self.add(10230, 2, 0, 0, 0, 0, *([timer] if self.game.is_2k3 else []))
        self.pause(3, 25)

    def show_picture(self, number):
        rng, game = self.rng, self.game
        width, height = game.screen
        name, w, h = rng.weighted([(60, rng.pick(PICTURES)), (int(game.lossy), ("missing", 100, 100))])
        sheet = name == "sheet" or rng.percent(10)
        values = [number, 0, rng.between(-40, width + 40), rng.between(-30, height + 30), int(rng.percent(25)),
                  rng.weighted([(6, 100), (5, rng.between(5, 300)), (1, 0), (1, 2000), (1, 1)]),
                  rng.weighted([(5, 0), (4, rng.between(1, 99)), (1, 100)]), rng.below(2), *(game.colour() for _ in range(4))]
        effect = rng.weighted([(5, 0), (3, 1), (3, 2)])
        values += [effect, rng.between(-10, 10) if effect == 1 else rng.between(0, 20) if effect == 2 else 0]
        if game.is_2k3:
            values.append(rng.between(0, 100))
        if game.english:
            columns, rows = (rng.pick([4, 3, 1]), rng.pick([3, 2, 1])) if sheet else (0, 0)
            kind = rng.pick([0, 2, 2])
            values += [0, 0, 0, 1, 0, 0, 0, columns, rows, kind,
                       rng.between(1, max(1, columns * rows)) if kind == 0 else rng.between(1, 30), rng.below(2),
                       rng.between(0, 10), rng.between(0, 8), rng.pick([0, 1, 16, 17, 32, 48, 64, 96, 97, 112, 113])]
        self.add(11110, *values, string=name)

    def move_picture(self, number):
        rng, game = self.rng, self.game
        width, height = game.screen
        effect = rng.weighted([(4, 0), (3, 1), (3, 2)])
        values = [number, 0, rng.between(-60, width + 60), rng.between(-60, height + 60), 0, rng.weighted([(5, 100), (5, rng.between(0, 400))]),
                  rng.below(101), rng.below(2), *(game.colour() for _ in range(4)), effect,
                  rng.between(-10, 10) if effect == 1 else rng.between(0, 20) if effect == 2 else 0, game.seconds10(), self.wait_flag()]
        if game.is_2k3:
            values.append(rng.between(0, 100))
        self.add(11120, *values)

    def pictures(self):
        rng = self.rng
        many = rng.percent(15)
        numbers = list(range(1, rng.between(12, 30))) if many else [rng.between(1, 8) for _ in range(rng.between(1, 4))]
        for number in numbers:
            self.show_picture(number)
        for _ in range(rng.between(1, 5)):
            self.pause(1, 10)
            self.move_picture(rng.pick(numbers))
        self.pause(3, 20)
        for number in numbers:
            if rng.percent(85 if many else 45):
                if self.game.english and rng.percent(20):
                    self.add(11130, number, 2, number + 4)
                else:
                    self.add(11130, number)

    def tint(self):
        self.add(11030, *(self.game.colour() for _ in range(4)), self.game.seconds10(), self.wait_flag())
        self.pause()

    def flash(self):
        rng = self.rng
        mode = [rng.weighted([(4, 0), (2, 1), (1, 2)])] if self.game.is_2k3 else []
        self.add(11040, *(rng.between(0, 31) for _ in range(4)), self.game.seconds10(), self.wait_flag(), *mode)
        self.pause()

    def shake(self):
        rng = self.rng
        mode = [rng.weighted([(4, 0), (2, 1), (1, 2)])] if self.game.is_2k3 else []
        self.add(11050, rng.between(1, 9), rng.between(1, 9), self.game.seconds10(), self.wait_flag(), *mode)
        self.pause(3, 20)

    def pan(self):
        rng = self.rng
        self.add(11060, rng.weighted([(1, 0), (1, 1), (6, 2), (2, 3)]), rng.below(4), rng.between(1, 14), rng.between(1, 6), self.wait_flag())
        self.pause()

    def weather(self):
        rng = self.rng
        self.add(11070, rng.weighted([(1, 0), (3, 1), (3, 2), (3, 3), (3, 4)]), rng.below(3))
        self.pause(5, 45)

    def fade(self):
        rng = self.rng
        self.add(11010, rng.between(-1, 19))
        if rng.percent(30):
            self.pause(1, 3)
        kind = rng.below(12)  # something changes while the screen is away
        if kind == 0:
            self.show_picture(1)
        elif kind == 1:
            self.tint()
        elif kind == 2:
            self.weather()
        self.add(11020, rng.between(-1, 19))
        self.pause(1, 4)

    def travel(self):
        rng, game = self.rng, self.game
        for which in (0, 1):
            if rng.percent(70):
                self.add(10690, which, rng.between(0, 20))
        map_info = rng.pick(game.maps)
        self.add(10810, map_info["id"], rng.below(map_info["width"]), rng.below(map_info["height"]),
                 *([rng.below(5)] if game.is_2k3 else []))
        self.pause(10, 20)

    def animate(self):
        rng = self.rng
        who = rng.weighted([(5, PLAYER), (4, rng.pick(list(self.map["events"]))), (1, THIS_EVENT), (1, rng.between(BOAT, AIRSHIP))])
        self.add(11210, rng.weighted([(20, rng.between(1, ANIMATIONS)), (1, 60)]), who, self.wait_flag(), int(rng.percent(20)))
        self.pause(2, 25)

    def characters(self):
        rng, game = self.rng, self.game
        for _ in range(rng.between(1, 5)):
            kind = rng.weighted([(3, "flash"), (1, "hide"), (6, "route"), (2, "look"), (1, "place"), (2, "vehicle")])
            if kind == "flash":
                self.flash_character()
            elif kind == "hide":
                self.add(11310, rng.weighted([(1, 0), (2, 1)]))
            elif kind == "route":
                commands = base.move_commands(game)
                if rng.percent(50):
                    commands.insert(rng.below(len(commands) + 1), (rng.pick([40, 40, 41, 26, 27, 38, 39, 28]), "", 0, 0, 0))
                self.add(11330, rng.weighted([(3, PLAYER), (6, rng.pick(list(self.map["events"])))]), rng.between(3, 8), int(rng.percent(20)), 1,
                         *base.move_route_numbers(commands))
            elif kind == "look":
                self.add(10630, rng.between(1, ACTORS), rng.below(8), rng.below(2), string=game.charset())
            elif kind == "place":
                self.add(10860, rng.pick([PLAYER, *self.map["events"]]) if rng.percent(60) else THIS_EVENT, 0, *self.place())
            else:
                vehicle = rng.below(3)
                if rng.percent(30):
                    self.add(10650, vehicle, rng.below(8), string=game.charset())
                else:
                    self.add(10850, vehicle, 0, self.map["id"], *self.place())
            self.pause(1, 8)

    def world(self):
        rng, game = self.rng, self.game
        kind = rng.weighted([(3, "tile"), (1, "chipset"), (3, "panorama"), (3, "system")])
        if kind == "tile":
            self.add(11750, rng.below(2), rng.below(12), rng.below(144))
        elif kind == "chipset":
            self.add(11710, rng.weighted([(6, rng.between(1, CHIPSETS)), (1, 30)]))
        elif kind == "panorama":
            name = rng.weighted([(12, rng.pick(PANORAMAS)[0]), game.missing(2), (2, "")])
            self.add(11720, *(rng.below(2) for _ in range(3)), rng.between(-8, 8), rng.below(2), rng.between(-8, 8), string=name)
        else:
            self.add(10680, rng.below(2), rng.below(2), string=rng.weighted([(3, "sys0"), (3, "sys1"), (3, "sys2"), game.missing(2), (2, "")]))
        self.pause()


THEMES = [
    [(8, "pictures"), (5, "animate"), (4, "characters"), (2, "tint"), (2, "flash"), (1, "shake"), (2, "talk"), (1, "travel")],
    [(10, "talk"), (2, "counters"), (2, "timers"), (3, "world"), (2, "pan"), (2, "characters"), (1, "pictures"), (1, "travel")],
    [(4, "weather"), (3, "tint"), (2, "flash"), (3, "shake"), (3, "fade"), (3, "pan"), (3, "travel"), (2, "world"), (1, "animate"),
     (1, "pictures")],
]


def show_script(game, map_info):
    rng = game.rng
    script = Show(game, map_info, 1, 4)
    script.pause(1, 8)
    back = rng.between(3, 8) if game.title and map_info["id"] == 1 else None
    for i in range(rng.between(12, 22)):
        if i == back:
            # Back to the title screen, where a new game begins. Not every time, or a walk would only repeat its
            # start. By chance, since a new game forgets switches and variables.
            script.add(10220, 0, VARIABLES, VARIABLES, 0, 3, 0, 2)
            script.add(12010, 1, VARIABLES, 0, 0, 0, 0)
            script.indent = 1
            script.add(12510)
            script.add(10)
            script.indent = 0
            script.add(22011)
        getattr(script, rng.weighted(THEMES[map_info["id"] - 1]))()
    script.pause(1, 8)
    return script


# ---------------------------------------------------------------- database, maps


def page_xml(number, script="", condition=None, **fields):
    flags = dict.fromkeys(("switch_a", "switch_b", "variable", "item", "actor", "timer", "timer2"), False)
    values = {"condition": struct_xml("EventPageCondition", {"flags": struct_xml("EventPageCondition_Flags", flags)}), "character_name": Text(""),
              "move_type": 0, "layer": 1, "trigger": 0, "move_route": struct_xml("MoveRoute", {"move_commands": "", "repeat": True}),
              "event_commands": script}
    values.update(fields)
    return struct_xml("EventPage", values, number)


def event_page(game, map_info, event_id):
    rng = game.rng
    script = Show(game, map_info, event_id, 0)
    trigger = rng.weighted([(5, 0), (2, 1), (2, 2)])
    if rng.percent(60):
        for _ in range(rng.between(1, 2)):
            getattr(script, rng.pick(["talk", "animate", "flash", "shake", "characters", "pictures"]))()
    tile_graphic = rng.percent(20)
    return page_xml(
        1, script.xml(), character_name=Text("") if tile_graphic else game.charset(),
        character_index=rng.below(144) if tile_graphic else rng.below(8), character_direction=rng.below(4), character_pattern=rng.below(3),
        translucent=rng.percent(20), move_type=rng.weighted([(4, 0), (4, 1), (1, 2), (1, 3), (1, 4), (1, 5), (2, 6)]),
        move_frequency=rng.between(2, 8), trigger=trigger, layer=rng.weighted([(1, 0), (4, 1), (1, 2)]), overlap_forbidden=rng.percent(10),
        animation_type=rng.below(6), move_speed=rng.between(1, 6),
        move_route=base.move_route_xml(game, base.move_commands(game, 6), rng.percent(80), True))


def tiles(game, map_info):
    """The two layers: patches of every sort of tile"""
    rng = game.rng
    width, height = map_info["width"], map_info["height"]

    def lower_tile():
        sort = rng.weighted([(2, 0), (1, 1), (3, 2), (5, 3)])
        if sort == 0:
            return rng.below(3) * 1000 + rng.below(16) * 50 + rng.below(47)  # water
        if sort == 1:
            return 3000 + rng.below(3) * 50  # animated
        if sort == 2:
            return 4000 + rng.below(12) * 50 + rng.below(50)  # ground with edges
        return 5000 + rng.below(144)

    chips = [5000 + rng.below(144)] + [lower_tile() for _ in range(rng.between(5, 14))]
    lower = [chips[0]] * (width * height)
    for _ in range(width * height // 8):
        chip, x0, y0 = rng.pick(chips), rng.below(width), rng.below(height)
        for y in range(y0, min(height, y0 + rng.between(1, 4))):
            for x in range(x0, min(width, x0 + rng.between(1, 5))):
                lower[y * width + x] = chip if rng.percent(85) else lower_tile()
    if game.lossy and rng.percent(15):
        lower[rng.below(width * height)] = rng.pick([16 * 50, 1000 + 19 * 50, 2000 + 47])  # no such water tile
    upper = [10000] * (width * height)
    for _ in range(width * height // 6):
        upper[rng.below(width * height)] = 10000 + rng.below(144)
    return lower, upper


def map_xml(game, map_info):
    rng = game.rng
    lower, upper = tiles(game, map_info)
    events = [struct_xml("Event", {"name": Text("show"), "x": 0, "y": 0, "pages": page_xml(1, show_script(game, map_info).xml(), trigger=4,
                                                                                          layer=0)}, 1)]
    for event_id, (x, y) in map_info["events"].items():
        events.append(struct_xml("Event", {"name": Text("e"), "x": x, "y": y, "pages": event_page(game, map_info, event_id)}, event_id))
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": map_info["chipset"], "width": map_info["width"], "height": map_info["height"], "scroll_type": map_info["scroll"],
        "parallax_flag": rng.percent(75), "parallax_name": Text(rng.weighted([(12, rng.pick(PANORAMAS)[0]), game.missing(2)])),
        "parallax_loop_x": rng.percent(65), "parallax_loop_y": rng.percent(65), "parallax_auto_loop_x": rng.percent(50),
        "parallax_sx": rng.between(-8, 8), "parallax_auto_loop_y": rng.percent(50), "parallax_sy": rng.between(-8, 8),
        "lower_layer": lower, "upper_layer": upper, "events": "".join(events)}) + "</LMU>\n"


def chipset_xml(game, number):
    rng = game.rng
    lower = [rng.weighted([(20, 15), (1, 0), (1, 0x1F)]) | (0x20 if rng.percent(4) else 0) for _ in range(162)]
    upper = [rng.weighted([(8, 15), (5, 0x1F), (1, 0), (2, 0x2F)]) for _ in range(144)]
    upper[0] = 0x1F
    return struct_xml("Chipset", {
        "name": Text("c"), "chipset_name": Text(f"chip{number - 1}"), "terrain_data": [rng.between(1, TERRAINS) for _ in range(162)],
        "passable_data_lower": lower, "passable_data_upper": upper, "animation_type": rng.below(2), "animation_speed": rng.below(2)}, number)


def animation_xml(game, number):
    rng = game.rng
    large = game.is_2k3 and number % 4 == 0
    frames = rng.between(2, 16)
    timings = "".join(struct_xml("AnimationTiming", {
        "frame": rng.between(1, frames), "flash_scope": rng.below(3), "flash_red": rng.below(32), "flash_green": rng.below(32),
        "flash_blue": rng.below(32), "flash_power": rng.below(32)}, i + 1) for i in range(rng.below(5)))

    def cell(k):
        return struct_xml("AnimationCellData", {
            "valid": int(not rng.percent(8)), "cell_id": rng.weighted([(20, rng.below(10 if large else 15)), (1, 30)]),
            "x": rng.between(-90, 90), "y": rng.between(-70, 70), "zoom": rng.weighted([(5, 100), (4, rng.between(30, 250))]),
            "tone_red": game.colour(), "tone_green": game.colour(), "tone_blue": game.colour(), "tone_gray": game.colour(),
            "transparency": rng.weighted([(5, 0), (3, rng.below(101))])}, k + 1)

    cells = "".join(struct_xml("AnimationFrame", {"cells": "".join(cell(k) for k in range(rng.below(4)))}, i + 1) for i in range(frames))
    name = "large" if large else rng.weighted([(5, "effect0"), (5, "effect1"), (3, "effect2"), game.missing(2), (1, "")])
    return struct_xml("Animation", {"name": Text("a"), "animation_name": Text(name), "large": large, "timings": timings,
                                    "scope": rng.weighted([(3, 0), (1, 1)]), "position": rng.below(3), "frames": cells}, number)


def database_xml(game):
    rng = game.rng

    def rows(function, count):
        return "".join(function(i) for i in range(1, count + 1))

    levels = 99 if game.is_2k3 else 50

    def actor(i):
        fields = {"name": game.name(), "character_name": Text(f"chara{rng.below(3)}"), "character_index": rng.below(8),
                  "transparent": rng.percent(12), "initial_level": 1, "final_level": 50, "face_name": Text("face0"), "face_index": rng.below(16),
                  "parameters": base.parameters(rng, levels)}
        if game.is_2k3:
            fields["battle_commands"] = [1, 0, -1, -1, -1, -1, -1]
        return struct_xml("Actor", fields, i)

    def terrain(i):
        fields = {"name": Text("t"), "bush_depth": rng.weighted([(5, 0), (1, 1), (2, 2), (1, 3)]), "boat_pass": rng.percent(60),
                  "ship_pass": rng.percent(60), "airship_pass": True, "airship_land": rng.percent(80)}
        return struct_xml("Terrain", fields, i)

    party = [1] + [i for i in range(2, ACTORS + 1) if rng.percent(30)]
    system = {
        "ldb_id": 2003 if game.is_2k3 else 2000, "boat_name": Text("chara0"), "ship_name": Text("chara1"), "airship_name": Text("chara2"),
        "boat_index": rng.below(8), "ship_index": rng.below(8), "airship_index": rng.below(8), "system_name": Text("sys0"),
        "system2_name": Text("sys2b"), "title_name": Text(rng.weighted([(10, "title1"), (1, ""), game.missing(3)])), "party": party,
        "transition_out": rng.below(20), "transition_in": rng.below(20), "message_stretch": rng.below(2), "font_id": rng.below(2),
    }
    if game.is_2k3:
        system.update(show_frame=rng.percent(25), frame_name=Text("missing" if game.number % 64 == 17 else "frame1"), show_title=True)
    terms = {"gold": "G", "new_game": "New Game", "load_game": "Load", "exit_game": "End", "yes": "Yes", "no": "No",
             "inn_a_accept": "Stay", "inn_a_cancel": "Leave", "inn_b_accept": "Yes", "inn_b_cancel": "No", "health_points": "HP"}
    for inn in "ab":
        for i in (1, 2, 3):
            terms[f"inn_{inn}_greeting_{i}"] = game.words()
    if game.encoding != "1252":
        for key in ("new_game", "load_game", "exit_game", "gold"):
            terms[key] = game.words(1, 1)
    no_menu = Show(game)
    no_menu.add(11960, 0)
    fields = {
        "actors": rows(actor, ACTORS), "terrains": rows(terrain, TERRAINS), "animations": rows(lambda i: animation_xml(game, i), ANIMATIONS),
        "chipsets": rows(lambda i: chipset_xml(game, i), CHIPSETS), "terms": struct_xml("Terms", {k: Text(v) for k, v in terms.items()}),
        "system": struct_xml("System", system),
        "switches": "".join(struct_xml("Switch", {"name": Text("")}, i) for i in range(1, SWITCHES + 1)),
        "variables": "".join(struct_xml("Variable", {"name": Text("")}, i) for i in range(1, VARIABLES + 1)),
        "commonevents": struct_xml("CommonEvent", {"name": Text("no menu"), "trigger": 4, "event_commands": no_menu.xml()}, 1),
        "version": 1 if game.kind == "2ke" else 0,
    }
    if game.is_2k3:
        commands = struct_xml("BattleCommand", {"name": Text("Attack"), "type": 0}, 1)
        fields["battlecommands"] = struct_xml("BattleCommands", {"battle_type": rng.below(3), "transparency": rng.below(2), "commands": commands})
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LDB>\n' + struct_xml("Database", fields) + "</LDB>\n"


def tree_xml(game, starts, vehicle_near):
    rng = game.rng
    rows = [struct_xml("MapInfo", {"name": Text("Game"), "type": 0}, None).replace("<MapInfo>", '<MapInfo id="0000">')]
    for map_info in game.maps:
        rows.append(struct_xml("MapInfo", {"name": Text("m"), "parent_map": 0, "indentation": 1, "type": 1}, map_info["id"]))
    x, y = starts[0]
    start = {"party_map_id": 1, "party_x": x, "party_y": y}
    for number, who in enumerate(("boat", "ship", "airship"), BOAT):
        map_info = game.maps[0]
        at = (rng.below(map_info["width"]), rng.below(map_info["height"]))
        if number == vehicle_near:
            at = (x, y) if number == AIRSHIP else ((x + 1) % map_info["width"], y)
        start.update({f"{who}_map_id": 1, f"{who}_x": at[0], f"{who}_y": at[1]})
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMT>\n' + struct_xml("TreeMap", {
        "maps": "".join(rows), "tree_order": [0, 1, 2, 3], "active_node": 1, "start": struct_xml("Start", start)}) + "</LMT>\n"


# ---------------------------------------------------------------- files


def images_of(game):
    """{folder/name: (ending, bytes)}"""
    rng = Random("images", game.number)
    wanted = [("CharSet/chara0", "charset", 288, 256), ("CharSet/chara1", "charset", 288, 256), ("CharSet/chara2", "charset", 288, 256),
              ("CharSet/$big", "charset", 432, 384), ("CharSet/small", "charset", 120, 100),
              *((f"ChipSet/chip{i}", "chipset", 480, 256) for i in range(CHIPSETS)),
              ("FaceSet/face0", "faceset", 192, 192), ("FaceSet/face1", "faceset", *rng.weighted([(5, (192, 192)), (1, (96, 100))])),
              *((f"Panorama/{name}", "panorama", w, h) for name, w, h in PANORAMAS),
              *((f"Picture/{name}", "picture", w, h) for name, w, h in PICTURES),
              ("System/sys0", "system", 160, 80), ("System/sys1", "system", 160, 80), ("System/sys2", "system", 160, 80),
              ("System2/sys2b", "system2", 80, 96), ("Title/title1", "title", 320, 240),
              *((f"Battle/effect{i}", "battle", 480, rng.pick([96, 288, 480])) for i in range(3))]
    if game.is_2k3:
        wanted += [("Frame/frame1", "frame", 320, 240), ("Battle2/large", "battle", 640, rng.pick([256, 640]))]
    # One image of most games cannot be used, and the engine says so on the screen
    bad = rng.pick([path for path, *_ in wanted if not path.startswith("Frame/")]) if rng.percent(60) else None
    result = {}
    for path, what, width, height in wanted:
        form = rng.weighted(BAD_FORMS if path == bad else FORMS)
        if what == "system" and form in ("png1", "png2"):
            form = "png4"  # the text colours must stay apart
        result[path] = image(what, width, height, rng.below(3), form)
    if game.number % 16 == 3:  # shown after the logo of the engine
        for i in range(1, rng.between(2, 3)):
            result[f"Logo/LOGO{i}"] = image("title", *rng.pick([(320, 240), (160, 100)]), rng.below(3), rng.pick(["png8", "bmp8", "xyz"]))
    if rng.percent(12):
        result["Font/ExFont"] = image("exfont", 156, 48, rng.below(4), rng.pick(["png8", "bmp8", "xyz"]))
    return result


def cases_of(game, folder, starts):
    rng = Random("drawwalk", game.number)
    result = []
    walks = [(1, False), (2, False), (3, False)] + ([(1, True)] if game.title else [])
    for i, (map_id, title) in enumerate(walks):
        x, y = starts[map_id - 1]
        toward = rng.pick(["UP", "DOWN", "LEFT", "RIGHT"])
        last = 250 if title else FRAMES
        presses = base.random_walk(rng, toward, last)
        args = [] if title else ["--new-game"]
        if map_id > 1:
            args += ["--start-map-id", str(map_id), "--start-position", str(x), str(y)]
        case = {"name": f"{folder}-{i}", "game": folder, "folder": folder, "set": "draw", "encoding": game.encoding,
                "seed": str(1 + (game.number * 4 + i) % 97), "args": args, "last": last, "presses": presses}
        if title:
            # The frame counter starts again with the game, so these presses come before all others
            del presses[5]
            # the last one chooses "End Game"
            moves = rng.pick([[], ["DOWN", "UP"], ["DOWN", "DOWN", "UP", "UP"], ["DOWN", "DOWN"]])
            case["before"] = [[5, ["DECISION"]], *([60 + 9 * k, [button]] for k, button in enumerate(moves)), [130, ["DECISION"]]]
            if rng.percent(25):
                case["args"] = ["--hide-title"]
        elif rng.percent(6):
            # The whole logo, sometimes with the version text
            case["presses"] = {f: b for f, b in presses.items() if f >= 70}
            if rng.percent(50):
                case["presses"].update({f: ["SHIFT"] for f in range(20, 40)})
        result.append(case)
    return result


def make_game(number, out, lcf2xml):
    game = Game(number)
    folder = f"d{number:04}-{game.kind}"
    root = Path(out) / folder
    root.mkdir(parents=True)
    rng = game.rng
    starts = [(rng.below(m["width"]), rng.below(m["height"])) for m in game.maps]
    files = {f"Map{m['id']:04}.emu": map_xml(game, m) for m in game.maps}
    vehicle_near = rng.weighted([(5, 0), (1, BOAT), (1, BOAT + 1), (3, AIRSHIP)])
    files["RPG_RT.emt"] = tree_xml(game, starts, vehicle_near)
    files["RPG_RT.edb"] = database_xml(game)
    with tempfile.TemporaryDirectory() as temporary:
        paths = []
        for name, text in files.items():
            path = Path(temporary) / name
            path.write_text(text, encoding="utf-8")
            paths.append(str(path))
        done = subprocess.run([lcf2xml, "--2k3" if game.is_2k3 else "--2k", "--encoding", game.encoding, *paths],
                              cwd=root, capture_output=True, text=True)
        if done.returncode or len(list(root.iterdir())) != len(files):
            raise SystemExit(f"{folder}: {done.stdout}{done.stderr}")
    title = game.words(1, 2).encode("cp" + game.encoding, errors="replace")
    size = b"" if game.screen == (320, 240) else b"WinW=%d\r\nWinH=%d\r\n" % game.screen
    (root / "RPG_RT.ini").write_bytes(b"[RPG_RT]\r\nGameTitle=" + title + b"\r\nMapEditMode=2\r\nMapEditZoom=0\r\nFullPackageFlag=1\r\n" + size)
    if game.english:
        (root / "ultimate_rt_eb.dll").write_bytes(b"")
    engine = {"2k3old": "rpg2k3", "2k150": "rpg2kv150"}.get(game.kind)
    if engine:
        (root / "EasyRPG.ini").write_text(f"[Game]\nEngine={engine}\n")
    for path, (ending, data) in images_of(game).items():
        target = root / f"{path}.{ending}"
        target.parent.mkdir(exist_ok=True)
        target.write_bytes(data)
    return cases_of(game, folder, starts)


def make(options):
    out = Path(options.out)
    if out.exists() and any(out.iterdir()):
        raise SystemExit(f"{out} is not empty")
    cases = []
    for number in range(options.first, options.first + options.games):
        cases += make_game(number, out, os.path.abspath(options.lcf2xml))
    (out / "cases.json").write_text(json.dumps(cases, indent=1) + "\n")
    print(f"{options.games} games, {len(cases)} walks")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    sub = commands.add_parser("make")
    sub.add_argument("--lcf2xml", required=True)
    sub.add_argument("--out", required=True)
    sub.add_argument("--games", type=int, default=180)
    sub.add_argument("--first", type=int, default=0, help="number of the first game")
    return make(parser.parse_args())


if __name__ == "__main__":
    sys.exit(main())
