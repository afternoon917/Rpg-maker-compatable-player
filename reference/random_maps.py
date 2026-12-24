#!/usr/bin/env python3
"""Small random games for comparing an engine with the original one on maps.

The test games use only a part of the event commands and each of them in few ways.
This script makes games whose maps, events, common events and database are random but
valid, for the parts that play on a map without menus and battles.

  random_maps.py make     --lcf2xml PROGRAM --out GAMES [--games 200] [--first 0]
  random_maps.py run      --games GAMES --engine HEADLESS --out DIR [--only TEXT] [--part 1/3] [--jobs N]
  random_maps.py trim     --games GAMES --out DIR
  random_maps.py coverage --out DIR
  scenarios.py compare    DIR_A DIR_B
  scenarios.py scenes     DIR

Every game depends only on its number, so game 17 is always the same file by file, in
every run and on every computer. lcf2xml (part of liblcf) turns the XML into game files.
GAMES/cases.json holds the walks: folder, program options and pressed keys. Checking
another engine works as with scenarios.py: `run` with both, then `scenarios.py compare`.

Kinds of games: RPG Maker 2003 English (1.12), 2003 (1.05 and later), 2003 (before 1.05),
2000 English (1.60), 2000 (1.50 and later), 2000 (before 1.50); western, Japanese and
Korean text; for every ninth game the engine has to find the encoding itself. No image or
sound exists except some panoramas, whose size matters for how far they scroll. Real games
miss files too. Every 25th game has a screen of 416x288. Some games have maps smaller than
the screen, begin with an empty party, have encounters, or miss a map in the map tree.

Left out because other parts of the engine are needed: menus, saving and loading, shops,
name input, battles, game over, title screen, exit, patches. Commands that switch the
access to a menu or prepare a battle are in. A party without a living member ends the
game, so most games keep the first actor out of danger. The walks that get there or into
a battle anyway end before it; `trim` writes the frame into scenario_ends.json. Whoever
changes what the games contain has to remove the entry "random" from that file, make the
games, run them with the original and call `trim`.

Also left out because the original goes wrong there (look for "original" below): a party
that changes the map in the middle of a parallel event or by trading places with a
vehicle, a map tree with a circle, two maps that send the party to each other within one
frame. Run the original with a memory limit (ulimit -v 4000000) after changing the games.
"""

import argparse
import collections
import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path
from xml.sax.saxutils import escape

import scenarios

KINDS = ["2k3e", "2k3", "2k3e", "2k3", "2k", "2k3e", "2k3", "2ke", "2k3", "2k3e", "2k3old", "2k150"]
ENCODINGS = ["1252", "932", "1252", "949", "1252", "1252", "932"]
SWITCHES = 80  # 1-50 for everything, 51-80 for pages that switch themselves off
VARIABLES = 50  # for everything, higher ones count loops and recursions
ACTORS, CLASSES, SKILLS, ITEMS, STATES = 8, 4, 16, 24, 8
TERRAINS, ATTRIBUTES, ANIMATIONS, CHIPSETS, COMMON = 8, 6, 5, 3, 14
FRAMES = 700
LONG_FRAMES = 2500
PANORAMAS = [("sky1", "png", 320, 240), ("sky2", "png", 640, 480), ("sky3", "bmp", 160, 160),
             ("sky4", "xyz", 400, 200), ("sky5", "png", 80, 80),
             # Not possible in RPG Maker, so the engine shows a replacement of 640x480: too many colours, broken file
             ("sky6", "png24", 200, 300), ("sky7", "broken", 320, 240)]
PLAYER, BOAT, SHIP, AIRSHIP, THIS_EVENT = 10001, 10002, 10003, 10004, 10005
# A walk may press these. Menus are switched off in these games, so CANCEL opens none.
BUTTONS = ["SHIFT", "CANCEL", *(f"N{i}" for i in range(10)), "PLUS", "MINUS", "MULTIPLY", "DIVIDE", "PERIOD"]


class Random:
    """SplitMix64. Python's own generator may change its functions between versions."""

    def __init__(self, *seed):
        text = " ".join(map(str, seed)).encode()
        self.state = int.from_bytes(hashlib.sha256(text).digest()[:8], "little")

    def bits(self):
        self.state = (self.state + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def below(self, n):
        return self.bits() % n

    def between(self, low, high):
        """low and high are both possible"""
        return low + self.below(high - low + 1)

    def percent(self, n):
        return self.below(100) < n

    def pick(self, items):
        return items[self.below(len(items))]

    def weighted(self, pairs):
        """pairs: [(weight, item), ...]"""
        number = self.below(sum(w for w, _ in pairs))
        for weight, item in pairs:
            if number < weight:
                return item
            number -= weight
        raise AssertionError


# ---------------------------------------------------------------- XML and images


def value(v):
    if isinstance(v, bool):
        return "T" if v else "F"
    if isinstance(v, (list, tuple)):
        return "".join(v) if v and isinstance(v[0], str) else " ".join(value(x) for x in v)
    return str(v)


class Text(str):
    """Text of the game, everything else in a field is XML already"""


def struct_xml(name, fields, number=None):
    out = [f'<{name} id="{number:04}">' if number else f"<{name}>"]
    for key, v in fields.items():
        out.append(f"<{key}>{escape(v) if isinstance(v, Text) else value(v)}</{key}>")
    out.append(f"</{name}>\n")
    return "".join(out)


def loudness(rng):
    """volume, tempo, balance. A few games use values that the editor does not offer"""
    if rng.percent(4):
        return rng.pick([-5, 30, 150]), rng.pick([0, 100, 500]), rng.pick([-1, 50, 200])
    return rng.between(0, 100), rng.between(50, 150), rng.between(0, 100)


def sound(rng, music=False):
    fields = {"name": Text(rng.weighted([(6, f"sound{rng.below(4)}"), (2, "(OFF)"), (1, "")]))}
    if music:
        fields["fadein"] = rng.weighted([(20, rng.below(3) * 500), (1, 20000)])
    fields["volume"], fields["tempo"], fields["balance"] = loudness(rng)
    return struct_xml("Music" if music else "Sound", fields)


def stored(data):
    """A zlib stream without compression: the same bytes with every zlib version."""
    out = [b"\x78\x01"]
    for start in range(0, len(data), 65535):
        block = data[start:start + 65535]
        out.append(struct.pack("<BHH", start + 65535 >= len(data), len(block), len(block) ^ 0xFFFF) + block)
    return b"".join(out) + struct.pack(">I", zlib.adler32(data))


def image(kind, width, height):
    """An image with 256 colours or, for png24, without a palette. Only its size matters."""
    if kind == "broken":
        return b"This is no image."
    palette = b"".join(bytes((i, 255 - i, i // 2)) for i in range(256))
    rows = [bytes((x // 8 + y // 8) & 255 for x in range(width)) for y in range(height)]
    if kind == "xyz":
        return b"XYZ1" + struct.pack("<HH", width, height) + stored(palette + b"".join(rows))
    if kind == "bmp":
        line = b"\0" * (-width % 4)
        pixels = b"".join(row + line for row in reversed(rows))
        colours = b"".join(palette[i + 2:i + 3] + palette[i + 1:i + 2] + palette[i:i + 1] + b"\0" for i in range(0, 768, 3))
        start = 14 + 40 + len(colours)
        return (b"BM" + struct.pack("<IHHI", start + len(pixels), 0, 0, start)
                + struct.pack("<IiiHHIIiiII", 40, width, height, 1, 8, 0, len(pixels), 0, 0, 256, 0) + colours + pixels)

    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    if kind == "png24":
        header, rows = chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)), [row * 3 for row in rows]
    else:
        header = chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 3, 0, 0, 0)) + chunk(b"PLTE", palette)
    return b"\x89PNG\r\n\x1a\n" + header + chunk(b"IDAT", stored(b"".join(b"\0" + row for row in rows))) + chunk(b"IEND", b"")


# ---------------------------------------------------------------- words and numbers

WORDS = {
    "1252": ["Hello", "a", "The hero", "of", "gold!", "What?", "(...)", "100%", "Ärger", "déjà", "stone", "I", "key,", "end."],
    "932": ["勇者", "は", "を手に入れた。", "「はい」", "ﾊﾟﾜｰ", "test", "……", "扉", "が開いた", "1２3", "！"],
    "949": ["용사", "는", "문을 열었다.", "안녕!", "test", "……", "열쇠", "아이템을", "100원", "?"],
}


class Game:
    """What all parts of one game share"""

    def __init__(self, number):
        self.number = number
        rng = self.rng = Random("game", number)
        self.kind = KINDS[number % len(KINDS)]
        self.is_2k3 = self.kind.startswith("2k3")
        self.encoding = ENCODINGS[number // 3 % len(ENCODINGS)]
        self.safe = not rng.percent(12)  # keeps actor 1 alive and in the party
        self.empty_party = rng.percent(8)  # like games with an intro before the hero joins
        self.encounters = rng.percent(15)
        self.free_page_switch = 51
        self.counters = 0
        self.chipsets = [self.chipset() for _ in range(CHIPSETS)]
        self.maps = []
        for map_id in range(1, 4):
            big = rng.percent(30)
            width, height = (rng.between(30, 60), rng.between(24, 50)) if big else (rng.between(20, 26), rng.between(15, 20))
            if rng.percent(6):
                width, height = rng.between(8, 22), rng.between(6, 14)  # smaller than the screen
            events = {}
            event_id = 0
            for _ in range(rng.between(8, 24)):
                event_id += 1 if rng.percent(85) else rng.between(2, 9)  # deleted events leave gaps
                events[event_id] = (rng.below(width), rng.below(height))
            self.maps.append({"id": map_id, "width": width, "height": height, "scroll": rng.weighted([(5, 0), (1, 1), (1, 2), (2, 3)]),
                              "events": events, "pages": {e: rng.weighted([(5, 1), (3, 2), (2, 3)]) for e in events},
                              "chipset": rng.between(1, CHIPSETS)})
            self.draw(self.maps[-1])
        # Graphics of the actors: what an event can set back to
        self.looks = {i: (self.charset(), rng.below(8), rng.percent(10), rng.below(16)) for i in range(1, ACTORS + 1)}
        self.places = [self.start_place(m) for m in self.maps]
        self.vehicle_near = 0  # vehicle that waits in front of the party at the start, or under it (airship)
        if rng.percent(60):
            self.vehicle_near = rng.between(BOAT, AIRSHIP)
            self.places[0] = self.start_place(self.maps[0], beside_event=False)
        self.common_triggers = {i: rng.weighted([(4, 5), (4, 4), (1, 3)]) for i in range(3, COMMON + 1)}

    def chipset(self):
        """Passability of the lower and upper tiles, terrains"""
        rng = self.rng

        def passable(count, upper):
            # 1 down, 2 left, 4 right, 8 up, 16 above the characters, 32 wall, 64 counter
            result = []
            for _ in range(count):
                flags = rng.weighted([(12, 15), (2, 0), (2, rng.below(16)), (1, 0x40), (1, 0x4F)])
                if upper or rng.percent(15):
                    flags |= rng.weighted([(4, 0x10), (1, 0)])
                if not upper and rng.percent(5):
                    flags |= 0x20
                result.append(flags)
            return result

        lower, upper = passable(162, False), passable(144, True)
        upper[0] = 0x1F  # the empty tile
        lower[rng.between(18, 161)] = 15
        terrains = [rng.weighted([(4, 1), (5, rng.between(1, TERRAINS)), (1, rng.pick([0, 40]) if rng.percent(10) else 2)]) for _ in range(162)]
        return lower, upper, terrains

    def draw(self, map_info):
        """The tiles, as entries of the passability table"""
        rng = self.rng
        width, height = map_info["width"], map_info["height"]
        passable = self.chipsets[map_info["chipset"] - 1][0]
        open_tiles = [i for i in range(18, 162) if passable[i] == 15]
        # Most of the map is open, so that there is room to walk
        chips = [rng.pick(open_tiles) for _ in range(3)] + [rng.below(162) for _ in range(5)]
        lower = [chips[0]] * (width * height)
        upper = [0] * (width * height)
        for _ in range(rng.between(4, 12)):
            chip, x0, y0 = rng.pick(chips), rng.below(width), rng.below(height)
            for y in range(y0, min(height, y0 + rng.between(1, 6))):
                for x in range(x0, min(width, x0 + rng.between(1, 8))):
                    lower[y * width + x] = chip
        for _ in range(width * height // 14):
            upper[rng.below(width * height)] = rng.below(144)
        map_info.update(lower=lower, upper=upper, palette=[max(0, c - 18) for c in chips])

    def is_open(self, map_info, x, y):
        if not (0 <= x < map_info["width"] and 0 <= y < map_info["height"]):
            return False
        at = y * map_info["width"] + x
        lower, upper, _ = self.chipsets[map_info["chipset"] - 1]
        return lower[map_info["lower"][at]] & 0x2F == 15 and upper[map_info["upper"][at]] & 15 == 15 and (x, y) not in map_info["events"].values()

    def start_place(self, map_info, beside_event=True):
        """Map, a free place next to an event or next to another free place, button that turns the party to it"""
        sides = ((0, 1, "UP"), (1, 0, "LEFT"), (-1, 0, "RIGHT"), (0, -1, "DOWN"))
        if beside_event:
            goals = list(map_info["events"].values())
        else:
            goals = [(x, y) for y in range(map_info["height"]) for x in range(map_info["width"]) if self.is_open(map_info, x, y)]
        places = [(map_info["id"], x + dx, y + dy, button) for x, y in goals for dx, dy, button in sides if self.is_open(map_info, x + dx, y + dy)]
        return self.rng.pick(places) if places else (map_info["id"], 0, 0, "RIGHT")

    # ------------------------------------------------ words

    def words(self, low=1, high=4):
        return " ".join(self.rng.pick(WORDS[self.encoding]) for _ in range(self.rng.between(low, high)))

    def name(self):
        return Text(self.words(1, 2) if self.rng.percent(85) else "")

    def message(self, codes=55):
        """A line of a message with control codes"""
        rng = self.rng
        out = []
        for _ in range(rng.between(0, 5)):
            out.append(rng.pick(WORDS[self.encoding]))
            if rng.percent(codes):
                n = rng.weighted([(8, rng.between(0, 9)), (2, rng.between(10, 60)), (1, 999)])
                out.append(rng.pick([
                    f"\\c[{n}]", f"\\s[{n}]", f"\\n[{n}]", f"\\v[{n}]", f"\\C[{n}]", f"\\N[{n}]", f"\\V[{n}]", f"\\S[{n}]",
                    f"\\v[\\v[{n}]]", f"\\n[\\v[{n}]]", f"\\c[\\v[{n}]]", f"\\s[\\v[{n}]]", "\\n[0]", "\\$", "\\!", "\\!",
                    f"\\v[1\\v[{n}]]", f"\\c[1\\v[{n}]]", "\\.", "\\|", "\\^", "\\>", "\\<", "\\_", "\\\\", "\\x", "\\c", "\\v[", "\\c[]", "\\s[25]", "$A", "$z",
                    "\\>" + self.words() + "\\<", "\\",
                ]))
            if rng.percent(60):
                out.append(" ")
        return ("\\$" if rng.percent(3) else "") + "".join(out)

    # ------------------------------------------------ numbers

    def switch(self):
        return self.rng.between(1, 50)

    def variable(self):
        return self.rng.between(1, 50)

    def small(self):
        return self.rng.between(0, 9)

    def amount(self):
        rng = self.rng
        return rng.weighted([(10, rng.between(0, 30)), (4, rng.between(31, 999)), (2, -rng.between(1, 50)), (1, 0),
                             (1, rng.pick([99999, 999999, 9999999, 32767, 65536, -9999999]))])

    def actor(self):
        rng = self.rng
        return rng.weighted([(20, rng.between(1, ACTORS)), (1, rng.pick([0, ACTORS + 1, 99]))])

    def endangered_actor(self):
        """Somebody who may die or leave without ending the game"""
        if self.empty_party:
            return 0  # nobody: whoever joins may be alone
        return self.rng.between(2, ACTORS) if self.safe else self.rng.between(1, ACTORS)

    def item(self):
        return self.rng.weighted([(20, self.rng.between(1, ITEMS)), (1, self.rng.pick([0, ITEMS + 1, 500]))])

    def seconds10(self):
        """tenths of a second"""
        return self.rng.weighted([(8, self.rng.between(0, 8)), (2, self.rng.between(9, 30)), (1, 0)])

    def colour(self):
        return self.rng.weighted([(5, self.rng.between(0, 200)), (2, 100), (1, 0), (1, 255)])

    def charset(self):
        return Text(self.rng.weighted([(6, f"chara{self.rng.below(5)}"), (1, "")]))


# ---------------------------------------------------------------- move routes


def move_command(game):
    """(code, string, a, b, c)"""
    rng = game.rng
    code = rng.weighted([(8, rng.between(0, 3)), (4, rng.between(4, 11)), (4, rng.between(12, 22)), (2, 23), (12, rng.between(24, 41))])
    if code in (32, 33):
        return code, "", rng.weighted([(6, game.switch()), (1, 200)]), 0, 0
    if code == 34:
        return code, game.charset(), rng.below(8), 0, 0
    if code == 35:
        return code, rng.pick(["sound1", "(OFF)", ""]), rng.between(0, 100), rng.between(50, 150), rng.between(0, 100)
    return code, "", 0, 0, 0


def move_commands(game, high=9):
    rng = game.rng
    result = [move_command(game) for _ in range(rng.between(1, high))]
    if rng.percent(20):
        # A jump: all steps between the two commands become one
        jump = [(rng.pick([0, 1, 2, 3, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 14, 17, 21]), "", 0, 0, 0) for _ in range(rng.between(0, 4))]
        at = rng.below(len(result) + 1)
        result[at:at] = [(24, "", 0, 0, 0), *jump] + ([(25, "", 0, 0, 0)] if rng.percent(90) else [])
    return result


def move_route_xml(game, commands, repeat, skippable):
    body = "".join(struct_xml("MoveCommand", {"command_id": code, "parameter_string": Text(string), "parameter_a": a, "parameter_b": b,
                                              "parameter_c": c}) for code, string, a, b, c in commands)
    return struct_xml("MoveRoute", {"move_commands": body, "repeat": repeat, "skippable": skippable})


def move_route_numbers(commands):
    """The route as numbers of the event command 11330"""

    def groups(number):
        """7 bits each, the highest bit says that more follow"""
        return ([number >> 7 | 0x80] if number > 127 else []) + [number & 0x7F]

    out = []
    for code, string, a, b, c in commands:
        out.append(code)
        if code in (32, 33):
            out += groups(a)
        elif code in (34, 35):
            out += [len(string), *string.encode("ascii")]
            for number in [a] if code == 34 else [a, b, c]:
                out += groups(number)
    return out


# ---------------------------------------------------------------- event commands


class Script:
    """A random list of event commands"""

    def __init__(self, game, map_info=None, event_id=0, trigger=0, common_id=0):
        self.game = game
        self.rng = game.rng
        self.map = map_info
        self.event_id = event_id
        self.automatic = trigger == 3
        self.parallel = trigger == 4
        self.common_id = common_id
        self.out = []
        self.indent = 0
        self.labels = 0
        self.stops = False  # keeps the party from walking

    def add(self, code, *parameters, string=""):
        if code in (10110, 10140, 10150, 10730) or (code == 11330 and PLAYER <= parameters[0] <= AIRSHIP) or (code == 11610 and parameters[1]):
            self.stops = True
        self.out.append((code, self.indent, string, parameters))

    def xml(self):
        return "".join(f"<EventCommand><code>{code}</code><indent>{indent}</indent><string>{escape(string)}</string>"
                       f"<parameters>{' '.join(map(str, parameters))}</parameters></EventCommand>\n"
                       for code, indent, string, parameters in self.out)

    def write(self, low, high):
        """A block of random commands"""
        for _ in range(self.rng.between(low, high)):
            choice = self.rng.weighted(COMMANDS_2K3E if self.game.kind == "2k3e" else COMMANDS_2K3 if self.game.is_2k3 else COMMANDS_2K)
            if self.indent >= 5 and choice in NESTING:
                choice = Script.wait
            if self.parallel and choice in TALKING and self.rng.percent(65):
                choice = Script.move  # messages that come by themselves would keep the party from walking
            choice(self)

    def inside(self, low=0, high=3):
        """The commands of a branch: one step further in, with the empty command at the end"""
        self.indent += 1
        self.write(low, high)
        self.add(10)
        self.indent -= 1

    # ------------------------------------------------ values

    def counter(self):
        """A variable that nothing else changes"""
        self.game.counters += 1
        return VARIABLES + self.game.counters

    def target(self, danger=False):
        """Who: [0 party, 1 actor, 2 actor of a variable], id"""
        game, rng = self.game, self.rng
        if danger and game.safe:
            return 1, game.endangered_actor()
        return rng.weighted([(4, (0, 0)), (6, (1, game.actor())), (2, (2, game.variable()))])

    def operand(self, small=False):
        """[0 number, 1 variable], value"""
        game = self.game
        if self.rng.percent(70):
            return 0, game.small() if small else game.amount()
        return 1, game.variable()

    def character(self, with_vehicles=True):
        rng = self.rng
        events = list(self.map["events"]) if self.map else list(range(1, 9))
        return rng.weighted([(4, PLAYER), (5, THIS_EVENT), (5, rng.pick(events)), (2 if with_vehicles else 0, rng.between(BOAT, AIRSHIP)),
                             (1, rng.pick([0, 99]))])

    def place(self, map_info=None):
        map_info = map_info or self.map or self.game.maps[0]
        return self.rng.below(map_info["width"]), self.rng.below(map_info["height"])

    def any_place(self):
        """map id, x, y"""
        map_info = self.rng.pick(self.game.maps)
        return (map_info["id"], *self.place(map_info))

    def wait_flag(self):
        return int(self.rng.percent(30))

    def music(self):
        rng = self.rng
        return rng.weighted([(6, f"music{rng.below(4)}"), (2, "(OFF)"), (1, "")])

    # ------------------------------------------------ messages

    def text(self):
        game, rng = self.game, self.rng
        self.add(10110, string=game.message())
        for _ in range(rng.weighted([(3, 0), (3, 1), (2, 2), (2, 3)])):
            self.add(20110, string=game.message())

    def text_options(self):
        rng = self.rng
        self.add(10120, rng.below(2), rng.below(3), rng.below(2), rng.below(2))

    def face(self):
        rng = self.rng
        self.add(10130, rng.below(16), rng.below(2), rng.below(2), string=rng.weighted([(3, "face1"), (2, "")]))

    def choice(self):
        game, rng = self.game, self.rng
        if rng.percent(60):
            self.text()
        count = rng.between(1, 4)
        cancel = rng.below(count + 2)
        if cancel == count + 1:
            cancel = 5  # an own branch
        names = [game.message(30).replace("/", "") for _ in range(count)]
        self.add(10140, cancel, string="/".join(names))
        for i, name in enumerate(names):
            self.add(20140, i, string=name)
            self.inside()
        if cancel == 5:
            self.add(20140, 4)
            self.inside()
        self.add(20141)

    def number_input(self):
        if self.rng.percent(30):
            self.face()
        if self.rng.percent(60):
            self.text()
        self.add(10150, self.rng.between(1, 7 if self.game.is_2k3 else 6), self.game.variable())

    def inn(self):
        rng = self.rng
        handlers = rng.below(2)
        self.add(10730, rng.below(2), rng.weighted([(2, 0), (3, rng.between(1, 200)), (1, 99999)]), handlers)
        if handlers:
            self.add(20730)
            self.inside()
            self.add(20731)
            self.inside()
            self.add(20732)

    # ------------------------------------------------ switches, variables, timers

    def switches(self):
        game, rng = self.game, self.rng
        mode = rng.weighted([(6, 0), (2, 1), (2, 2)])
        a = game.switch()
        b = min(50, a + rng.below(8)) if mode == 1 else a
        if rng.percent(1):  # more than the database has: the list grows
            a = rng.between(200, 220)
            b = a + rng.below(8) if mode == 1 else a
        self.add(10210, mode, a, b, rng.below(3))

    def variables(self):
        game, rng = self.game, self.rng
        mode = rng.weighted([(6, 0), (2, 1), (2, 2)])
        a = game.variable()
        b = min(50, a + rng.below(8)) if mode == 1 else a
        if rng.percent(1):  # more than the database has: the list grows
            a = rng.between(900, 920)
            b = a + rng.below(8) if mode == 1 else a
        operation = rng.weighted([(5, 0), (4, 1), (2, 2), (1, 3), (1, 4), (1, 5)])
        operand = rng.weighted([(6, 0), (3, 1), (2, 2), (3, 3), (2, 4), (4, 5), (4, 6), (3, 7), (1, 8)])
        p6 = 0
        if operand == 0:
            p5 = game.amount()
        elif operand in (1, 2):
            p5 = game.variable()
        elif operand == 3:
            p5 = rng.between(-5, 20)
            p6 = p5 + rng.weighted([(8, rng.below(50)), (1, 0), (1, -rng.below(9))])
        elif operand == 4:
            p5, p6 = game.item(), rng.below(2)
        elif operand == 5:
            p5, p6 = game.actor(), rng.below(15)
        elif operand == 6:
            p5, p6 = self.character(), rng.below(7)
        elif operand == 7:
            p5 = rng.below(10 if game.is_2k3 else 9)
        else:
            p5, p6 = rng.below(8), rng.below(8)
        self.add(10220, mode, a, b, operation, operand, p5, p6)

    def timer(self):
        rng = self.rng
        self.add(10230, rng.weighted([(5, 0), (4, 1), (1, 2)]), *self.operand(small=True), rng.below(2), rng.below(2),
                 *([rng.below(2)] if self.game.is_2k3 else []))

    # ------------------------------------------------ party and actors

    def gold(self):
        self.add(10310, self.rng.below(2), *self.operand())

    def items(self):
        item = (0, self.game.item()) if self.rng.percent(80) else (1, self.game.variable())
        self.add(10320, self.rng.below(2), *item, *self.operand(small=self.rng.percent(80)))

    def party(self):
        game, rng = self.game, self.rng
        if rng.percent(60):
            self.add(10330, 0, 0, game.actor())
        elif game.safe:
            self.add(10330, 1, 0, game.endangered_actor())
        else:
            self.add(10330, rng.below(2), *rng.pick([(0, game.actor()), (1, game.variable())]))

    def experience(self):
        self.add(10410, *self.target(), self.rng.below(2), *self.operand(), self.wait_flag())

    def level(self):
        self.add(10420, *self.target(), self.rng.below(2), *self.operand(small=True), self.wait_flag())

    def parameter(self):
        self.add(10430, *self.target(), self.rng.below(2), self.rng.below(6), *self.operand())

    def skill(self):
        rng = self.rng
        skill = rng.weighted([(6, (0, rng.between(1, SKILLS))), (2, (1, self.game.variable())), (1, (0, 77))])
        self.add(10440, *self.target(), int(rng.percent(35)), *skill)

    def equipment(self):
        rng = self.rng
        if rng.percent(75):
            # Mostly something that can be worn, see item_xml
            item = rng.weighted([(3, (0, rng.between(2, 6) + 11 * rng.below(2))), (2, (0, rng.between(1, ITEMS))), (1, (1, self.game.variable()))])
            self.add(10450, *self.target(), 0, *item)
        else:
            self.add(10450, *self.target(), 1, rng.below(6), 0)

    def hp(self):
        rng = self.rng
        if rng.percent(50):
            self.add(10460, *self.target(), 0, *self.operand(), 0)
        elif rng.percent(80):
            self.add(10460, *self.target(), 1, *self.operand(), 0)
        else:
            self.add(10460, *self.target(danger=True), 1, *self.operand(), 1)

    def sp(self):
        self.add(10470, *self.target(), self.rng.below(2), *self.operand())

    def state(self):
        rng = self.rng
        if rng.percent(12):
            self.add(10480, *self.target(danger=True), rng.below(2), 1)
        else:
            self.add(10480, *self.target(), int(rng.percent(40)), rng.weighted([(20, rng.between(2, STATES)), (1, 0), (1, STATES + 1)]))

    def heal(self):
        self.add(10490, *self.target())

    def attack(self):
        rng = self.rng
        self.add(10500, *self.target(danger=True), rng.between(0, 300), rng.between(0, 100), rng.between(0, 100), rng.below(11),
                 rng.below(2), self.game.variable())

    def actor_name(self):
        self.add(self.rng.pick([10610, 10620]), self.game.actor(), string=self.game.name())

    def actor_graphic(self):
        rng = self.rng
        actor = self.game.actor()
        if actor in self.game.looks and rng.percent(25):
            charset, index, transparent, face = self.game.looks[actor]
            self.add(10630, actor, index, int(transparent), string=charset)
            self.add(10640, actor, face, string="face1")
        elif rng.percent(60):
            self.add(10630, actor, rng.below(8), rng.below(2), string=self.game.charset())
        else:
            self.add(10640, actor, rng.below(16), string=rng.pick(["face1", "face2", ""]))

    def actor_class(self):
        rng = self.rng
        klass = rng.weighted([(8, rng.between(1, CLASSES)), (2, 0), (1, 50)])
        self.add(1008, *self.target(), klass, rng.below(2), rng.below(3), rng.below(4), self.wait_flag())

    def battle_command(self):
        rng = self.rng
        self.add(1009, *self.target(), rng.weighted([(7, rng.between(1, 7)), (2, 0), (1, 40)]), rng.below(2))

    # ------------------------------------------------ system

    def system_sound(self):
        rng = self.rng
        kind = rng.below(5)
        if kind == 0:
            self.add(10660, rng.below(7), rng.below(3) * 1000, *loudness(rng), string=self.music())
        elif kind == 1:
            self.add(10670, rng.below(12), *loudness(rng), string=rng.pick(["sound1", "(OFF)", ""]))
        elif kind == 2:
            self.add(10680, rng.below(2), rng.below(2), string=rng.pick(["system1", "system2", ""]))
        elif kind == 3:
            self.add(10690, rng.below(6), rng.weighted([(20, rng.between(-1, 20)), (1, 30)]))
        else:
            self.add(10650, rng.weighted([(20, rng.below(3)), (1, 3)]), rng.below(8), string=self.game.charset())

    def access(self):
        """Access to saving, teleport, escape and the menu, and the goals of teleport and escape"""
        rng = self.rng
        kind = rng.below(6)
        if kind < 3:
            self.add([11820, 11840, 11930][kind], rng.below(2))
        elif kind == 3:
            self.add(11960, 1)
            self.add(11960, 0)  # so that CANCEL opens no menu
        elif kind == 4:
            self.add(11810, rng.below(2), *self.any_place(), rng.below(2), self.game.switch())
        else:
            self.add(11830, *self.any_place(), rng.below(2), self.game.switch())

    def music_or_sound(self):
        rng = self.rng
        kind = rng.below(6)
        if kind < 2:
            self.add(11510, rng.below(3) * 1000, *loudness(rng), string=self.music())
        elif kind == 2:
            self.add(11520, rng.below(5) * 1000)
        elif kind == 3:
            self.add(11530)
        elif kind == 4:
            self.add(11540)
        else:
            self.add(11550, *loudness(rng), string=rng.pick(["sound1", "(OFF)", ""]))

    def movie(self):
        self.add(11560, 0, 0, 0, 320, 240, string="movie1")

    def battle_mode(self):
        self.add(5003)

    # ------------------------------------------------ places

    def teleport(self):
        rng, game = self.rng, self.game
        kind = rng.weighted([(5, 0), (2, 1), (2, 2)])
        a = rng.between(1, 48)
        if self.parallel or self.common_id:
            # Two maps that send the party to each other within one frame make the original call itself
            # until the stack is full
            self.wait_a_moment()
        if kind == 0:
            self.add(10810, *self.any_place(), *([rng.below(5)] if game.is_2k3 else []))
        elif kind == 1:
            self.add(10820, a, a + 1, a + 2)
            if rng.percent(60):
                self.write(0, 2)
                self.wait_a_moment()
                self.add(10830, a, a + 1, a + 2)
        else:
            map_id, x, y = self.any_place()
            for variable, number in ((a, map_id), (a + 1, x), (a + 2, y)):
                self.add(10220, 0, variable, variable, 0, 0, number, 0)
            self.add(10830, a, a + 1, a + 2)

    def vehicle(self):
        rng = self.rng
        kind = rng.weighted([(2, 0), (3, 1), (5, 2)])
        if kind == 0:
            self.add(10840)
        elif kind == 1:
            # Brings a vehicle to the party and lets the party get on it
            vehicle, a = rng.below(3), rng.between(1, 48)
            for i, what in enumerate((0, 1, 2)):
                self.add(10220, 0, a + i, a + i, 0, 6, PLAYER, what)
            if vehicle != 2:
                self.add(11330, PLAYER, 8, 0, 1, 14)  # looks down
                self.count(a + 2)
            self.add(10850, vehicle, 1, a, a + 1, a + 2)
            self.add(11410, rng.below(4))
            self.add(10840)
            if rng.percent(40) and (self.common_id or not self.parallel):
                # The vehicle goes to another place, most of the time with the party in it
                self.add(11410, rng.between(8, 15))
                self.add(10850, vehicle, 0, *self.any_place())
        else:
            vehicle = rng.below(3)
            # When the party is in the vehicle, it goes along. Leaving the map this way in the middle of a
            # parallel event makes the original read memory that is free already.
            if rng.percent(4):
                self.add(10850, 5, 0, *self.any_place())  # no such vehicle
            elif self.common_id:
                self.add(12010, 7, vehicle, 0, 0, 0, 1)
                self.add(22010)
                self.indent += 1
                self.add(10850, vehicle, 0, *self.any_place())
                self.add(10)
                self.indent -= 1
                self.add(22011)
            elif self.automatic or self.parallel or rng.percent(60):
                self.add(10850, -1 if rng.percent(15) else vehicle, 0, self.map["id"], *self.place())  # -1: the party
            else:
                # With -1 the party goes to the other map in the middle of the event and without a transition
                self.add(10850, -1 if rng.percent(35) else vehicle, 0, *self.any_place())

    def event_place(self):
        rng = self.rng
        x, y = self.place()
        if rng.percent(60):
            self.add(10860, self.character(), 0, x, y, *([rng.below(5)] if self.game.is_2k3 and rng.percent(70) else []))
        elif rng.percent(50):
            a = rng.between(1, 49)
            self.add(10220, 0, a, a, 0, 0, x, 0)
            self.add(10220, 0, a + 1, a + 1, 0, 0, y, 0)
            self.add(10860, self.character(), 1, a, a + 1)
        else:
            one, other = self.character(), self.character()
            if PLAYER in (one, other):
                # A vehicle can be on another map. The party would go there in the middle of the event, and the
                # original goes on with memory that is free already.
                one, other = PLAYER, self.character(with_vehicles=False)
            self.add(10870, one, other)

    def terrain_or_event_id(self):
        rng = self.rng
        code = rng.pick([10910, 10920])
        if rng.percent(70):
            place = self.place()
            if rng.percent(40) and self.map:
                place = rng.pick(list(self.map["events"].values()))
            self.add(code, 0, *place, self.game.variable())
        else:
            self.add(code, 1, self.game.variable(), self.game.variable(), self.game.variable())

    # ------------------------------------------------ screen

    def transition(self):
        rng = self.rng
        kinds = [(8, rng.between(-1, 19)), (3, 20)]
        if self.parallel or self.common_id:
            self.add(11410, 20)  # the time of the game stands still during a transition
        self.add(11010, rng.weighted(kinds))
        if rng.percent(85):
            self.write(0, 2)
            self.add(11020, rng.weighted(kinds))

    def screen(self):
        rng = self.rng
        kind = rng.weighted([(3, 0), (3, 1), (3, 2), (2, 3), (3, 4)])
        mode = [rng.weighted([(3, 0), (1, 1), (1, 2)])] if self.game.is_2k3 else []
        if kind == 0:
            self.add(11030, *(self.game.colour() for _ in range(4)), self.game.seconds10(), self.wait_flag())
        elif kind == 1:
            self.add(11040, *(rng.between(0, 31) for _ in range(4)), self.game.seconds10(), self.wait_flag(), *mode)
        elif kind == 2:
            self.add(11050, rng.between(0, 9), rng.between(0, 9), self.game.seconds10(), self.wait_flag(), *mode)
        elif kind == 3:
            self.add(11070, rng.below(5), rng.below(3))
        else:
            self.add(11060, rng.weighted([(1, 0), (2, 1), (5, 2), (2, 3)]), rng.below(4), rng.between(0, 12), rng.between(1, 6), self.wait_flag())

    def picture_id(self):
        rng = self.rng
        highest = 20 if self.game.kind == "2k" else 40 if self.game.kind == "2k3old" else 50
        return rng.weighted([(8, rng.between(1, 5)), (2, rng.between(6, highest)), (1, 200 if self.game.kind == "2k3e" else 1)])

    def picture_values(self, number):
        """id, place, zoom, transparency, colours, effect: what showing and moving have in common"""
        rng, game = self.rng, self.game
        place = (0, rng.between(-50, 400), rng.between(-50, 300)) if rng.percent(75) else (1, game.variable(), game.variable())
        effect = rng.below(3)
        return [number, *place, rng.below(2), rng.weighted([(3, 100), (3, rng.between(0, 300)), (1, 2500)]),
                rng.weighted([(3, 0), (3, rng.between(0, 100)), (1, 120)]), rng.below(2), *(game.colour() for _ in range(4)),
                effect, rng.between(0, 10) if effect else rng.pick([0, 7])]

    def picture(self):
        """A picture is shown and often moved later, moved or erased"""
        kind = self.rng.weighted([(4, 0), (4, 1), (2, 2)])
        number = self.picture_id()
        self.picture_command(kind, number)
        if kind == 0:
            while self.rng.percent(45):
                self.wait_a_moment()
                self.picture_command(1, number)

    def picture_command(self, kind, number):
        rng, game = self.rng, self.game
        english = game.kind == "2k3e" and rng.percent(75)
        if kind == 0:
            values = self.picture_values(number)
            name = rng.weighted([(6, f"picture{rng.below(5)}"), (1, ""), (3, "digits0012")])
            if game.is_2k3:
                values.append(rng.between(0, 100))
            if english:
                self.set_positive(values[0])
                values += [0, 0, int(rng.percent(15)), rng.between(1, 5), rng.pick([0, 0, game.variable()]), int(rng.percent(15)),
                           int(rng.percent(15)), *self.sheet(), rng.between(0, 9), rng.between(0, 9), rng.pick([0, 1, 2, 3, 16, 32, 64, 97])]
            self.add(11110, *values, string=name)
        elif kind == 1:
            values = [*self.picture_values(number), game.seconds10(), self.wait_flag()]
            if game.is_2k3:
                values.append(rng.between(0, 100))
            if english:
                values += [0, 0, 0, int(rng.percent(15)), int(rng.percent(15))]
                values[17] = 0
            self.add(11120, *values)
        elif english:
            self.add(11130, number, rng.pick([0, 2, 2]), number + rng.below(6))
        else:
            self.add(11130, number)

    def set_positive(self, variable):
        """Pictures with the number of a variable need a valid number there"""
        self.add(10220, 0, variable, variable, 0, 0, self.rng.between(1, 30), 0)

    def sheet(self):
        """columns, rows, [0 frame, 1 frame of a variable, 2 animation], frame or speed, play once"""
        rng = self.rng
        if rng.percent(45):
            return 0, 0, 0, 0, 0
        columns, rows = rng.between(1, 6), rng.between(1, 4)
        kind = rng.below(3)
        return (columns, rows, kind, rng.between(1, columns * rows + 1) if kind == 0 else self.game.variable() if kind == 1 else rng.between(1, 12),
                rng.below(2))

    def animation(self):
        rng = self.rng
        animation = rng.weighted([(9, rng.between(1, ANIMATIONS)), (1, 60)])
        self.add(11210, animation, self.character(), self.wait_flag(), int(rng.percent(20)))

    def visibility(self):
        self.add(11310, self.rng.below(2))

    def flash_character(self):
        self.add(11320, self.character(), *(self.rng.between(0, 31) for _ in range(4)), self.game.seconds10(), self.wait_flag())

    def panorama(self):
        rng = self.rng
        name = rng.weighted([(5, rng.pick(PANORAMAS)[0]), (1, "missing"), (1, "")])
        self.add(11720, *(rng.below(2) for _ in range(3)), rng.between(-8, 8), rng.below(2), rng.between(-8, 8), string=name)

    def tiles(self):
        rng = self.rng
        kind = rng.weighted([(1, 0), (4, 1), (2, 2)])
        if kind == 0:
            self.add(11710, rng.weighted([(6, rng.between(1, CHIPSETS)), (1, 0), (1, 30)]))
        elif kind == 1:
            self.add(11750, rng.below(2), rng.pick(self.map["palette"]) if self.map and rng.percent(80) else rng.below(144), rng.below(144))
        else:
            self.add(11740, rng.pick([0, 1, 10, 25, 999]))

    # ------------------------------------------------ movement and time

    def move(self):
        rng, game = self.rng, self.game
        numbers = move_route_numbers([] if rng.percent(4) else move_commands(game))
        self.add(11330, self.character(), rng.between(1, 8), int(rng.percent(15)), int(rng.percent(75)), *numbers)
        if rng.percent(10):
            if rng.percent(75):
                self.add(11330, PLAYER, 8, 0, 1, rng.below(4))  # no route of this event blocks the wait then
            self.add(11340)
        elif rng.percent(12):
            self.add(11350)

    def wait_a_moment(self):
        self.add(11410, self.rng.between(1, 5))

    def wait(self):
        rng = self.rng
        if self.game.is_2k3 and rng.percent(12):
            self.add(11410, 0, 1)
        else:
            self.add(11410, rng.weighted([(2, 0), (6, rng.between(1, 6)), (2, rng.between(7, 25))]))

    def keys(self):
        rng, game = self.rng, self.game
        wait = int(rng.percent(35))
        decision = 1 if wait else rng.below(2)
        some = [rng.below(2) for _ in range(9)]
        old = game.kind in ("2k", "2k3old")
        if not game.is_2k3:
            values = [some[0], decision, some[1]] if old or rng.percent(20) else [some[0], decision, *some[1:7]]
        elif old:
            values = [some[0], decision, some[1], some[2], some[3], game.variable(), some[4]]
        elif rng.percent(12):
            values = [some[0], decision, *some[1:7]]  # from a game of RPG Maker 2000
        else:
            values = [some[0], decision, some[1], some[2], some[3], game.variable(), some[4], *some[5:9], some[0]]
        self.add(11610, game.variable(), wait, *values)

    # ------------------------------------------------ flow

    def condition(self):
        """Parameters and text of a conditional branch, without the last one"""
        game, rng = self.game, self.rng
        kind = rng.weighted([(4, 0), (6, 1), (2, 2), (2, 3), (3, 4), (6, 5), (2, 6), (1, 7), (1, 8), (1, 9),
                             (2 if game.is_2k3 else 0, 10), (2 if game.kind == "2k3e" else 0, 11)])
        text = ""
        if kind == 0:
            values = [game.switch(), rng.below(2), 0, 0]
        elif kind == 1:
            values = [game.variable(), *self.operand(small=True), rng.below(6)]
        elif kind in (2, 10):
            values = [rng.between(0, 20), rng.below(2), 0, 0]
        elif kind == 3:
            values = [rng.between(0, 2000), rng.below(2), 0, 0]
        elif kind == 4:
            values = [game.item(), rng.below(2), 0, 0]
        elif kind == 5:
            what = rng.below(7)
            number = [0, 0, rng.between(1, 30), rng.between(0, 500), rng.between(1, SKILLS), rng.between(1, ITEMS), rng.between(1, STATES)][what]
            values = [game.actor(), what, number, 0]
            if what == 1:
                text = rng.pick([game.name(), f"Actor{values[0]}"])
        elif kind == 6:
            values = [self.character(), rng.below(4), 0, 0]
        elif kind == 7:
            values = [rng.weighted([(10, rng.below(3)), (1, 3)]), 0, 0, 0]
        elif kind == 11:
            values = [rng.below(4), 0, 0, 0]  # saved game exists, test play, waits in battle, full screen
        else:
            values = [0, 0, 0, 0]
        return [kind, *values], text

    def branch(self):
        values, text = self.condition()
        other = self.rng.below(2)
        self.add(12010, *values, other, string=text)
        self.inside(1, 3)
        if other:
            self.add(22010)
            self.inside(1, 3)
        self.add(22011)

    def count(self, variable):
        self.add(10220, 0, variable, variable, 1, 0, 1, 0)

    def loop(self):
        rng = self.rng
        counter = self.counter()
        self.add(10220, 0, counter, counter, 0, 0, 0, 0)
        self.add(12210)
        self.indent += 1
        self.count(counter)
        self.write(0, 3)
        if rng.percent(30):
            self.wait()
        self.add(12010, 1, counter, 0, rng.between(1, 6), 1, 0)
        self.indent += 1
        self.add(12220)
        self.add(10)
        self.indent -= 1
        self.add(22011)
        self.write(0, 1)
        self.add(10)
        self.indent -= 1
        self.add(22210)

    def jump(self):
        """Back to a label a few times, forward over some commands, or to a label that does not exist"""
        rng = self.rng
        self.labels += 1
        label = self.labels
        kind = rng.weighted([(4, 0), (4, 1), (1, 2)])
        if kind == 0:
            counter = self.counter()
            self.add(10220, 0, counter, counter, 0, 0, 0, 0)
            self.add(12110, label)
            self.count(counter)
            self.write(0, 2)
            self.add(12010, 1, counter, 0, rng.between(1, 4), 4, 0)
            self.indent += 1
            self.add(12120, label)
            self.add(10)
            self.indent -= 1
            self.add(22011)
        elif kind == 1:
            self.add(12120, label)
            self.write(1, 2)
            self.add(12110, label)
        else:
            self.add(12120, 900 + label)

    def call(self):
        """Common events call only later ones, so the depth has an end"""
        rng = self.rng
        kind = rng.weighted([(5, 0), (3, 1), (2, 2)])
        if kind == 0 or not self.map:
            if self.common_id < COMMON:
                self.add(12330, 0, rng.weighted([(30, rng.between(self.common_id + 1, COMMON)), (1, COMMON + 9)]), 0)
            return
        # Pages of events with a higher id, for the same reason
        later = [e for e in self.map["events"] if e > self.event_id]
        event = rng.pick(later) if later else 99
        page = rng.between(1, self.map["pages"].get(event, 1)) if rng.percent(90) else 7
        if kind == 1:
            self.add(12330, 1, event, page)
        else:
            a = rng.between(1, 49)
            self.add(10220, 0, a, a, 0, 0, event, 0)
            self.add(10220, 0, a + 1, a + 1, 0, 0, page, 0)
            self.add(12330, 2, a, a + 1)

    def finish(self):
        if self.automatic:
            self.add(12320)  # with 12310 it would begin again and again
        elif self.rng.percent(50):
            self.add(12310)
        else:
            self.add(12320)

    def comment(self):
        self.add(12410, string=self.game.words())
        if self.rng.percent(50):
            self.add(22410, string=self.game.words())


# How often which command is chosen. Commands of later stages are missing here.
COMMANDS_2K = [
    (10, Script.text), (3, Script.text_options), (3, Script.face), (4, Script.choice), (2, Script.number_input), (2, Script.inn),
    (6, Script.switches), (12, Script.variables), (3, Script.timer), (3, Script.gold), (5, Script.items), (3, Script.party),
    (3, Script.experience), (3, Script.level), (3, Script.parameter), (3, Script.skill), (4, Script.equipment), (3, Script.hp),
    (2, Script.sp), (3, Script.state), (1, Script.heal), (2, Script.attack), (2, Script.actor_name), (3, Script.actor_graphic),
    (4, Script.system_sound), (4, Script.access), (4, Script.music_or_sound), (1, Script.movie), (4, Script.teleport),
    (3, Script.vehicle), (4, Script.event_place), (3, Script.terrain_or_event_id), (3, Script.transition), (12, Script.screen),
    (12, Script.picture), (4, Script.animation), (2, Script.visibility), (3, Script.flash_character), (3, Script.panorama),
    (3, Script.tiles), (12, Script.move), (8, Script.wait), (4, Script.keys), (10, Script.branch), (4, Script.loop), (3, Script.jump),
    (5, Script.call), (1, Script.finish), (1, Script.comment),
]
COMMANDS_2K3 = COMMANDS_2K + [(4, Script.actor_class), (3, Script.battle_command)]
COMMANDS_2K3E = COMMANDS_2K3 + [(1, Script.battle_mode)]
# All codes that the lists above can make
COMMAND_CODES = [
    10, 1008, 1009, 5003, 10110, 10120, 10130, 10140, 10150, 10210, 10220, 10230, 10310, 10320, 10330, 10410, 10420, 10430, 10440,
    10450, 10460, 10470, 10480, 10490, 10500, 10610, 10620, 10630, 10640, 10650, 10660, 10670, 10680, 10690, 10730, 10810, 10820,
    10830, 10840, 10850, 10860, 10870, 10910, 10920, 11010, 11020, 11030, 11040, 11050, 11060, 11070, 11110, 11120, 11130, 11210,
    11310, 11320, 11330, 11340, 11350, 11410, 11510, 11520, 11530, 11540, 11550, 11560, 11610, 11710, 11720, 11740, 11750, 11810,
    11820, 11830, 11840, 11930, 11960, 12010, 12110, 12120, 12210, 12220, 12310, 12320, 12330, 12410, 20110, 20140, 20141, 20730,
    20731, 20732, 22010, 22011, 22210, 22410,
]
TALKING = (Script.text, Script.choice, Script.number_input, Script.inn)
NESTING = (Script.choice, Script.inn, Script.branch, Script.loop)


# ---------------------------------------------------------------- database


def parameters(rng, levels):
    """Values that grow with the level. The first actor must live, so nobody starts weak."""
    fields = {}
    for name, start, step in (("maxhp", 150, 12), ("maxsp", 20, 6), ("attack", 20, 3), ("defense", 15, 3), ("spirit", 12, 3), ("agility", 10, 3)):
        base, growth = start + rng.below(start), 1 + rng.below(step)
        fields[name] = [base + growth * i for i in range(levels)]
    return struct_xml("Parameters", fields)


def learnings(rng):
    return "".join(struct_xml("Learning", {"level": rng.between(1, 25), "skill_id": rng.weighted([(12, rng.between(1, SKILLS)), (1, 90)])}, i + 1)
                   for i in range(rng.below(7)))


def bits(rng, count, percent=30):
    return [rng.percent(percent) for _ in range(count)]


def ranks(rng, count):
    return [rng.below(5) for _ in range(count)]


def actor_xml(game, number):
    rng = game.rng
    charset, index, transparent, face = game.looks[number]
    highest = rng.pick([50, 50, 99 if game.is_2k3 else 50, 5])
    # Some games have actors with level 0
    level = 0 if number > 1 and rng.percent(3) else rng.between(1, min(highest, 12))
    fields = {
        "name": Text(f"Actor{number}" if rng.percent(60) else game.name()), "title": game.name(), "character_name": charset,
        "character_index": index, "transparent": transparent, "initial_level": level, "final_level": highest,
        "face_name": Text("face1"), "face_index": face, "two_weapon": rng.percent(25), "lock_equipment": rng.percent(10),
        "auto_battle": rng.percent(20), "super_guard": rng.percent(20), "parameters": parameters(rng, 99 if game.is_2k3 else 50),
        "exp_base": rng.between(10, 300), "exp_inflation": rng.between(1, 50), "exp_correction": rng.between(0, 30),
    }
    # The kind of the items follows from their number, see item_xml
    slots = {"weapon_id": 1, "shield_id": 2, "armor_id": 3, "helmet_id": 4, "accessory_id": 5}
    fields["initial_equipment"] = struct_xml("Equipment", {k: rng.weighted([(3, kind + 1 + 11 * rng.below(2)), (2, 0), (1, rng.between(1, ITEMS + 2))])
                                                           for k, kind in slots.items()})
    fields["skills"] = learnings(rng)
    if game.is_2k3:
        fields.update(class_id=rng.weighted([(3, 0), (3, rng.between(1, CLASSES)), (1, 60)]), battler_animation=rng.between(1, 2),
                      battle_commands=[1, rng.between(2, 7), 3, 0, -1, -1, -1])
    if rng.percent(50):
        fields.update(state_ranks=ranks(rng, STATES), attribute_ranks=ranks(rng, ATTRIBUTES))
    return struct_xml("Actor", fields, number)


def class_xml(game, number):
    rng = game.rng
    return struct_xml("Class", {
        "name": game.name(), "two_weapon": rng.percent(30), "lock_equipment": rng.percent(10), "auto_battle": rng.percent(20),
        "super_guard": rng.percent(20), "parameters": parameters(rng, 99), "exp_base": rng.between(10, 300), "exp_inflation": rng.between(1, 50),
        "exp_correction": rng.between(0, 30), "battler_animation": rng.between(1, 2), "skills": learnings(rng),
        "state_ranks": ranks(rng, STATES), "attribute_ranks": ranks(rng, ATTRIBUTES), "battle_commands": [1, 2, rng.between(3, 7), 0, -1, -1, -1],
    }, number)


def item_xml(game, number):
    rng = game.rng
    kind = (number - 1) % 11  # 0 normal, 1-5 equipment, 6 medicine, 7 book, 8 material, 9 special, 10 switch
    fields = {"name": game.name(), "type": kind, "price": rng.below(500), "uses": rng.below(4)}
    if 1 <= kind <= 5:
        for name in ("atk_points1", "def_points1", "spi_points1", "agi_points1"):
            fields[name] = rng.weighted([(4, rng.between(0, 40)), (1, -rng.between(1, 20)), (1, 0)])
        fields.update(two_handed=rng.percent(30), no_terrain_damage=rng.percent(25), cursed=rng.percent(15), half_sp_cost=rng.percent(20))
    fields.update(skill_id=rng.between(1, SKILLS), switch_id=game.switch())
    if rng.percent(60):
        fields["actor_set"] = bits(rng, rng.between(1, ACTORS), 75)
    if game.is_2k3 and rng.percent(60):
        fields["class_set"] = bits(rng, CLASSES + 1, 75)
    # Without state 1, death: some equipment gives its states to whoever wears it
    fields.update(state_set=[False] + bits(rng, STATES - 1, 20), attribute_set=bits(rng, ATTRIBUTES), state_chance=rng.between(0, 100),
                  reverse_state_effect=rng.percent(30))
    return struct_xml("Item", fields, number)


def state_xml(game, number):
    rng = game.rng
    if number == 1:
        return struct_xml("State", {"name": Text("Dead"), "type": 1, "priority": 100, "restriction": 1}, 1)
    fields = {
        "name": game.name(), "type": rng.below(2), "color": rng.below(20), "priority": rng.between(0, 99),
        "restriction": rng.pick([0, 2, 3] if game.safe else [0, 1, 2, 3]),  # 1: cannot act. If that is true for all, the game is over
        "auto_release_prob": rng.between(1, 60), "affect_type": rng.below(3), "affect_attack": rng.percent(30), "affect_defense": rng.percent(30),
        "affect_spirit": rng.percent(30), "affect_agility": rng.percent(30), "cursed": rng.percent(20),
        "hp_change_type": rng.below(3), "sp_change_type": rng.below(3),
        "hp_change_map_steps": rng.below(5), "hp_change_map_val": rng.below(12), "sp_change_map_steps": rng.below(5), "sp_change_map_val": rng.below(6),
    }
    return struct_xml("State", fields, number)


def terrain_xml(game, number):
    rng = game.rng
    fields = {
        "name": game.name(), "damage": rng.weighted([(6, 0), (2, rng.between(1, 20))]), "encounter_rate": rng.pick([0, 100, 100, 200]),
        "boat_pass": rng.percent(70), "ship_pass": rng.percent(70), "airship_pass": rng.percent(85), "airship_land": rng.percent(75),
        "bush_depth": rng.below(4),
    }
    if game.is_2k3:
        fields.update(footstep=sound(rng), on_damage_se=rng.percent(40))
    return struct_xml("Terrain", fields, number)


def animation_xml(game, number):
    rng = game.rng
    frames = rng.between(1, 20)
    timings = "".join(struct_xml("AnimationTiming", {
        "frame": rng.between(1, frames), "se": sound(rng), "flash_scope": rng.below(3), "flash_red": rng.below(32), "flash_green": rng.below(32),
        "flash_blue": rng.below(32), "flash_power": rng.below(32), "screen_shake": rng.below(3) if game.is_2k3 else 0,
    }, i + 1) for i in range(rng.below(6)))
    cells = "".join(struct_xml("AnimationFrame", {"cells": "".join(struct_xml(
        "AnimationCellData", {"cell_id": rng.below(20), "x": rng.between(-60, 60), "y": rng.between(-60, 60)}, k + 1) for k in range(rng.below(3)))}, i + 1)
        for i in range(frames))
    return struct_xml("Animation", {
        "name": game.name(), "animation_name": Text(rng.pick(["effect1", ""])), "timings": timings, "scope": rng.below(2), "position": rng.below(3),
        "frames": cells}, number)


def chipset_xml(game, number):
    rng = game.rng
    lower, upper, terrains = game.chipsets[number - 1]
    return struct_xml("Chipset", {
        "name": game.name(), "chipset_name": Text("chips1"), "terrain_data": terrains, "passable_data_lower": lower, "passable_data_upper": upper,
        "animation_type": rng.below(2), "animation_speed": rng.below(2)}, number)


def director(game):
    """Something always happens in the game: switches and variables that start events change now and then"""
    rng = game.rng
    script = Script(game, trigger=4)
    started, number = script.counter(), script.counter()
    script.add(12010, 1, started, 0, 0, 0, 0)
    script.indent = 1
    script.add(10220, 0, started, started, 0, 0, 1, 0)
    for _ in range(rng.between(3, 8)):
        switch = game.switch()
        script.add(10210, 0, switch, switch, 0)
    for _ in range(rng.between(2, 6)):
        rng.pick([Script.variables, Script.items, Script.gold, Script.timer, Script.party])(script)
    script.add(10)
    script.indent = 0
    script.add(22011)
    if rng.percent(80):
        script.add(11410, rng.between(3, 12))
        script.add(10220, 0, number, number, 0, 3, 1, 50)
        script.add(10210, 2, number, number, rng.pick([0, 2]))
        script.add(10220, 0, number, number, 0, 3, 1, 50)
        script.add(10220, 2, number, number, rng.below(2), 3, 0, 20)
        if rng.percent(20):
            # Once in the game the party goes to another place without a transition. -1: also when it is in no vehicle
            count = script.counter()
            script.add(10220, 0, count, count, 1, 0, 1, 0)
            script.add(12010, 1, count, 0, rng.between(5, 15), 0, 0)
            script.indent = 1
            script.add(10850, rng.pick([-1, -1, -1, 0, 1, 2]), 0, *script.any_place())
            script.add(10)
            script.indent = 0
            script.add(22011)
    else:
        script.add(11410, 100)
    return script


def common_event_xml(game, number):
    rng = game.rng
    if number == 1:
        # Keeps the menu closed in all maps
        script = Script(game)
        script.add(11960, 0)
        return struct_xml("CommonEvent", {"name": Text("no menu"), "trigger": 4, "event_commands": script.xml()}, 1)
    if number == 2:
        return struct_xml("CommonEvent", {"name": Text("director"), "trigger": 4, "event_commands": director(game).xml()}, 2)
    trigger = game.common_triggers[number]
    script = Script(game, trigger=trigger, common_id=number)
    switch = game.switch()
    if number == COMMON and rng.percent(70):
        # Calls itself a few times, some go over the limit of the engine
        counter = script.counter()
        script.count(counter)
        script.write(0, 1)
        script.add(12010, 1, counter, 0, rng.weighted([(12, rng.between(2, 40)), (1, 1200)]), 4, 0)
        script.indent += 1
        script.add(12330, 0, number, 0)
        script.add(10)
        script.indent -= 1
        script.add(22011)
        script.add(10220, 0, counter, counter, 0, 0, 0, 0)
        trigger = 5
    else:
        script.write(1 if trigger == 3 else 2, 3 if trigger == 3 else 9)
    if trigger == 3 or (trigger == 4 and (script.stops or rng.percent(50))):
        script.add(10210, 0, switch, switch, 1)  # not for ever, or the party could never walk
    elif trigger == 4:
        script.add(11410, rng.between(1, 10))
    return struct_xml("CommonEvent", {
        "name": game.name(), "trigger": trigger, "switch_flag": trigger != 5 and (script.stops or trigger == 3 or rng.percent(80)),
        "switch_id": switch, "event_commands": script.xml()}, number)


def terms_xml(game):
    fields = {
        "level_up": "%S reached %V%U." if game.kind in ("2ke", "2k3e") else " is now ", "skill_learned": "%S learned %O." if game.kind == "2ke" else " learned.",
        "level": "Level", "gold": "G", "inn_a_accept": "Stay", "inn_a_cancel": "Leave", "inn_b_accept": "Yes", "inn_b_cancel": "No",
        "possessed_items": "Owned", "equipped_items": "Equipped", "yes": "Yes", "no": "No", "health_points": "HP", "spirit_points": "MP",
    }
    for inn in "ab":
        for i in (1, 2, 3):
            fields[f"inn_{inn}_greeting_{i}"] = game.words() if i != 1 or game.kind != "2ke" else "A night is %V %U."
    return struct_xml("Terms", {k: Text(v) for k, v in fields.items()})


def system_xml(game):
    rng = game.rng
    others = [i for i in range(2, ACTORS + 1) if rng.percent(35)]
    party = ([1] + others)[:4] if game.safe or rng.percent(80) else others[:4]
    if game.empty_party:
        party = []
    fields = {
        "ldb_id": 2003 if game.is_2k3 else 2000, "boat_name": Text("vehicle"), "ship_name": Text("vehicle"), "airship_name": Text("vehicle"),
        "boat_index": 0, "ship_index": 1, "airship_index": 2, "system_name": Text("system1"), "party": party,
        "boat_music": sound(rng, True), "ship_music": sound(rng, True), "airship_music": sound(rng, True), "inn_music": sound(rng, True),
        "transition_out": rng.below(21), "transition_in": rng.below(21), "message_stretch": rng.below(2), "font_id": rng.below(2),
    }
    if game.is_2k3:
        fields.update(equipment_setting=rng.below(2), show_title=True)
    return struct_xml("System", fields)


def database_xml(game):
    rng = game.rng

    def rows(function, count):
        return "".join(function(game, i) for i in range(1, count + 1))

    skills = "".join(struct_xml("Skill", {"name": game.name(), "type": rng.below(4), "scope": rng.below(5), "sp_cost": rng.below(30),
                                          "switch_id": game.switch()}, i) for i in range(1, SKILLS + 1))
    # Where they can appear depends on the terrain, a short list means that the rest is possible
    troops = "".join(struct_xml("Troop", {"name": Text("Bats"), "members": struct_xml("TroopMember", {"enemy_id": 1, "x": 160, "y": 80}, 1),
                                          "terrain_set": bits(rng, rng.between(0, TERRAINS), 40)}, i) for i in (1, 2))
    common_events = rows(common_event_xml, COMMON)
    fields = {
        "actors": rows(actor_xml, ACTORS), "skills": skills, "items": rows(item_xml, ITEMS),
        "enemies": struct_xml("Enemy", {"name": Text("Bat")}, 1), "troops": troops,
        "terrains": rows(terrain_xml, TERRAINS),
        "attributes": "".join(struct_xml("Attribute", {"name": game.name(), "type": rng.below(2)}, i) for i in range(1, ATTRIBUTES + 1)),
        "states": rows(state_xml, STATES), "animations": rows(animation_xml, ANIMATIONS), "chipsets": rows(chipset_xml, CHIPSETS),
        "terms": terms_xml(game), "system": system_xml(game),
        "switches": "".join(struct_xml("Switch", {"name": Text("")}, i) for i in range(1, SWITCHES + 1)),
        "variables": "".join(struct_xml("Variable", {"name": Text("")}, i) for i in range(1, VARIABLES + game.counters + 1)),
        "commonevents": common_events, "version": 1 if game.kind == "2ke" else 0,
    }
    if game.is_2k3:
        commands = "".join(struct_xml("BattleCommand", {"name": game.name(), "type": i - 1}, i) for i in range(1, 8))
        fields["battlecommands"] = struct_xml("BattleCommands", {"battle_type": rng.below(3), "commands": commands})
        fields["classes"] = rows(class_xml, CLASSES)
        fields["battleranimations"] = "".join(struct_xml("BattlerAnimation", {"name": game.name()}, i) for i in (1, 2))
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LDB>\n' + struct_xml("Database", fields) + "</LDB>\n"


# ---------------------------------------------------------------- maps


def tile_of(rng, index):
    """A tile number for the entry of the passability table"""
    if index < 3:
        return index * 1000 + rng.below(16) * 50 + rng.below(47)  # water
    if index < 6:
        return 3000 + (index - 3) * 50  # animated
    if index < 18:
        return 4000 + (index - 6) * 50 + rng.below(47)  # terrain with edges, their number matters for walls
    return 5000 + index - 18


def page_condition(game, last_switch):
    rng = game.rng
    flags = dict.fromkeys(("switch_a", "switch_b", "variable", "item", "actor", "timer", "timer2"), False)
    for name, percent in (("switch_a", 25), ("switch_b", 10), ("variable", 20), ("item", 8), ("actor", 10), ("timer", 5), ("timer2", 4)):
        flags[name] = rng.percent(percent) and (game.is_2k3 or name != "timer2")
    fields = {
        "flags": "", "switch_a_id": game.switch(), "switch_b_id": game.switch(), "variable_id": game.variable(), "variable_value": game.small(),
        "item_id": rng.between(1, ITEMS), "actor_id": rng.between(1, ACTORS), "timer_sec": rng.between(0, 20), "timer2_sec": rng.between(0, 20),
        "compare_operator": rng.below(6) if game.is_2k3 else 1,
    }
    if last_switch:
        flags["switch_a"], fields["switch_a_id"] = True, last_switch
    fields["flags"] = struct_xml("EventPageCondition_Flags", flags)
    return struct_xml("EventPageCondition", fields)


def page_xml(game, map_info, event_id, number, switch_before, switch_after):
    rng = game.rng
    trigger = rng.weighted([(5, 0), (5, 1), (5, 2), (1, 3), (3, 4)])
    script = Script(game, map_info, event_id, trigger)
    if rng.percent(94):
        script.write(1, 3 if trigger == 3 else 9)
    if switch_after:
        script.add(10210, 0, switch_after, switch_after, 0)
    # Pages that start by themselves must end, or the party can never walk
    if (trigger == 3 or (trigger == 4 and script.stops)) and rng.percent(97):
        script.add(12320)
    elif trigger == 4 and rng.percent(50):
        script.wait()
    fields = {
        "condition": page_condition(game, switch_before), "character_name": game.charset(), "character_index": rng.below(8),
        "character_direction": rng.below(4), "character_pattern": rng.below(3), "translucent": rng.percent(15),
        "move_type": rng.weighted([(4, 0), (3, 1), (1, 2), (1, 3), (1, 4), (1, 5), (4, 6)]), "move_frequency": rng.between(1, 8),
        "trigger": trigger, "layer": rng.weighted([(1, 0), (4, 1), (1, 2)]), "overlap_forbidden": rng.percent(20),
        "animation_type": rng.below(6), "move_speed": rng.between(1, 6),
        "move_route": move_route_xml(game, move_commands(game, 6), rng.percent(80), rng.percent(60)), "event_commands": script.xml(),
    }
    return struct_xml("EventPage", fields, number)


def map_xml(game, map_info):
    rng = game.rng
    lower, upper = [tile_of(rng, c) for c in map_info["lower"]], [10000 + c for c in map_info["upper"]]
    if rng.percent(4):
        for layer in (lower, upper):
            layer[rng.below(len(layer))] = rng.pick([-1, 0, 5500, 11000])  # damaged maps exist
    events = []
    for event_id, (x, y) in map_info["events"].items():
        pages = []
        before = 0
        count = map_info["pages"][event_id]
        for number in range(1, count + 1):
            after = 0
            if number < count and game.free_page_switch <= SWITCHES and rng.percent(75):
                after = game.free_page_switch
                game.free_page_switch += 1
            pages.append(page_xml(game, map_info, event_id, number, before, after))
            before = after
        events.append(struct_xml("Event", {"name": game.name(), "x": x, "y": y, "pages": "".join(pages)}, event_id))
    panorama = rng.pick([p[0] for p in PANORAMAS] + ["missing"])
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": map_info["chipset"], "width": map_info["width"], "height": map_info["height"], "scroll_type": map_info["scroll"],
        "parallax_flag": rng.percent(50), "parallax_name": Text(panorama), "parallax_loop_x": rng.percent(50), "parallax_loop_y": rng.percent(50),
        "parallax_auto_loop_x": rng.percent(50), "parallax_sx": rng.between(-8, 8), "parallax_auto_loop_y": rng.percent(50),
        "parallax_sy": rng.between(-8, 8), "lower_layer": lower, "upper_layer": upper, "events": "".join(events)}) + "</LMU>\n"


def encounters(game):
    """Troops that attack on a map. Some do not exist, a walk ends before the first real battle"""
    rng = game.rng
    if not game.encounters:
        return ""
    return "".join(struct_xml("Encounter", {"troop_id": rng.weighted([(1, 1), (1, 2), (3, 9)])}, i + 1) for i in range(rng.below(3)))


def tree_xml(game):
    rng = game.rng
    # Every parent has a lower number. A circle, even a map that is its own parent, keeps the original busy for ever
    # when the party enters a map below it.
    rows = [struct_xml("MapInfo", {"name": Text("Game"), "type": 0}, None).replace("<MapInfo>", '<MapInfo id="0000">')]
    missing = rng.weighted([(20, 0), (1, rng.between(2, 3))])  # a map without an entry in the tree
    for map_info in game.maps:
        if map_info["id"] == missing:
            continue
        rows.append(struct_xml("MapInfo", {
            "name": game.name(), "parent_map": rng.below(map_info["id"]), "indentation": 1, "type": 1, "music_type": rng.below(3),
            "music": sound(rng, True), "background_type": rng.below(3), "background_name": Text("back1"), "teleport": rng.below(3),
            "escape": rng.below(3), "save": rng.below(3), "encounter_steps": rng.pick([0, 5, 25]), "encounters": encounters(game)}, map_info["id"]))
    area_map = rng.pick(game.maps)
    rows.append(struct_xml("MapInfo", {
        "name": Text("area"), "parent_map": area_map["id"], "indentation": 2, "type": 2,
        "area_rect": struct_xml("Rect", {"l": 2, "t": 2, "r": 12, "b": 12}), "encounters": encounters(game)}, 4))
    map_id, x, y, toward = game.places[0]
    start = {"party_map_id": map_id, "party_x": x, "party_y": y}
    dx, dy = {"UP": (0, -1), "LEFT": (-1, 0), "RIGHT": (1, 0), "DOWN": (0, 1)}[toward]
    for number, who in enumerate(("boat", "ship", "airship"), BOAT):
        if number == game.vehicle_near:
            under = number == AIRSHIP
            start.update({f"{who}_map_id": map_id, f"{who}_x": x if under else x + dx, f"{who}_y": y if under else y + dy})
            continue
        map_info = game.maps[0] if rng.percent(70) else rng.pick(game.maps)
        start.update({f"{who}_map_id": map_info["id"], f"{who}_x": rng.below(map_info["width"]), f"{who}_y": rng.below(map_info["height"])})
        if rng.percent(15):
            start[f"{who}_map_id"] = 0  # not used in this game
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMT>\n' + struct_xml("TreeMap", {
        "maps": "".join(rows), "tree_order": [i for i in range(5) if i != missing], "active_node": 1, "start": struct_xml("Start", start)}) + "</LMT>\n"


# ---------------------------------------------------------------- walks


def random_walk(rng, toward, last):
    presses = {5: ["DECISION"]}  # ends the logo, the frame counter restarts with the game
    for frame in range(20, 26):
        presses[frame] = [toward]
    presses[32] = ["DECISION"]
    frame = 40
    while frame < last - 5:
        button, hold = rng.weighted([(5, (rng.pick(scenarios.DIRECTIONS), rng.between(1, 30))), (9, ("DECISION", rng.between(1, 3))),
                                     (2, (rng.pick(BUTTONS), rng.between(1, 8)))])
        for i in range(hold):
            if frame + i < last:
                presses.setdefault(frame + i, []).append(button)
        frame += hold + rng.between(1, 6)
    return presses


def cases_of(game, folder):
    rng = Random("walk", game.number)
    result = []
    for i, (map_id, x, y, toward) in enumerate(game.places):
        last = LONG_FRAMES if i == 0 and game.number % 10 == 0 else FRAMES
        # The first walk starts where the game starts
        place = ["--start-map-id", str(map_id), "--start-position", str(x), str(y)] if i else []
        result.append({
            "name": f"{folder}-{i}", "game": folder, "folder": folder,
            "encoding": None if game.number % 9 == 4 else game.encoding,  # None: the engine has to find it out, like for most games
            "seed": str(1 + game.number % 7 + i),
            "args": ["--new-game", *place], "last": last, "presses": random_walk(rng, toward, last)})
    return result


# ---------------------------------------------------------------- program


def make_game(number, out, lcf2xml):
    game = Game(number)
    folder = f"r{number:04}-{game.kind}"
    root = Path(out) / folder
    root.mkdir(parents=True)
    files = {f"Map{m['id']:04}.emu": map_xml(game, m) for m in game.maps}
    files["RPG_RT.emt"] = tree_xml(game)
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
    title = game.words(1, 2).encode("cp" + game.encoding)
    size = b"WinW=416\r\nWinH=288\r\n" if number % 25 == 11 else b""  # larger than small maps
    (root / "RPG_RT.ini").write_bytes(b"[RPG_RT]\r\nGameTitle=" + title + b"\r\nMapEditMode=2\r\nMapEditZoom=0\r\nFullPackageFlag=1\r\n" + size)
    if game.kind == "2k3e":
        (root / "ultimate_rt_eb.dll").write_bytes(b"")  # how the engine knows this version
    engine = {"2k3old": "rpg2k3", "2k150": "rpg2kv150"}.get(game.kind)
    if engine:
        # Versions that the engine tells apart by the program file, which these games do not have
        (root / "EasyRPG.ini").write_text(f"[Game]\nEngine={engine}\n")
    (root / "Panorama").mkdir()
    for name, kind, width, height in PANORAMAS:
        ending = {"png24": "png", "broken": "png"}.get(kind, kind)
        (root / "Panorama" / f"{name}.{ending}").write_bytes(image(kind, width, height))
    return cases_of(game, folder)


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


def read_cases(folder):
    ends = json.loads(scenarios.ENDS.read_text()) if scenarios.ENDS.exists() else {}
    result = []
    for case in json.loads((Path(folder) / "cases.json").read_text()):
        end = ends.get(case.get("set", "random"), {}).get(case["name"], {"last": case["last"]})["last"]
        if end == 0:
            continue
        presses = {int(f): b for f, b in case["presses"].items() if int(f) < end}
        # The engine writes a warning for every command with a missing event or actor, that can be gigabytes
        log = scenarios.input_log(presses, end, False)
        # "before": presses on the title screen, the frame counter starts again with the game
        before = "".join(f"F {f},{','.join(b)}\n" for f, b in case.get("before", []))
        result.append({**case, "engine_log": os.devnull, "timeout": 60, "log": log.replace(scenarios.HEADER, scenarios.HEADER + before, 1)})
    return result


def coverage(options):
    """Which event commands the walks ran and how often, by the lists that the engine writes."""
    ran = collections.Counter()
    for path in Path(options.out).glob("*/coverage.txt"):
        for line in path.read_text().splitlines():
            code, count = line.split()
            ran[int(code)] += int(count)
    print(f"{len(ran)} kinds of commands:", " ".join(f"{k}:{v}" for k, v in sorted(ran.items())))
    print("never:", " ".join(str(c) for c in COMMAND_CODES if c not in ran) or "none")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    sub = commands.add_parser("make")
    sub.add_argument("--lcf2xml", required=True)
    sub.add_argument("--out", required=True)
    sub.add_argument("--games", type=int, default=200)
    sub.add_argument("--first", type=int, default=0, help="number of the first game")
    for name in ("run", "trim", "coverage"):
        sub = commands.add_parser(name)
        if name != "coverage":
            sub.add_argument("--games", required=True)
        sub.add_argument("--out", required=True)
        if name == "trim":
            scenarios.trim_options(sub)
        if name == "run":
            sub.add_argument("--engine", required=True)
            scenarios.run_options(sub)
    options = parser.parse_args()
    if options.command == "make":
        return make(options)
    if options.command == "run":
        return scenarios.run_all(read_cases(options.games), options)
    if options.command == "trim":
        cases = read_cases(options.games)
        return scenarios.trim_all(cases, cases[0].get("set", "random"), options)
    return coverage(options)


if __name__ == "__main__":
    sys.exit(main())
