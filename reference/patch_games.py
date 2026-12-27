#!/usr/bin/env python3
"""Random small games with the commands of the patches, to compare an engine with the original one.

Every numbered game is made from its kind and number only: one map with events, common events,
strings, pictures and files that the commands use, and 240 to 540 frames of play (games with
battles up to 1100). The scripts of a game are lists of steps. Every step tries one command, puts
what it finds out into variables, strings or pictures of its own and is followed by one frame of
waiting. So the first frame that differs tells the step; steps.txt in the folder of the game says
what it does. Variables 51 to 60 have the numbers of the steps that run.

  patch_games.py run     --engine HEADLESS --out DIR [--kind KIND] [--count 150] [--first 0]
                         [--jobs 4] [--games GAMES] [--only TEXT] [--part 1/3] [--sound]
                         [-- driver options]
  patch_games.py make    --games GAMES [--kind KIND] [--count 150] [--first 0] [--jobs 4]
  patch_games.py compare DIR_A DIR_B [--show 20] [--common]

Kinds, and their themes that take turns:
  maniac     commands 3001 to 3038 and all that the Maniac Patch adds to the others: expressions,
             strings, pictures, map, calls, windows, messages, arrays, pixels, saves, flow, names,
             keys, mix
  easyrpg    commands 2002, 2003, 2051, 2053 and 2055 to 2057 and @easyrpg_ comments, together with
             the Maniac Patch: json, events, ways, flags; and without it: plain
  dynrpg     comments for the plugins of DynRPG, some with wrong arguments, with and without the
             Maniac Patch: texts, particles, streams, params, clock, mix
  destiny    comments with DestinyScript. The engine only reads them: they change nothing, and
             "compare" looks at the lines in the logs
  keypatch   sounds and music with names in .script and .link, autorun.script, keys and the mouse:
             scripts, keys, links, mix
  powermode  the variables of PowerMode 2003: maths, keys, rotation, control, mix
  small      CommonThisEvent (this), PicUnlock (pictures), RPG2k3Commands (commands), AntiLagSwitch
             (pages), DirectMenu and BetterAEP (menus), EncounterAlert (encounters), MonSca, EXPlus
             and GuardRevamp (monsters); a game often has some of the others as well
  battle     battles with the commands 3009 to 3012 and the common events that they call: hooks,
             commands, mix
  none       the games of all other kinds in turns, but without their patches. Both engines must
             agree about them before anything else is worth a look
  deadly     only when asked for: single commands that the original does not survive or whose
             result depends on the computer. There is nothing to compare, but another engine must
             not crash or hang

`run` makes the games that are not there or were made by another state of the generator
(default folder: DIR.games, two runs can share them with --games) and plays them with
--layers state,pixels --state-every 1. --count counts the games of every kind, from the number
--first on. Without --kind all kinds are played. --only takes a part of the name, for example
"-strings". --sound adds the sound to the traces (for "keypatch": which files the links play).
Both runs should use the same folder of games: some warnings name a file, and the engines also
show them on the screen.

`compare` looks at the traces, the saved games and the pixels of the pictures that the games have
written (3026) as scenarios.py does, and then, as a count of its own, at the warnings and errors in
the logs of both engines.

The games that end at the frame limit (exit code 3) load a saved game or go back to the title,
where the frames of the player's buttons count from the beginning again; that is no fault of the
engine. Some games of "destiny" end at once with an error (exit code 1): their RPG_RT.exe does not
say what version it is.

lcf2xml (part of liblcf) is taken from --lcf2xml or the environment variable LCF2XML.

Left out, because the original then crashes, never ends or reads memory that is not there (most of
it is in "deadly"):
- pans of the screen (11060) with waiting that are slower than one step in a frame, or that wait for
  a pan of another event: it divides by the speed
- pixels, size and files of a picture (3008, 3025, 3026) after a sheet was shown with a frame that
  it does not have: there is no bitmap (some games show such frames, but without those commands).
  The same for pictures from pixels between a visit to the menu for loading and the next frame of
  the map: games with menus have none
- writing pixels before the left or the upper edge of a picture (3025) without the flags: it
  clears memory before the bitmap
- numbers of pictures, strings and variables below 1 or very high ones where a command takes them
  unchecked, ranges of variables with ends far away
- expressions without their last operands, the lowest number divided by -1, shifts by 32 or more
- parts of strings that are empty, lengths that are longer than the text of the command
- patterns that std::wregex does not know, odd escapes and places in the paths of JSON
- a new list of commands (3011) in a battle of RPG Maker 2000 while the first window is open: the
  battle never takes a button again
- copies of events (2056) from this map by its number or from a map without a file
- no bursts at a time (pfx_set_simul_effects 0), a "//" or "/*" at the very end of a DestinyScript
- mathematics of PowerMode whose result does not fit into a variable: that depends on the computer
- loops, calls and chains of KeyPatch scripts that never end
"""
import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

import battle_games as battle
import draw_maps as draw
import random_maps as base
import scenarios
import sound_cases
from random_maps import PLAYER, THIS_EVENT, Random, Text, struct_xml

WIDTH, HEIGHT = 26, 19
START = (10, 8)
SWITCHES = 28  # that commands use; those from 21 on change
READY, MAIN_DONE, OTHER_DONE, COMMON_ON = 37, 38, 39, 40  # switches: what the scripts need is there, which have ended or still run
# Variables: numbers of every kind, variables that hold the number of one of them, small numbers, the step of every
# script, what commands have found out, and room for lists. Those behind belong to one script each: places for a value
# that a command reads from a variable.
NUMBERS, POINTERS, SMALL, MARKS, RESULTS, LISTS = (1, 30), (31, 40), (41, 50), (51, 60), (61, 400), (401, 560)
PLACES, PLACES_EACH = 561, 30
HOOKS = 1001  # six for every hook of a battle, then what the hooks have counted
VARIABLES = 1100
# Strings: some that nobody changes, what commands have found out, and places for names, for every script its own
SOURCES, TEXTS = (1, 16), (41, 100)
NAMES, NAMES_EACH = 101, 10
EMPTY = 18
EVENTS = {3: (12, 8), 4: (7, 5), 5: (15, 11), 6: (4, 12), 7: (20, 4)}  # figures
CALLED, COMMON = 4, 8  # the common events from CALLED on are there to be called
LAST_PICTURE = 9


class Game(battle.Game):
    """What all parts of one game share"""

    def __init__(self, kind, number):
        self.plain = kind == "none"  # a game of another kind, but without its patch
        self.folder = f"{kind}{number:04}-"
        if self.plain:
            kind, number = KINDS[number % (len(KINDS) - 1)], number // (len(KINDS) - 1)
            self.folder += f"{kind}-"
        self.patch = kind
        make_scripts, themes, version = PATCHES[kind]
        self.theme = themes[number % len(themes)]
        folder = self.folder + self.theme
        rng = Random("patch", kind, number)
        version = version(rng, self.theme)
        super().__init__(number * len(battle.KINDS) + battle.KINDS.index(version))
        self.folder = folder
        self.number = number
        self.rng = rng
        self.battle_test = self.wanders = self.extended = self.old_system = False
        self.menus = True
        # Pictures whose sheet has no such frame: the original crashes when something asks for their pixels then
        self.odd_frames = self.theme == "pictures" and rng.percent(40)
        self.opens_menu = rng.percent(8)
        # Pictures from pixels are not there yet when the menu for loading has loaded them, and the traces want to see them
        self.paints = self.theme not in ("flow", "ways")
        self.has_strings = True
        self.fights = False
        self.last = rng.pick([240, 320, 420, 540])  # frames
        self.sources = {i: rng.pick(SENTENCES if i % 2 else WORDS) for i in range(SOURCES[0], SOURCES[1] + 1)}
        self.steps = []  # what the scripts do, for people who look for the reason of a difference
        self.scripts = self.loads = 0
        self.next_result = self.next_text = 0
        self.common_events, self.figures, self.more_events, self.event_names = {}, {}, {}, {}
        self.main = self.other = None
        self.second_map = False
        self.first_comments = []
        self.map_info = {}  # more fields of the map
        self.walks = False  # the player goes about
        self.troop_pages, self.terms = {}, {}  # {troop: [((first turn, every so many turns), commands)]}, {name: text}
        self.files, self.ini, self.args = {}, {}, []
        self.key_names = KEY_NAMES if self.theme in ("keys", "mix") else []
        make_scripts(self)
        self.main.add(10210, 0, MAIN_DONE, MAIN_DONE, 0)
        self.other.add(10210, 0, OTHER_DONE, OTHER_DONE, 0)

    def random(self, what):
        return Random("patch", self.patch, what, self.number)


# ---------------------------------------------------------------- expressions

# ManiacPatch::ParseExpression reads bytes, four in every parameter, the lowest first. An operation stands
# before its operands.
NULL, U8, U16, S32 = range(4)
VAR, SWITCH, VAR_INDIRECT, SWITCH_INDIRECT, ARRAY, NEGATE, NOT, FLIP = 8, 9, 13, 14, 19, 24, 25, 26
ASSIGNMENTS = list(range(34, 45))  # = += -= *= /= %= |= &= ^= <<= >>=
BINARY = list(range(48, 66))  # + - * / % | & ^ << >> == >= <= > < != || &&
SHIFTS = (43, 44, 56, 57)
DIVISIONS = (38, 39, 51, 52)
RANGE, SUBSCRIPT, TERNARY, FUNCTION = 66, 67, 72, 78
# Function: what its operands are
FUNCTIONS = {
    0: "nn", 1: "ik", 2: "ec", 3: "aA", 4: "pA", 5: "mM", 6: "o", 7: "ss", 8: "ns", 9: "nss", 10: "nss", 11: "nns", 12: "nn", 13: "nn",
    14: "n", 15: "nrr", 16: "nnn", 17: "nnn", 18: "nnn", 19: "nnss", 20: "vl", 21: "vl", 22: "vl",
}


class Expression:
    """Random expressions as bytes"""

    def __init__(self, script):
        self.script, self.game, self.rng = script, script.game, script.rng

    def constant(self, n):
        rng = self.rng
        long = 3 * rng.percent(12)  # the same as a value that the editor shows as hexadecimal
        if 0 <= n < 256 and not rng.percent(6):
            return [U8 + long, n]
        if 0 <= n < 65536 and not rng.percent(6):
            return [U16 + long, n & 255, n >> 8]
        return [S32 + long, *(n & 0xFFFFFFFF).to_bytes(4, "little")]

    def value(self, depth):
        """An expression with one result"""
        rng = self.rng
        if depth <= 0 or rng.percent(15):
            return self.leaf()
        kind = rng.weighted([(8, "binary"), (2, "unary"), (5, "function"), (2, "ternary"), (2, "subscript"), (1, "assign"), (1, "range")])
        if kind == "binary":
            op = rng.pick(BINARY)
            if op in SHIFTS:
                return [op, *self.value(depth - 1), *self.constant(rng.below(32))]
            if op in DIVISIONS:
                # INT_MIN by -1 ends the original
                return [op, *self.value(depth - 1), *self.constant(rng.pick([0, 1, 2, 3, 7, 10, 100, 1000, -3, -10]))] if rng.percent(60) else \
                    [op, *self.value(depth - 1), FUNCTION, 14, 1, *self.value(depth - 1)]
            return [op, *self.value(depth - 1), *self.value(depth - 1)]
        if kind == "unary":
            return [rng.pick([NEGATE, NOT, FLIP]), *self.value(depth - 1)]
        if kind == "function":
            return self.function(rng.pick(sorted(FUNCTIONS)), depth)
        if kind == "ternary":
            return [TERNARY, *self.value(depth - 1), *self.value(depth - 1), *self.value(depth - 1)]
        if kind == "subscript":
            return [SUBSCRIPT, *self.list(depth - 1), *self.constant(rng.weighted([(8, rng.below(6)), (1, 90), (1, -1)]))]
        if kind == "assign":
            return self.assignment(depth)
        return self.list(depth - 1)  # the first of them counts

    def leaf(self):
        rng = self.rng
        kind = rng.weighted([(5, "number"), (4, "variable"), (2, "pointer"), (2, "switch"), (1, "switch pointer"), (1, "odd")])
        if kind == "variable":
            return [VAR, *self.constant(rng.weighted([(12, rng.between(*NUMBERS)), (1, 0), (1, VARIABLES + 5)]))]
        if kind == "pointer":
            return [VAR_INDIRECT, *self.constant(rng.between(*POINTERS))]
        if kind == "switch":
            return [SWITCH, *self.constant(rng.between(1, SWITCHES))]
        if kind == "switch pointer":
            return [SWITCH_INDIRECT, *self.constant(rng.between(*SMALL))]
        if kind == "odd" and rng.percent(30):
            # Nothing that exists, a function without its operands
            return rng.pick([[100], [FUNCTION, 40, 0], [FUNCTION, rng.below(23), 0], [FUNCTION, 3, 0x80], [NULL]])
        return self.constant(number(rng))

    def operand(self, kind, depth):
        rng, game = self.rng, self.game
        simple = {
            "i": lambda: rng.between(1, battle.ITEMS), "k": lambda: rng.below(3), "e": lambda: some_character(rng), "c": lambda: rng.below(8),
            "a": lambda: rng.between(1, battle.ACTORS), "A": lambda: rng.below(18), "p": lambda: rng.below(len(game.party) + 1),
            "m": lambda: rng.below(4), "M": lambda: rng.below(10), "o": lambda: rng.below(14), "s": lambda: rng.between(-4, 12),
            "v": lambda: rng.between(1, 550), "l": lambda: rng.between(-1, 12),
        }.get(kind)
        if simple:
            return self.constant(simple())
        if kind == "r":
            return self.constant(rng.between(-50, 50))
        return self.value(depth - 1)

    def function(self, fn, depth):
        kinds = FUNCTIONS[fn]
        values = [self.operand(kind, depth) for kind in kinds]
        if fn == 15:  # the limits in their order
            values[1:] = [self.constant(n) for n in sorted([self.rng.between(-50, 50), self.rng.between(-50, 50)])]
        return [FUNCTION, fn, len(kinds), *(byte for v in values for byte in v)]

    def list(self, depth):
        """An expression with several results"""
        rng = self.rng
        kind = rng.weighted([(3, "array"), (3, "range"), (3, "variables"), (1, "switches"), (1, "pointers")])
        first = rng.between(0, 20)
        span = [RANGE, *self.constant(first), *self.constant(max(0, first + rng.between(-4, 8)))]
        if kind == "array":
            count = rng.between(0, 5)
            size = [0x80, *count.to_bytes(4, "little")] if rng.percent(10) else [count]
            return [ARRAY, *size, *(byte for _ in range(count) for byte in self.value(depth - 1))]
        if kind == "range":
            return span
        if kind == "variables":
            return [VAR, *span]
        if kind == "switches":
            return [SWITCH, *span]
        return [VAR_INDIRECT, RANGE, *self.constant(POINTERS[0]), *self.constant(POINTERS[0] + rng.below(6))]

    def assignment(self, depth):
        rng, game = self.rng, self.game
        op = rng.pick(ASSIGNMENTS)
        count = rng.weighted([(3, 1), (1, rng.between(2, 5))])
        kind = rng.weighted([(6, VAR), (2, SWITCH), (2, VAR_INDIRECT), (1, SWITCH_INDIRECT)])
        if kind in (VAR_INDIRECT, SWITCH_INDIRECT):
            count = 1
        first = rng.between(21, SWITCHES - count) if kind in (SWITCH, SWITCH_INDIRECT) else Script.result(game, count)
        if count == 1 and kind in (VAR_INDIRECT, SWITCH_INDIRECT):
            # One step further than for reading: the variable with the number of the variable with the number
            first = self.script.put(self.script.put(first))
        target = [kind, *(self.constant(first) if count == 1 else [RANGE, *self.constant(first), *self.constant(first + count - 1)])]
        if op in SHIFTS:
            source = self.constant(rng.below(32))
        elif op in DIVISIONS:
            source = self.constant(rng.pick([0, 1, 2, 7, 10, -3]))
        else:
            source = self.value(depth - 1) if count == 1 or rng.percent(30) else self.list(depth - 1)
        return [op, *target, *source]


def packed(data, more=0):
    """The parameters for the bytes of an expression"""
    data = bytes(data) + bytes(-len(data) % 4 + 4 * more)
    return [int.from_bytes(data[i:i + 4], "little", signed=True) for i in range(0, len(data), 4)]


def number(rng):
    return rng.weighted([(8, rng.between(-12, 12)), (8, rng.between(0, 300)), (4, rng.between(-9999, 9999)), (3, rng.between(-10**6, 10**6)),
                         (1, rng.pick([2147483647, -2147483647, 1 << 30, 65535, 65536, 255, 256, 9999999, -9999999, 10000000]))])


def some_character(rng):
    return rng.weighted([(6, rng.pick(list(EVENTS))), (3, PLAYER), (1, rng.between(10002, 10004)), (2, THIS_EVENT), (1, 77)])


# ---------------------------------------------------------------- the scripts of all patches

SINGLE, SPAN, INDIRECT, INDIRECT_SPAN = range(4)  # which variables or strings a command changes
WORDS = ["Hello", "a", "The hero", "Ärger", "déjà vu", "öö", "one, two", "x=1", "2003", "0x1F", "aabbcc", "Potion", "The end.", "A-B-C"]
SENTENCES = ["The hero opens 12 doors, 3 of them twice.", "aabb ccdd 1234 eeff", "déjà vu, déjà vu", "x=1; y=22; z=333", "one,two,,three,",
             "  spaces  at  both ends  ", "ff", "-42 and more", "The quick brown fox jumps over 13 lazy dogs"]


class Script(battle.Script):
    """The commands of an event. What a command finds out goes into variables and strings that nothing else uses,
    so the state that the traces show has all of it."""

    def __init__(self, game, place, on_map=True):
        super().__init__(game)
        self.place = place
        self.on_map = on_map
        self.parallel = False
        # A command that has to wait must find its values when it runs, whatever the others do in the meantime
        self.places = PLACES + PLACES_EACH * game.scripts
        self.names = NAMES + NAMES_EACH * game.scripts
        self.mark = min(MARKS[0] + game.scripts, MARKS[1])
        game.scripts += 1
        self.next_place = self.next_name = self.count = 0
        self.asked = True  # may wait for the player
        self.called = False  # by another event
        self.may_choose = True  # the window with the first choice of a battle is not open

    # ---------------- values

    def set(self, variable, value, operation=0):
        self.add(10220, 0, variable, variable, operation, 0, value, 0)

    def step(self, name, body):
        """One thing that a script tries. A variable has its number, and the next one comes a frame later: the first
        frame with a difference tells the command."""
        self.count += 1
        self.set(self.mark, self.count)
        start = len(self.out)
        body()
        lines = [f"    {code} {list(parameters)}" + (f" {text!r}" if text else "") for code, _, text, parameters in self.out[start:]]
        self.game.steps += [f"{self.place}, var[{self.mark}] = {self.count}: {name}", *lines]
        self.add(11410, 0)

    @staticmethod
    def rotate(owner, name, area, count):
        """The next free number of an area, which begins anew when it is full"""
        at = getattr(owner, name)
        if area[0] + at + count > area[1] + 1:
            at = 0
        setattr(owner, name, at + count)
        return area[0] + at

    @staticmethod
    def result(game, count=1):
        """The first of some variables for results"""
        return Script.rotate(game, "next_result", RESULTS, count)

    def results(self, count=1):
        return self.result(self.game, count)

    def text_result(self, count=1):
        return self.rotate(self.game, "next_text", TEXTS, count)

    def put(self, value):
        """A variable that has the value when the next command runs"""
        variable = self.rotate(self, "next_place", (self.places, self.places + PLACES_EACH - 1), 1)
        self.set(variable, value)
        return variable

    def arg(self, value, modes=(0, 0, 1, 2)):
        """(mode, parameter) for a command that takes the value itself, a variable, or a variable with the number of one"""
        mode = self.rng.pick(modes)
        if self.game.plain:
            return 0, value  # nobody would look at the mode
        if not self.game.has_strings:
            mode = min(mode, 1)  # all that the engine reads without the Maniac Patch
        if mode == 1:
            return 1, self.put(value)
        if mode == 2:
            return 2, self.put(self.put(value))
        if mode in (3, 4):  # a switch: 0 or 1
            switch = self.rng.between(21, SWITCHES)
            self.add(10210, 0, switch, switch, int(not value))
            return (3, switch) if mode == 3 else (4, self.put(switch))
        return 0, value

    def args(self, *values, modes=(0, 0, 1, 2)):
        """(modes in four bits each, parameters)"""
        pairs = [self.arg(value, modes) for value in values]
        return sum(mode << 4 * i for i, (mode, _) in enumerate(pairs)), [v for _, v in pairs]

    def strings(self, op, target, args, modes=(), string="", fn=0, flags=0, second=0, mode=SINGLE):
        """ControlStrings: a target of strings, the operation, up to four arguments with their modes"""
        modes = mode | sum(m << 4 * i + 4 for i, m in enumerate(modes))
        self.add(3020, modes, target, second, op | fn << 8 | flags << 16, *(list(args) + [0] * 4)[:4], string=string)

    def name(self, text, modes=(0, 1, 1, 2)):
        """(mode, parameter, text of the command) for a command that takes a name or the number of a string with it"""
        mode = self.rng.pick(modes)
        if mode == 0 or self.game.plain or not self.game.has_strings:
            return 0, 0, text
        place = self.name_place()
        self.strings(0, place, [0], string=text)
        if mode == 2:
            place = self.put(place)
        return mode, place, self.rng.pick(["", "", "other"])

    def name_place(self):
        return self.rotate(self, "next_name", (self.names, self.names + NAMES_EACH - 1), 1)

    def words(self):
        return self.rng.pick(WORDS)

    def prepare(self):
        """What the steps read"""
        rng, game = self.rng, self.game
        self.add(11960, int(game.opens_menu))
        first, last = NUMBERS
        for variable in range(9 if game.patch == "powermode" else first, last + 1):
            self.set(variable, number(rng))
        for variable in range(POINTERS[0], POINTERS[1] + 1):
            self.set(variable, rng.between(first, last))
        for variable in range(SMALL[0], SMALL[1] + 1):
            self.set(variable, variable - SMALL[0])
        for switch in range(1, SWITCHES + 1):
            if rng.percent(50):
                self.add(10210, 0, switch, switch, 0)
        self.add(10220, 1, LISTS[0], LISTS[1], 0, 3, -50, 200)
        # A result of 0 or of nothing must differ from no result
        self.add(10220, 1, RESULTS[0], RESULTS[1], 0, 0, -7, 0)
        if game.has_strings:
            for string, text in game.sources.items():
                self.strings(0, string, [0], string=text)
            self.strings(0, TEXTS[0], [0], string="?", second=TEXTS[1], mode=SPAN)
        for picture in range(1, 6):
            self.add(11110, picture, *self.plain_picture()[1:], string=rng.pick(["pic0", "pic1", "pic2", "sheet"]))
        if game.theme == "saves":
            self.add(3002, 0, 1, 0, 0)
        for comment in game.first_comments:
            self.add(12410, string=comment)
        for switch in (READY, COMMON_ON):
            self.add(10210, 0, switch, switch, 0)
        for item in range(1, battle.ITEMS, 5):
            self.add(10320, 0, 0, item, 0, rng.between(1, 9))
        self.add(10310, 0, 0, rng.between(100, 5000))

    def random_steps(self, table, others, count, share=75):
        for _ in range(count):
            name, body = self.rng.weighted(table if self.rng.percent(share) or not others else others)
            self.step(name, lambda: body(self))

    def both(self, code, *parameters, string=""):
        """A branch that says which way it goes"""
        result = self.results()
        self.add(code, *parameters, string=string)
        self.block(lambda: self.set(result, 1))
        self.add(22010)
        self.block(lambda: self.set(result, 2))
        self.add(22011)

    # ---------------- variables and expressions

    def expression(self, depth=None):
        rng = self.rng
        return Expression(self).value(rng.weighted([(2, 1), (4, 2), (3, 3), (1, 4)]) if depth is None else depth)

    def cut(self, data):
        """The parameters of an expression, sometimes with more behind it"""
        return packed(data, self.rng.weighted([(9, 0), (1, 1)]))

    def operand(self, operation):
        """What ControlVariables calculates with, in the patch: (operand, parameters from [5] on)"""
        rng, game = self.rng, self.game
        if operation in (9, 10):
            return rng.pick([(0, [rng.below(32), 0]), (1, [self.put(rng.below(32)), 0]), (16, [rng.below(32), rng.below(32), 0])])
        kind = rng.weighted([(1, "random"), (1, "item"), (2, "actor"), (2, "character"), (2, "other"), (1, "enemy"), (2, "member"), (1, "switch"),
                             (2, "pow"), (2, "sqrt"), (2, "sin"), (2, "cos"), (2, "atan"), (1, "min"), (1, "max"), (1, "abs"), (3, "binary"),
                             (2, "ternary"), (4, "expression"), (2, "lerp"), (1, "sum"), (1, "least"), (1, "most"), (1, "pointer")])

        def moded(number, *values):
            modes, args = self.args(*values, modes=(0, 1, 1, 2, 3, 4))
            return number, args, modes

        if kind in ("random", "min", "max"):
            code, (a, b), modes = moded({"random": 3, "min": 16, "max": 17}[kind], globals()["number"](rng), globals()["number"](rng))
            return code, [a, b, modes]
        if kind in ("item", "actor", "character", "enemy", "member"):
            code, value, op = {
                "item": lambda: (4, game.item(), rng.below(2)), "actor": lambda: (5, rng.between(1, battle.ACTORS), rng.below(18)),
                "character": lambda: (6, some_character(rng), rng.below(7)), "enemy": lambda: (8, rng.below(3), rng.below(10)),
                "member": lambda: (9, rng.below(len(game.party) + 1), rng.below(18))}[kind]()
            mode, value = self.arg(value, (0, 1, 1, 2))
            return code, [value, op, mode]
        if kind == "other":
            return 7, [rng.below(14), 0]
        if kind == "switch":
            switch = rng.between(1, SWITCHES)
            return 10, rng.pick([[switch, 0], [self.put(switch), 1]])
        if kind == "pow":
            _, (a, b), modes = moded(11, rng.between(-12, 12), rng.between(-3, 8))
            return 11, [a, b, modes]
        if kind == "sqrt":
            mode, value = self.arg(globals()["number"](rng))
            return 12, [value, rng.pick([1, 1, 10, 100, -3]), mode]
        if kind in ("sin", "cos"):
            _, (a, b), modes = moded(13, rng.between(-720, 720), rng.pick([0, 1, 2, 10, 100]))
            return 13 if kind == "sin" else 14, [a, rng.pick([1, 100, 1000, -50]), modes, b]
        if kind == "atan":
            _, (a, b), modes = moded(15, rng.between(-100, 100), rng.between(-100, 100))
            return 15, [a, b, rng.pick([1, 10, 100]), modes]
        if kind == "abs":
            mode, value = self.arg(globals()["number"](rng))
            return 18, [value, mode]
        if kind == "binary":
            op = rng.between(1, 10)
            second = rng.below(32) if op >= 9 else rng.pick([0, 1, 2, 7, 100]) if op in (4, 5) else globals()["number"](rng)
            _, (a, b), modes = moded(19, globals()["number"](rng), second)
            return 19, [op, a, b, modes]
        if kind == "ternary":
            a = rng.below(5)
            _, args, modes = moded(20, a, rng.pick([a, rng.below(5)]), rng.between(1, 100), rng.between(101, 200))
            return 20, [rng.below(6), *args, modes]
        if kind == "expression":
            data = self.cut(self.expression())
            return 21, [len(data), *data]
        if kind == "lerp":
            _, args, modes = moded(22, rng.between(-100, 100), rng.between(-100, 1000), rng.between(-2, 12), rng.pick([10, 5, 1, 0]))
            return 22, [modes, *args]
        if kind == "pointer":
            return 2, [rng.between(*POINTERS), 0]
        _, args, modes = moded(23, rng.between(1, 540), rng.between(-1, 20))
        return {"sum": 23, "least": 24, "most": 25}[kind], [modes, *args]

    def variables(self):
        """ControlVariables with the operands, operations and targets of the patch"""
        rng = self.rng
        count = rng.weighted([(4, 1), (2, rng.between(2, 6))])
        operation = rng.weighted([(5, 0), (6, rng.between(1, 10))])
        first = self.results(count)
        last = first + count - 1
        if operation:
            self.add(10220, 1, first, last, 0, 0, rng.pick([number(rng), 100, 7]), 0)
        code, args = self.operand(operation)
        mode = rng.pick([1, 1, 3] if count > 1 else [0, 0, 1, 2, 3, 4])
        if mode == 4:
            data = self.cut([U16, first & 255, first >> 8] if rng.percent(50) else [48, *Expression(self).constant(first - 5), U8, 5])
            self.add(10220, 4, 5 + len(args), 0, operation, code, *args, len(data), *data)
            return
        if rng.percent(20):
            first, last = last, first
        if mode >= 2:
            first, last = self.put(first), self.put(last)
        self.add(10220, mode, first, last if mode in (1, 3) else first, operation, code, *args)

    def calculate(self):
        """An expression whose result goes into a variable or that changes some itself"""
        rng = self.rng
        maker = Expression(self)
        data = maker.assignment(3) if rng.percent(35) else maker.value(rng.between(2, 4))
        data = self.cut(data)
        result = self.results()
        self.add(10220, 0, result, result, 0, 21, len(data), *data)

    def array(self):
        rng = self.rng
        operation = rng.weighted([(60, rng.below(23)), (1, 23)])
        length = rng.weighted([(1, rng.between(-1, 1)), (8, rng.between(2, 12))])
        first = rng.between(LISTS[0], LISTS[1] - 12)
        other = rng.weighted([(4, rng.between(LISTS[0], LISTS[1] - 12)), (2, first + rng.between(-3, 3))])
        other = max(LISTS[0], other)
        if operation in (5, 20):
            other = number(rng) if operation == 20 else rng.between(-20, 300)
        elif operation in (14, 15):
            self.add(10220, 1, other, other + 12, 0, 3, 0, 31)
        elif operation in (9, 10):
            self.add(10220, 1, other, other + 12, 0, 3, 0, 9)
        elif operation == 16:
            self.add(10220, 1, first, first + 12, 0, 3, 1, 40)
        elif operation in (17, 18, 19):
            other = LISTS[0] if first > LISTS[0] + 20 else first + 14  # both at once: they must not touch
        modes, (a, n, b) = self.args(first, length, other)
        self.add(3013, operation, modes, a, n, b)

    # ---------------- flow

    def condition(self):
        rng, game = self.rng, self.game
        kind = rng.weighted([(1, "item"), (2, "actor"), (2, "character"), (2, "there"), (2, "system"), (1, "switch"), (3, "pointer"), (5, "string"),
                             (4, "expression")])
        text = ""
        if kind == "item":
            mode, item = self.arg(game.item())
            values = [4, item, rng.below(2), mode, 0]
        elif kind == "actor":
            mode, actor = self.arg(rng.between(1, battle.ACTORS))
            values = [5, actor, rng.pick([0, 2, 3, 4, 5, 6]), rng.between(1, 12), mode]
        elif kind == "character":
            mode, character = self.arg(rng.pick([PLAYER, *EVENTS]))
            values = [6, character, rng.below(4), mode, 0]
        elif kind == "there":
            mode, character = self.arg(rng.pick([PLAYER, 77, 0, *EVENTS]))
            values = [6, character, 0, mode, 1]
        elif kind == "system":
            values = [12, rng.below(4), 0, 0, 0]
        elif kind == "switch":
            values = [13, self.put(rng.between(1, SWITCHES)), rng.below(2), 0, 0]
        elif kind == "pointer":
            value = rng.between(0, 3)
            mode, other = self.arg(rng.between(0, 3))
            values = [14, self.put(self.put(value)), mode, other, rng.below(6)]
        elif kind == "string":
            values, text = self.string_condition()
        elif game.plain and game.theme != "flow":
            values = [0, 1, 0, 0, 0, 0]
        else:  # the original calculates it without the patch as well
            values = [16, 0, 0, 0, 0, 0, *self.cut(self.expression())]
        self.both(12010, *(values + [1])[:max(6, len(values))], string=text)

    def string_condition(self):
        """(parameters, text): equal, different, contains, does not contain, and without a look at capital letters"""
        rng = self.rng
        source, text = self.source()
        other = rng.pick([text, text.upper(), text[1:4], text.lower(), self.words()])
        left = rng.below(2)
        right = rng.below(3)
        second = 0
        if right:
            second = self.place_for(other)
            other = ""
        if right == 2:
            second = self.put(second)
        return [15, left | right << 4, self.put(source) if left else source, second, rng.below(4) | 256 * rng.below(2)], other

    def loop(self):
        """Loops that count, and those with a condition"""
        rng = self.rng
        kind = rng.between(1, 5)
        counter, turns = self.results(2), rng.between(0, 6)
        total = counter + 1
        self.set(total, 0)
        compare, step = 0, 0
        if kind == 1:
            modes, (first, last) = self.args(turns, 0)
        elif kind in (2, 3):
            begin = rng.between(-3, 5)
            modes, (first, last) = self.args(*((begin, begin + turns) if kind == 2 else (begin + turns, begin))[::1 if rng.percent(90) else -1])
        else:
            # While the variable is less, not equal, ...
            step, self_value, goal, compare = rng.pick([(1, 0, turns, 4), (1, 0, turns, 5), (-1, turns, 0, 3), (1, 0, turns, 2), (2, 0, turns, 4)])
            variable = self.put(self_value)
            mode, last = self.arg(goal)
            modes, first = 1 | mode << 4, variable
        parameters = [kind, modes | compare << 8, first, last, counter]
        self.add(12210, *parameters)
        self.indent += 1
        self.set(total, 1, 1)
        if step:
            self.set(first, step, 1)
        if rng.percent(25):
            self.add(12010, 1, total, 0, rng.between(1, 4), 1, 0)
            self.block(lambda: self.add(12220))
            self.add(22011)
        if rng.percent(25):
            self.add(12210)  # a loop inside that ends at once
            self.indent += 1
            self.set(total, 10, 1)
            self.add(12220)
            self.add(10)
            self.indent -= 1
            self.add(22210)
        if step and compare == 5 or rng.percent(20):
            # The end in any case
            self.add(12010, 1, total, 0, 30, 1, 0)
            self.block(lambda: self.add(12220))
            self.add(22011)
        if self.game.plain:
            self.add(12220)  # without the patch no loop ends by itself
        self.add(10)
        self.indent -= 1
        self.add(22210, *parameters)

    def call_event(self):
        rng = self.rng
        kind = rng.weighted([(1, 0), (2, 1), (2, 2), (3, 3), (3, 4)] if self.game.has_strings else [(12, 0), (3, 1), (3, 2), (1, 3)])
        common = rng.weighted([(9, rng.between(CALLED, COMMON)), (1, COMMON + 9)])
        event, page = rng.weighted([(9, rng.pick(list(EVENTS))), (1, 77)]), rng.weighted([(9, 1), (1, 5)])
        if self.called:
            return self.this_event() if self.game.theme == "this" else self.variables()  # events that call each other never end
        values = {0: lambda: (common, 0), 1: lambda: (event, page), 2: lambda: (self.put(event), self.put(page)),
                  3: lambda: (self.put(common), 0), 4: lambda: (self.put(self.put(common)), 0)}[kind]()
        return self.add(12330, kind, *values)

    def erase_event(self):
        """Hides an event or shows it again"""
        rng = self.rng
        mode, event = self.arg(rng.weighted([(8, rng.pick(list(EVENTS))), (1, 77)]), (0, 1, 2))
        self.add(12320, mode << 4, rng.below(2), event)

    def wait(self):
        rng = self.rng
        mode, value = self.arg(rng.between(0, 4))
        self.add(11410, value, rng.pick([0, 256, 256]), mode)

    # ---------------- commands that make another command

    def call_command(self):
        rng = self.rng
        how = rng.weighted([(3, 0), (2, 1), (4, 3), (5, 4)])
        result = self.results(2)
        code, values, text = rng.weighted([
            (6, lambda: (10220, [0, result, result, 0, 0, number(rng), 0], "")),
            (3, lambda: (10220, [1, result, result + 1, 0, 3, 1, 50], "")),
            (2, lambda: (10310, [rng.below(2), 0, rng.between(1, 400)], "")),
            (2, lambda: (10210, [0, *[rng.between(21, SWITCHES)] * 2, 2], "")),
            (3, lambda: (11110, self.plain_picture(), rng.pick(["pic0", "pic1"]))),
            (3, lambda: (3020, [0, self.text_result(), 0, 0, 0, 0, 0, 0], self.words())),
            (2, lambda: (11030, [rng.between(0, 200) for _ in range(4)] + [rng.below(5), 0], "")),
            (1, lambda: (12330, [0, rng.between(CALLED, COMMON), 0], "") if not self.called else (11410, [1], "")),
            (1, lambda: (10320, [0, 0, self.game.item(), 0, 3], "")),
            (1, lambda: (3013, [20, 0, result, 2, number(rng)], "")),
            (1, lambda: (12320, [0, rng.below(2), rng.pick(list(EVENTS))], "")),
            (1, lambda: (3019, [3, 10220, 6, 9, 0, 0, result, result, 0, 0, 77, 0, 0, 0], "")),
            (1, lambda: (4711, [1, 2, 3], ""))])()
        if self.parallel and code in (12330,) and self.called:
            code, values = 11410, [0]
        self.set(result + 1, 1)
        code_mode, code = self.arg(code)
        string_mode, string, text = self.name(text) if text else (0, 0, "")
        modes = code_mode | how << 4 | string_mode << 12
        if how <= 1:
            # From a list of variables, whose first number and length can be in variables, too
            first = rng.between(LISTS[0], LISTS[1] - len(values))
            for i, value in enumerate(values):
                self.set(first + i, value)
            length_mode, length = self.arg(len(values))
            self.add(3019, modes | length_mode << 8, code, self.put(first) if how else first, length, string, 0, string=text)
        elif how == 3:
            # Every parameter with a mode of its own
            pairs = [self.arg(value) for value in values]
            packs = [sum(mode << 4 * k for k, (mode, _) in enumerate(pairs[i:i + 4])) for i in range(0, len(pairs), 4)]
            numbers = [value for _, value in pairs]
            self.add(3019, modes, code, 5 + len(numbers), len(numbers), string, *numbers, *packs, string=text)
        else:
            maker = Expression(self)
            data = []
            for value in values:
                if rng.percent(30):
                    data += [VAR, *maker.constant(self.put(value))]
                elif rng.percent(20):
                    data += [48, *maker.constant(value - 3), U8, 3]
                else:
                    data += maker.constant(value)
            self.add(3019, modes, code, 0, 0, string, *packed(data), string=text)

    def unknown(self):
        """Commands that this engine does not have or knows by their name only"""
        rng = self.rng
        self.add(rng.pick([3022, 3023, 3024, 3027, 3028, 3029, 3030, 3031, 3032, 3033, 3034, 3035, 3036, 3037, 3038]),
                 *(rng.below(10) for _ in range(rng.below(9))), string=rng.pick(["", "x"]))

    # ---------------- strings

    def source(self):
        """(number, text) of a string that is there and that nobody changes"""
        number = self.rng.between(*SOURCES)
        return number, self.game.sources[number]

    def place_for(self, text):
        """The number of a string that has the text when the next command runs"""
        place = self.name_place()
        self.strings(0, place, [0], string=text)
        return place

    def string_args(self, *texts):
        """(modes, parameters, text of the command) for several strings of one command: those that are written in the
        command itself stand there one after the other, with their lengths as parameters"""
        modes, args, literal = [], [], ""
        for text in texts:
            mode = self.rng.pick([0, 0, 1, 2])
            if mode == 0:
                literal += text
                args.append(len(text))
            else:
                known = [number for number, source in self.game.sources.items() if source == text]
                place = known[0] if known else self.place_for(text)
                args.append(place if mode == 1 else self.put(place))
            modes.append(mode)
        return modes, args, literal

    def any_text(self):
        rng = self.rng
        return rng.pick(list(self.game.sources.values())) if rng.percent(70) else self.words()

    def string_value(self):
        """(sub-operation, flags, modes, parameters, text): what a string can be set to"""
        rng, game = self.rng, self.game
        kind = rng.weighted([(4, "text"), (3, "codes"), (3, "number"), (2, "switch"), (4, "name"), (2, "description"), (3, "cat"), (4, "insert"),
                             (4, "replace"), (4, "part"), (3, "join"), (2, "file"), (3, "remove"), (5, "regex")])
        size = rng.weighted([(2, 0), (2, rng.between(-20, 20))])
        if kind == "text":
            mode, value, text = self.name(self.any_text())
            size_mode, size = self.arg(size)
            return 0, 0, [mode, size_mode], [value, size], text
        if kind == "codes":
            # Codes of messages, which are replaced only with the flag for it
            text = " ".join(rng.pick([f"\\v[{rng.between(*NUMBERS)}]", f"\\n[{rng.between(0, battle.ACTORS)}]", f"\\t[{rng.between(*SOURCES)}]",
                                      f"\\s[{rng.between(1, SWITCHES)}]", f"\\v[\\v[{rng.between(*POINTERS)}]]", "\\c[3]", "\\\\", "plain", "\\n[99]",
                                      "\\q"]) for _ in range(rng.between(1, 4)))
            return 0, rng.pick([4, 4, 6, 2, 0]), [0, 0], [0, 0], text
        if kind == "number":
            modes, values = self.args(number(rng), size, modes=(0, 1, 1, 2, 3))
            return 1, 0, [modes & 15, modes >> 4], values, ""
        if kind == "switch":
            switch = rng.between(1, SWITCHES)
            return 2, 0, *rng.pick([([0], [switch, size]), ([1], [self.put(switch), size])]), ""
        if kind == "name":
            what = rng.below(19)
            limits = {0: battle.ACTORS, 1: battle.SKILLS, 2: battle.ITEMS, 13: COMMON}
            mode, value = self.arg(rng.weighted([(12, rng.between(1, limits.get(what, 6))), (1, 0 if what != 13 else 99), (1, 999)]))
            return 3, 0, [0, mode], [what, value, rng.below(2)], ""
        if kind == "description":
            what = rng.pick([0, 1, 2, 18, 5])
            mode, value = self.arg(rng.between(1, 6))
            return 4, 0, [0, mode], [what, value, rng.below(2)], ""
        if kind == "cat":
            return 6, 0, *self.string_args(self.any_text(), self.words(), self.any_text())
        if kind == "insert":
            base, more = self.any_text(), self.words()
            modes, args, text = self.string_args(base, more)
            mode, index = self.arg(rng.weighted([(6, rng.below(len(base) + 1)), (1, len(base) + 3), (1, -2)]))
            return 7, 0, [modes[0], mode, modes[1]], [args[0], index, args[1]], text
        if kind == "replace":
            base = self.any_text()
            return 8, 0, *self.string_args(base, rng.pick([self.piece(base), "nothing like it", "e"]), rng.pick(["", "<>", "ee", self.words()]))
        if kind in ("part", "remove"):
            source, base = self.source()
            mode, source = rng.pick([(1, source), (2, self.put(source))])
            modes, (index, length) = self.args(rng.weighted([(8, rng.below(len(base) + 1)), (1, -3), (1, 99)]),
                                               rng.weighted([(8, rng.below(9)), (1, -1), (1, 99)]))
            return 9 if kind == "part" else 13, 0, [mode, modes & 15, modes >> 4], [source, index, length], ""
        if kind == "join":
            mode, value, text = self.name(rng.pick([", ", "-", "", " and "]))
            first = rng.between(*rng.pick([NUMBERS, SOURCES]))
            of_variables = rng.below(2)
            first_mode, first = rng.pick([(0, first), (1, self.put(first))])
            count_mode, count = self.arg(rng.between(0, 5))
            return 10, 0, [mode, 2 * of_variables + first_mode, count_mode], [value, first, count], text
        if kind == "file":
            mode, value, text = self.name(rng.weighted([(5, "lines"), (3, "ansi"), (3, "utf8"), (3, "marked"), (1, "missing"), (4, "written")]))
            return 12, 0, [mode, 0], [value, rng.below(2)], text
        base = self.any_text()
        return 14, rng.pick([0, 0, 8]), *self.string_args(base, rng.pick(PATTERNS), rng.pick(["", "#", "[$1]", "<$&>", "$$", "$2$1", "ö"]))

    def piece(self, text):
        first = self.rng.below(len(text))
        return text[first:first + self.rng.between(1, 3)]

    def string_place(self, count=1):
        """(mode, first, last): one or several strings that get something"""
        rng = self.rng
        first = self.text_result(count)
        last = first + count - 1
        if count == 1:
            mode = rng.pick([SINGLE, SINGLE, INDIRECT])
        else:
            mode = rng.pick([SPAN, INDIRECT_SPAN])
            if rng.percent(20):
                first, last = last, first
        return mode, *((self.put(first), self.put(last)) if mode >= INDIRECT else (first, last))

    def string_set(self):
        rng = self.rng
        operation = rng.weighted([(4, 0), (1, 1)])
        mode, first, last = self.string_place(rng.weighted([(5, 1), (1, rng.between(2, 4))]))
        if operation:
            self.strings(0, first, [0], string=self.words(), second=last, mode=mode)
        fn, flags, modes, args, text = self.string_value()
        self.strings(operation, first, args, modes, text, fn, flags, last, mode)

    def string_get(self):
        """What strings are asked for"""
        rng = self.rng
        kind = rng.weighted([(3, "number"), (2, "length"), (3, "find"), (3, "split"), (2, "write"), (3, "lines"), (4, "search"), (4, "match")])
        count = rng.weighted([(4, 1), (1, rng.between(2, 3))])
        source, text = self.source()
        first = min(source, SOURCES[1] - count + 1)
        text = self.game.sources[first]
        mode, a, b = (SINGLE, first, first) if count == 1 else (SPAN, first, first + count - 1)
        if rng.percent(25):
            mode, a, b = mode + 2, self.put(a), self.put(b)
        flags = rng.weighted([(4, 0), (1, 2), (1, 4), (1, 6)])
        begin_mode, begin = self.arg(rng.weighted([(5, 0), (2, rng.below(len(text) + 1)), (1, -1)]))
        result = self.results(count)
        result_mode, result_ = self.arg(result, (0, 0, 1))
        needle = rng.pick([self.piece(text), "e", "nothing", ""])
        if kind == "number":
            self.strings(2, a, [result], (), "", 0, flags, b, mode)
        elif kind == "length":
            self.strings(3, a, [result], (), "", 0, flags, b, mode)
        elif kind == "find":
            how, value, literal = self.name(needle)
            self.strings(4, a, [value, result_, begin], [how, result_mode, begin_mode], literal, 0, flags & 4, b, mode)
        elif kind == "split":
            how, value, literal = self.name(rng.pick([",", " ", "e", "; ", ""]))
            target_mode, target = self.arg(self.text_result(12), (0, 0, 1))
            self.strings(5, a, [value, target, result_], [how, target_mode, result_mode], literal, 0, flags, b, mode)
        elif kind == "write":
            how, value, literal = self.name(rng.pick(["written", "written", "other", "folder/deep", "both*"]))
            self.strings(7, first, [value, rng.below(2)], [how, 0], literal, 0, 0)
        elif kind == "lines":
            pile, target = self.text_result(2), self.text_result()
            self.strings(0, pile, [0, 1], [0, 0], rng.pick(["lines", "utf8"]), 12)
            self.strings(8, pile, [target], [0], "", 0, 0, pile + rng.below(3), rng.pick([SINGLE, SPAN]))
        else:
            how, value, literal = self.name(rng.pick(PATTERNS))
            self.strings(9 if kind == "search" else 10, a, [value, result_, begin, self.text_result()], [how, result_mode, begin_mode], literal, 0,
                         flags & 4, b, mode)

    # ---------------- pictures

    def picture_id(self):
        return self.rng.between(1, LAST_PICTURE)

    def tones(self, percent=35):
        rng = self.rng
        return [rng.between(0, 200) if rng.percent(percent) else 100 for _ in range(4)]

    def plain_picture(self):
        rng = self.rng
        return [self.picture_id(), 0, rng.between(0, 320), rng.between(0, 240), 0, rng.pick([100, 50, 200]), rng.pick([0, 0, 30]), 1, *self.tones(), 0, 0,
                0]

    def show_picture(self):
        rng = self.rng
        if not self.game.has_strings:
            return self.add(11110, *self.plain_picture(), string=rng.pick(["pic0", "pic1", "missing"]))
        id_mode, number = self.arg(self.picture_id())
        sheet = rng.percent(45)
        name_mode, name, text = self.name(rng.weighted([(6, "sheet")] if sheet else [(4, "pic0"), (4, "pic1"), (2, "pic2"), (1, "missing")]))
        colour_mode = rng.weighted([(3, 0), (1, 1)]) * (not self.game.plain)
        colours = self.tones()
        if colour_mode:
            colours = [self.put(value) for value in colours]
        place_mode = rng.below(2)
        x, y = rng.between(-20, 320), rng.between(-20, 240)
        if place_mode:
            x, y = self.put(x), self.put(y)
        size_mode, size = self.arg(rng.pick([100, 100, rng.between(10, 250), 0, 3000]))
        height_mode, height = self.arg(rng.between(10, 250))
        size_modes = size_mode | (rng.percent(35) and 16 << 0 | height_mode << 5)
        light_mode, light = self.arg(rng.pick([0, 0, rng.below(101)]))
        effect = rng.weighted([(3, 0), (1, 1), (1, 2), (3, 3)])
        power = rng.between(-9, 9) if effect in (1, 2) else rng.between(-400, 400)
        angle_modes = 0
        divisor = rng.pick([0, 1, 1, 4, 10])
        if effect == 3:
            angle_modes, (power, divisor) = self.args(power, divisor)
        flags = rng.weighted([(4, 0), (1, 1), (1, 2), (1, 3)]) | rng.weighted([(3, 0), (1, 16)]) | rng.weighted([(3, 0), (1, 32)])
        cols, rows, kind, frame = (4, 3, rng.below(3), rng.between(1, 12)) if sheet else (0, 0, 0, 0)
        if self.game.odd_frames and rng.percent(30):
            frame = rng.pick([0, 13, 99, -1])
        if kind == 1:
            frame = self.put(frame)
        digits, digits_from = 0, 0
        if rng.percent(10):
            text, name_mode, digits, digits_from = "picX", 0, 1, self.put(rng.below(3))
        values = [number, place_mode | rng.below(9) << 8, x, y, int(rng.percent(15)), size, light, rng.below(2), *colours, effect, power,
                  flags << 8 | rng.pick([0, 0, 50]), divisor, angle_modes, id_mode | name_mode << 8 | colour_mode << 12, digits, digits_from,
                  size_modes, light_mode, cols, rows, kind, frame, rng.below(2), rng.between(0, 9), rng.between(0, 9), rng.pick([0, 97, 112, 113, 1]),
                  name, height]
        if rng.percent(10) and not name_mode:
            values = values[:rng.pick([17, 18, 22, 27, 30])]
        return self.add(11110, *values, string=text)

    def move_picture(self):
        rng = self.rng
        if not self.game.has_strings:
            return self.add(11120, self.picture_id(), 0, rng.between(-20, 320), rng.between(-20, 240), 0, rng.between(10, 250), rng.below(101), 0,
                            *self.tones(), 0, 0, rng.between(0, 5), 0)
        id_mode, number = self.arg(self.picture_id())
        effect = rng.weighted([(3, 0), (1, 1), (1, 2), (3, 3)])
        power = rng.between(-9, 9) if effect in (1, 2) else rng.between(-400, 400)
        angle_modes, divisor = 0, rng.pick([0, 1, 4])
        if effect == 3:
            angle_modes, (power, divisor) = self.args(power, divisor)
        time_mode, duration = self.arg(rng.weighted([(3, rng.between(0, 5)), (3, -rng.between(1, 30))]))
        place_mode = rng.below(2)
        x, y = rng.between(-20, 320), rng.between(-20, 240)
        if place_mode:
            x, y = self.put(x), self.put(y)
        colours, colour_mode = self.tones(), rng.weighted([(3, 0), (1, 1)]) * (not self.game.plain)
        if colour_mode:
            colours = [self.put(value) for value in colours]
        size_mode, size = self.arg(rng.between(10, 250))
        height_mode, height = self.arg(rng.between(10, 250))
        light_mode, light = self.arg(rng.below(101))
        flags = rng.below(4) | rng.weighted([(3, 0), (1, 16)]) | rng.weighted([(3, 0), (1, 32)])
        options = int(rng.percent(15)) | (rng.pick([2, 4, 8, 16, 32, 64, 256]) if rng.percent(25) else 0)
        values = [number, place_mode | rng.below(9) << 8, x, y, angle_modes, size, light, divisor, *colours, effect, power, duration, options, flags << 8,
                  id_mode | time_mode << 8 | colour_mode << 12, height, 0, size_mode | (rng.percent(35) and 16 | height_mode << 5), light_mode]
        if rng.percent(10):
            values = values[:rng.pick([16, 17, 18, 21])]
        return self.add(11120, *values)

    def erase_picture(self):
        rng = self.rng
        kind = rng.weighted([(2, 0), (2, 1), (1, 2), (1, 3), (2, 4), (1, 5)])
        first = self.picture_id()
        if self.game.kind != "2003e":
            return self.add(11130, first)  # all others know the number only
        last = min(LAST_PICTURE, first + rng.below(3))
        values = {0: lambda: (first, last), 1: lambda: (self.put(first), 0), 2: lambda: (first, last), 3: lambda: (self.put(first), self.put(last)),
                  4: lambda: (self.put(self.put(first)), 0), 5: lambda: (first, 0)}[kind]()
        return self.add(11130, values[0], kind, values[1])

    def number_picture(self):
        """Pictures get other numbers"""
        rng = self.rng
        kind = rng.weighted([(20, rng.below(3)), (1, 3)])
        size = rng.weighted([(1, 0), (6, rng.between(1, 3))])
        first = rng.between(1, LAST_PICTURE - 2)
        second = rng.between(-3, 3) if kind == 2 else rng.between(1, LAST_PICTURE - 2)
        if rng.percent(8):
            second = -5
        modes, (first, size, second) = self.args(first, size, second)
        self.add(3017, kind, modes, first, size, second, rng.below(2))

    def picture_info(self):
        rng = self.rng
        kind = rng.weighted([(30, rng.below(3)), (1, 4)])
        mode, number = self.arg(rng.weighted([(20, self.picture_id()), (1, 77), (1, 0)]))
        first = self.results(4)
        self.add(3008, mode, kind, rng.weighted([(20, rng.below(3)), (1, 3)]), number, first, first + 1, first + 2, first + 3)

    def window_picture(self):
        """A picture of a string: ShowStringPicture"""
        rng = self.rng
        lines = [rng.pick([self.words(), rng.pick(SENTENCES), f"\\v[{rng.between(*NUMBERS)}] \\c[{rng.below(20)}]x", "\\t[1]", "\\n[1]", "$A \\$",
                           "\\s[3]a\\_b"])
                 for _ in range(rng.weighted([(4, 1), (2, 2), (1, 5)]))]
        text = "\n".join(lines)
        text_mode, text_number, literal = 0, 0, text
        if rng.percent(40):
            text_mode = rng.between(1, 2)
            text_number, literal = self.place_for(text), rng.pick(["", "not this"])
            if text_mode == 2:
                text_number = self.put(text_number)
        system_mode, system = 0, rng.weighted([(4, "sys0"), (2, "sys1"), (2, ""), (1, "missing")])
        if rng.percent(35):
            system_mode, number = 1, self.place_for(system)
            if rng.percent(40):
                system_mode, number = 2, self.put(number)
            system = letters(number)
        font_mode, font = 0, ""
        if rng.percent(20):
            font_mode, font = 1, letters(self.place_for(rng.pick(["", "RPG2000", "Unknown"])))
        string = "".join((rng.pick(["", "", "x"]), DELIMITERS[text_mode], literal, DELIMITERS[system_mode], system, DELIMITERS[font_mode], font,
                          DELIMITERS[0]))
        effect = rng.weighted([(4, 0), (1, 1), (1, 2), (2, 3)])
        power, divisor, angle_modes = rng.between(-9, 9), 0, 0
        if effect == 3:
            angle_modes, (power, divisor) = self.args(rng.between(-400, 400), rng.pick([0, 1, 10]))
        id_mode, number = self.arg(self.picture_id())
        place_mode = rng.below(2)
        x, y = rng.between(0, 320), rng.between(0, 240)
        if place_mode:
            x, y = self.put(x), self.put(y)
        zoom_mode, zoom = self.arg(rng.pick([100, 100, 100, rng.between(20, 200)]))
        light_mode, light = self.arg(rng.pick([0, 0, 40]))
        width, height = rng.weighted([(4, (0, 0)), (4, (rng.between(1, 200), rng.between(1, 100))), (1, (-1, 5))])
        size_mode = rng.below(2)
        if size_mode:
            width, height = self.put(width), self.put(height)
        font_size_mode, font_size = self.arg(rng.pick([0, 12, 12, 8, 20]))
        modes = id_mode | place_mode << 4 | zoom_mode << 8 | light_mode << 12 | size_mode << 16 | font_size_mode << 20 | rng.below(9) << 24
        look = (int(rng.percent(15)) | rng.below(4) << 8 | rng.percent(20) << 12 | rng.percent(20) << 13 | rng.percent(20) << 14 | rng.percent(20) << 15 |
                rng.percent(20) << 16 | angle_modes << 24)
        flips = rng.weighted([(5, 0), (1, 1), (1, 2), (1, 3)]) | rng.weighted([(5, 0), (1, 16)]) | rng.weighted([(5, 0), (1, 32)])
        spaces = int(rng.percent(50)) | rng.pick([0, 0, 1, 3]) << 8 | rng.pick([0, 0, 4, 10]) << 16
        values = [modes, number, x, y, zoom, light, *self.tones(), effect, power, flips, look, spaces, rng.between(1, 9), rng.between(1, 9),
                  rng.pick([0, 97, 113]),
                  width, height, font_size, divisor, text_number]
        if rng.percent(25):
            height_mode, value = self.arg(rng.between(20, 200))
            values[0] |= 0x10000000 | height_mode << 29
            if values[0] >= 1 << 31:
                values[0] -= 1 << 32
            values.append(value)
        if rng.percent(3):
            string = string[:string.index(DELIMITERS[system_mode], 1)] if DELIMITERS[system_mode] in string[1:] else ""
        self.add(3007, *values, string=string)

    # ---------------- pixels

    def pixels_to_variables(self):
        """Pixels of the screen or of a picture"""
        rng = self.rng
        if self.game.odd_frames:
            return self.show_picture()
        width, height = rng.between(1, 8), rng.between(1, 6)
        first = rng.between(LISTS[0], LISTS[1] - 50)
        if rng.percent(40):
            modes, (x, y, width, height) = self.args(rng.between(-3, 318), rng.between(-3, 238), width, height)
            self.add(3021, modes, 3, rng.below(2), x, y, width, height, first)
        else:
            modes, values = self.args(self.picture_id(), rng.between(-3, 60), rng.between(-3, 60), width, height, first)
            self.add(3008, modes, 3, rng.below(4), *values)
        return None

    def variables_to_pixels(self):
        rng = self.rng
        if self.game.odd_frames or not self.game.paints:
            return self.move_picture()
        width, height = rng.between(1, 12), rng.between(1, 4)
        first = rng.between(LISTS[0], LISTS[1] - 50)
        if rng.percent(60):
            colour = rng.pick([0xFF, 0x80, 0xC0]) << 24 | rng.below(1 << 24)
            self.add(10220, 1, first, first + rng.between(3, 47), 0, 0, colour - (1 << 32) if colour >> 31 else colour, 0)
        if rng.percent(30):
            self.add(3013, 5, 0, first, 12, rng.between(-(1 << 24), 1 << 24))
        flags = rng.below(4)
        low = -3 if flags else 0  # the original clears pixels before the picture as well, whatever is there
        modes, values = self.args(self.picture_id(), rng.between(low, 60), rng.between(low, 60), width, height, first)
        return self.add(3025, modes, *values, flags)

    def picture_file(self):
        rng = self.rng
        if self.game.odd_frames:
            return self.erase_picture()
        kind = rng.weighted([(3, 0), (6, 1), (1, 2)])
        mode, number = self.arg(self.picture_id())
        name_mode, name, text = self.name(rng.pick(["shot", "saved.png", "Picture/new", "Picture/pic1", ""]))
        return self.add(3026, mode | name_mode << 4, kind, number, name, rng.below(4), string=text)

    # ---------------- the map and what the game knows

    def rewrite_map(self):
        rng = self.rng
        upper = rng.below(2)
        x, y, width, height = rng.between(-1, WIDTH - 1), rng.between(-1, HEIGHT - 1), rng.between(1, 6), rng.between(1, 5)
        lower_tiles = [5000 + rng.below(144), 4000 + 50 * rng.below(12) + rng.below(47), 1000 * rng.below(3) + 50 * rng.below(20),
                       3000 + 50 * rng.below(3)]
        tile = 10000 + rng.below(144) if upper else rng.pick(lower_tiles)
        several = rng.percent(40)
        if several:
            tile, count = rng.between(LISTS[0], LISTS[1] - 30), width * height
            self.add(3013, 5, 0, tile, count, 10000 if upper else rng.pick([4000, 5000, 0]))
        modes, values = self.args(tile, x, y, width, height)
        self.add(3015, modes, int(several), upper, *values, rng.below(2))

    def game_info(self):
        rng, game = self.rng, self.game
        kind = rng.weighted([(2, 0), (4, 1), (1, 2), (3, 4), (1, 5), (3, 6), (5, 7), (2, 8), (1, 9), (2, 10), (1, 11)])
        first, text = self.results(5), self.text_result()
        if kind == 1:
            x, y = rng.below(WIDTH - 5), rng.below(HEIGHT - 4)
            modes, values = self.args(x, y, rng.between(0, 5), rng.between(1, 4))
            self.add(3021, modes, 1, rng.below(2), *values, rng.between(LISTS[0], LISTS[1] - 30))
        elif kind == 4:
            mode, depth = self.arg(rng.weighted([(4, 0), (2, 1), (1, 5)]))
            self.add(3021, mode << 8, 4, first, 0, depth)
        elif kind == 6:
            mode, actor = self.arg(rng.weighted([(9, rng.between(1, battle.ACTORS)), (1, 99)]))
            self.add(3021, mode, 6, text, first, rng.below(2), actor, rng.below(2))
        elif kind == 7:
            of_event = rng.below(2)
            mode, who = self.arg(rng.pick([PLAYER, 10002, 10003, 10004, 77, *EVENTS]) if of_event else rng.between(1, battle.ACTORS))
            self.add(3021, mode, 7, text, first, of_event, who, rng.below(2))
        elif kind == 10:
            self.add(3021, 0, 10, text, first)
        else:
            self.add(3021, 0, kind, first)

    def pan(self):
        rng = self.rng
        if self.place != "event 1":
            return self.flash_character()  # two of them at once end the original, see below
        kind = rng.weighted([(6, rng.between(4, 7)), (1, 0), (1, 1), (1, 3)])
        h, v, speed = rng.between(-150, 150), rng.between(-100, 100), rng.between(0, 60)
        options = rng.pick([0, 2, 4, 6])
        if rng.percent(25) and kind >= 3:
            # A pan with waiting: the original divides by its speed, which must be one step in every frame at least
            options |= 1
            speed = max(1, speed)
            if kind in (5, 7):
                self.add(11060, 6, 0, 0, 0, 0, 0)
                self.add(11410, 0)
                self.add(11410, 0)
                kind, h = 5, rng.pick([-3, 3]) * (speed + 1)
        elif kind in (4, 6) and rng.percent(70):
            speed = rng.between(200, 4000)
        modes, (h, v, speed) = self.args(h, v, speed)
        return self.add(11060, kind, modes, h, v, options, speed)

    def flash_character(self):
        rng = self.rng
        modes, (event, *colour) = self.args(some_character(rng), *(rng.between(0, 31) for _ in range(4)))
        self.add(11320, event, *colour, rng.between(1, 6), int(rng.percent(20)), modes)

    def trade_places(self):
        rng = self.rng
        modes, events = self.args(rng.pick(list(EVENTS)), rng.pick([PLAYER, *EVENTS]))
        self.add(10870, *events, modes)

    def move_character(self):
        rng = self.rng
        mode, event = self.arg(rng.pick(list(EVENTS) if self.game.walks else [PLAYER, *EVENTS]))
        route = [rng.pick([0, 1, 2, 3, 8, 11, 12, 13, 14, 15, 16, 17, 23, 24, 25, 28, 30, 31, 36, 37, 38, 39]) for _ in range(rng.between(1, 5))]
        self.add(11330, event, rng.between(4, 8), int(rng.percent(20)) | mode << 8, 1, *route)

    # ---------------- names from strings

    def named(self):
        """Ordinary commands whose names and numbers come from strings and variables"""
        rng, game = self.rng, self.game
        kind = rng.below(12)
        actor = rng.weighted([(12, rng.between(1, battle.ACTORS)), (1, 99)])
        if kind == 0:
            mode, name, text = self.name(rng.pick(["face0", "face0", "", "missing"]))
            index_mode, index = self.arg(rng.below(16))
            self.add(10130, index, rng.below(2), rng.below(2), mode | index_mode << 4, name, string=text)
        elif kind in (1, 2):
            mode, name, text = self.name(self.words())
            actor_mode, actor = self.arg(actor)
            self.add(10610 if kind == 1 else 10620, actor, actor_mode | mode << 4, name, string=text)
        elif kind in (3, 4):
            mode, name, text = self.name("chara0" if kind == 3 else "face0")
            modes, (actor, index) = self.args(actor, rng.below(8))
            modes = modes & 15 | mode << 4 | (modes >> 4) << 8
            if kind == 3:
                self.add(10630, actor, index, rng.below(2), modes, name, string=text)
            else:
                self.add(10640, actor, index, modes, name, string=text)
        elif kind in (5, 6, 7, 8):
            music = kind in (5, 7)
            mode, name, text = self.name(rng.pick(["mus0", "mus0", "(OFF)", ""]) if music else rng.pick(["snd0", "snd1", "(OFF)"]))
            values = [rng.below(100), rng.between(50, 150), rng.below(101)]
            modes, values = self.args(*([rng.below(2000)] if music else []), *values)
            modes = modes << 4 | mode
            if kind in (7, 8):
                self.add(10660 if music else 10670, rng.below(7 if music else 12), *values, modes, name, string=text)
            else:
                self.add(11510 if music else 11550, *values, modes, name, string=text)
        elif kind == 9:
            mode, name, text = self.name(rng.pick(["sys0", "sys1", "sys1"]))
            self.add(10680, rng.below(2), rng.below(2), mode, name, string=text)
        elif kind == 10:
            mode, number = self.arg(rng.weighted([(9, 1), (3, 2), (1, 9)]))
            self.add(11710, number, mode)
        else:
            mode, name, text = self.name(rng.pick(["sky0", "sky0", "sky1", "missing"]))
            modes, (h, v) = self.args(rng.between(-5, 5), rng.between(-5, 5))
            self.add(11720, 1, 1, rng.below(2), h, rng.below(2), v, mode | (modes & 15) << 16 | (modes >> 4) << 24, name, string=text)

    def valued(self):
        """Ordinary commands that take more from variables than RPG Maker has"""
        rng, game = self.rng, self.game
        kind = rng.below(9)
        if kind == 0:
            mode, seconds = self.arg(rng.between(1, 30))
            self.add(10230, 0, mode, seconds, 0, 0, 0)
            self.add(10230, rng.pick([1, 1, 2]), 0, 0, 1, 1, 0)
        elif kind == 1:
            mode, member = self.arg(rng.pick([a for a in range(1, battle.ACTORS + 1) if a not in game.party] or [1]))
            self.add(10330, rng.weighted([(3, 0), (1, 1)]), mode, member)
        elif kind == 2:
            mode, skill = self.arg(rng.between(1, battle.SKILLS))
            self.add(10440, rng.below(2), rng.between(1, battle.ACTORS), rng.below(2), mode, skill)
        elif kind == 3:
            mode, item = self.arg(game.item(battle.WEAPON, battle.ARMOR, battle.SHIELD))
            self.add(10450, 1, rng.between(1, battle.ACTORS), 0, mode, item)
        elif kind == 4:
            mode, amount = self.arg(rng.between(1, 30))
            self.add(rng.pick([10460, 10470]), 0, 0, rng.below(2), mode, amount, 0)
        elif kind == 5:
            place_mode, (map_, x, y) = rng.below(2), (1, rng.below(WIDTH), rng.below(HEIGHT))
            if place_mode:
                map_, x, y = self.put(map_), self.put(x), self.put(y)
            self.add(10850, rng.below(3), place_mode, map_, x, y)
        elif kind == 6:
            place_mode, x, y = rng.pick([0, 1, 2]), rng.below(WIDTH), rng.below(HEIGHT)
            if place_mode:
                x, y = self.put(x), self.put(y)
            if place_mode == 2:
                x, y = self.put(x), self.put(y)
            if rng.percent(50):
                self.add(10860, rng.pick(list(EVENTS)), place_mode, x, y)
            else:
                self.add(rng.pick([10910, 10920]), place_mode, x, y, self.results())
        elif kind == 7:
            mode, value = self.arg(rng.between(1, 3000))
            self.add(10310, rng.below(2), mode, value)
        else:
            mode, amount = self.arg(rng.between(1, 200))
            self.add(rng.pick([10410, 10420]), 1, rng.between(1, battle.ACTORS), 0, mode, amount if mode or rng.percent(50) else 3, 0)

    # ---------------- saving

    def save(self):
        rng = self.rng
        mode, slot = self.arg(rng.weighted([(12, rng.between(1, 4)), (1, 0), (1, -1)]))
        self.add(3002, mode, slot, rng.below(2), self.results())

    def save_info(self):
        rng = self.rng
        mode, slot = self.arg(rng.weighted([(9, rng.between(1, 4)), (2, 9), (1, 0)]))
        first = self.results(4)
        picture_mode = rng.below(2)
        pictures = [rng.pick([0, self.picture_id()]) for _ in range(4)]
        if picture_mode:
            pictures = [self.put(number) for number in pictures]
        self.add(3001, mode, slot, first, first + 1, first + 2, first + 3, 0, picture_mode, *pictures)

    def global_save(self):
        """Switches and variables that all saved games share"""
        rng = self.rng
        kind = rng.weighted([(1, 0), (1, 1), (2, 2), (1, 3), (4, 4), (5, 5), (1, 6)])
        if kind == 1 and rng.percent(50):
            self.add(3016, 2)
        of_variables = rng.weighted([(1, 0), (2, 1)])
        length = rng.weighted([(6, rng.between(1, 6)), (1, 0)])
        if kind == 4:
            here = self.results(6) if of_variables else rng.between(21, SWITCHES - 6)
        else:
            here = rng.between(*NUMBERS) if of_variables else rng.between(1, SWITCHES - 6)
        modes, values = self.args(here, rng.between(1, 12), length)
        self.add(3016, kind, modes if kind in (4, 5) else 0, of_variables, *values)

    def load(self):
        """Loads what the script has saved before. The script goes on behind its command for saving, but the first
        time only."""
        rng = self.rng
        slot = rng.between(5, 6)
        self.game.loads += 1
        shared = 20 + self.game.loads  # variable of the global save: 1 when the game was loaded
        self.add(3002, 0, slot, 1, self.results())
        first = self.results()
        self.add(3016, 4, 0, 1, first, shared, 1)
        self.add(12010, 1, first, 0, 0, 0, 0)
        self.indent += 1
        self.add(3016, 5, 0, 1, self.put(1), shared, 1)
        self.add(3016, 3)
        mode, value = self.arg(slot)
        self.add(3003, mode, value, rng.below(2))
        self.add(10)
        self.indent -= 1
        self.add(22011)

    def end_load(self):
        self.add(3004)

    # ---------------- keys and the mouse

    def raw_keys(self):
        rng = self.rng
        kind = rng.weighted([(2, 0), (1, 1), (6, 2), (1, 3)])
        if kind == 2:
            for _ in range(rng.between(1, 4)):
                mode, key = self.arg(rng.pick(VIRTUAL_KEYS))
                self.add(3014, 2, self.results(), mode, key)
        else:
            self.add(3014, kind, LISTS[0], 0, 0)

    def mouse(self):
        first = self.results(2)
        if self.rng.percent(10):
            self.add(3006, *self.args(100, 50)[:1], 100, 50)
        else:
            self.add(3005, first, first + 1)

    def keys(self):
        """KeyInputProc with the buttons of the mouse"""
        rng = self.rng
        wait = int(rng.percent(25) and self.asked)
        values = [self.results(), wait, rng.below(2)] + [rng.below(4) for _ in range(11)]
        values[7] = self.results() if values[8] else 0
        if wait:
            values[3] |= 1
        self.add(11610, *values)

    # ---------------- messages

    def message_text(self):
        rng = self.rng
        numbers = NUMBERS
        codes = [
            lambda: f"\\t[{rng.weighted([(8, rng.between(*SOURCES)), (1, EMPTY), (1, 199)])}]", lambda: f"\\T[\\v[{self.put(rng.between(*SOURCES))}]]",
            lambda: f"\\v[{rng.between(*numbers)}]", lambda: f"\\V[\\v[{rng.between(*POINTERS)}]]", lambda: f"\\v[1\\v[{SMALL[0] + 2}]]",
            lambda: f"\\n[{rng.weighted([(9, rng.between(0, battle.ACTORS)), (1, 88)])}]", lambda: f"\\n[\\v[{self.put(1)}]]",
            lambda: f"\\c[{rng.below(20)}]",
            lambda: f"\\c[\\v[{SMALL[0] + rng.below(9)}]]", lambda: f"\\s[{rng.between(1, 8)}]", lambda: "\\$", lambda: "\\_", lambda: "$A", lambda: "\\.",
            lambda: "\\>", lambda: "\\<", lambda: f"\\c[{rng.below(9)},{rng.below(9)}]",
        ]
        words = [rng.pick(WORDS) if rng.percent(55) else rng.pick(codes)() for _ in range(rng.between(1, 5))]
        return " ".join(words)

    def message(self):
        rng = self.rng
        if not self.asked:
            return self.string_set() if self.game.has_strings else self.show_picture()
        if rng.percent(25):
            self.add(10120, int(rng.percent(30)), rng.below(3), rng.below(2), rng.below(2))
        texts = [self.message_text() for _ in range(rng.weighted([(4, 1), (2, 2), (1, 5)]))]
        kind = rng.weighted([(5, "text"), (2, "choice"), (2, "number")])
        self.add(10110, string=texts[0])
        for text in texts[1:]:
            self.add(20110, string=text)
        if kind == "number":
            self.add(10150, rng.between(1, 7), self.results())
        elif kind == "choice":
            result = self.results()
            names = [rng.pick(["Yes", "No", f"\\t[{rng.between(*SOURCES)}]", f"\\v[{rng.between(*NUMBERS)}]", "\\n[1]"]) for _ in range(rng.between(2, 4))]
            self.add(10140, rng.below(len(names) + 1), string="/".join(names))
            for i, name in enumerate(names):
                self.add(20140, i, string=name)
                self.block(lambda n=i: self.set(result, n + 1))
            self.add(20141)
        return None

    # ---------------- settings

    def option(self):
        rng = self.rng
        kind = rng.weighted([(2, 0), (4, 1), (1, 2), (3, 3), (3, 4), (1, 5), (1, 6), (2, 7), (1, 8)])
        if kind == 8 and rng.percent(60):
            kind = 0
        if kind == 1:
            mode, speed = self.arg(rng.weighted([(5, 0), (2, 60), (1, 30), (1, 120)]))
            self.add(3018, mode, 1, speed, rng.below(3) | rng.pick([0, 16]))
        elif kind == 7:
            mode, width = self.arg(rng.pick([48, 24, 96]))
            self.add(3018, mode, 7, width, width)
        elif kind == 3:
            self.add(3018, 0, 3, rng.below(5), 0)
        else:
            mode, value = self.arg(rng.below(2))
            self.add(3018, mode, kind, value, 0)


    def system_function(self):
        """The command that opens the menu for saving opens others in the patch; whatever it does not know it saves"""
        rng = self.rng
        if not self.asked:
            return self.variables()
        return self.add(11910, *rng.weighted([(2, [0]), (0 if self.game.paints else 6, [1]), (2, [2]), (2, [3, 1]), (1, [6]), (1, [9]), (1, [])]))

    # ---------------- battles

    def hook(self, kind=None):
        """ControlBattle: a common event that runs when something happens in a battle"""
        rng = self.rng
        kind, right = (rng.weighted([(1, 0), (3, 1), (2, 2), (2, 3), (3, 4)]), 80) if kind is None else (kind, 97)
        mode, event = self.arg(CALLED + kind if rng.percent(right) else rng.pick([0, COMMON + 9]), (0, 0, 1))
        self.add(3009, kind, mode, event, HOOKS + 6 * kind)

    def battler(self):
        """(target, mode, number): an actor, a member of the party, the party, a monster, all monsters"""
        rng, game = self.rng, self.game
        target = rng.below(5)
        number = {0: rng.weighted([(5, rng.pick(game.party)), (1, 0), (1, 99)]), 1: rng.below(len(game.party) + 1),
                  3: rng.below(self.troop_size + 1)}.get(target, 0)
        return target, *self.arg(number)

    def battle_info(self):
        rng = self.rng
        target, mode, number = self.battler()
        what = rng.weighted([(20, rng.below(3 if target in (2, 4) else 4)), (1, 7)])
        self.add(3012, target, what, mode, number, self.results(1 + max(battle.STATES, battle.ATTRIBUTES)))

    def gauge(self):
        rng = self.rng
        target, mode, number = self.battler()
        percent = rng.below(2)
        value_mode, value = self.arg(rng.pick([0, 10, 50, 100, 130, -20]) if percent else rng.pick([0, 1000, 60000, 150000, 300000, 400000]))
        self.add(3010, target, mode, number, rng.below(3), percent, value_mode, value)

    def battle_options(self):
        """ChangeBattleCommandEx: the rows, and what the first window of a battle offers"""
        rng = self.rng
        if not self.may_choose:
            return self.battle_info()  # the new window would never take a button
        return self.add(3011, rng.below(2), rng.weighted([(3, 0), (1, 1), (2, 2), (2, 4), (2, 6), (2, 8), (2, 16), (2, 24), (1, 30)]))

    def monster_value(self):
        """ControlVariables with a monster, a member of the party or an actor"""
        rng, game = self.rng, self.game
        code, number, op = rng.pick([(8, rng.below(self.troop_size + 1), rng.below(10)), (9, rng.below(len(game.party) + 1), rng.below(18)),
                                     (5, rng.pick(game.party), rng.below(18))])
        mode, number = self.arg(number)
        result = self.results()
        self.add(10220, 0, result, result, 0, code, number, op, mode)

    def fighting(self):
        """What the battle games do in their events"""
        self.some(1, 2, plain=True)

    def count_hook(self, kind):
        """What a hook does: it counts its calls, mixes all that it gets into one number and notes some of it. The hooks
        for the gauges and for damage run very often."""
        rng, game = self.rng, self.game
        first, count, mixed, at = HOOKS + 6 * kind, HOOKS + 30 + kind, HOOKS + 40 + kind, HOOKS + 50 + kind
        self.set(count, 1, 1)
        for variable in range(first, first + 6):
            self.set(mixed, 3, 3)
            self.add(10220, 0, mixed, mixed, 1, 1, variable, 0)
            self.set(mixed, 99991, 5)
        # The last five calls as they were
        self.add(10220, 0, at, at, 0, 1, count, 0)
        self.set(at, 5, 5)
        self.set(at, 6, 3)
        self.set(at, LISTS[0] + 30 * kind, 1)
        self.add(3013, 0, 1 << 8, first, 6, at)
        if kind == 0:
            if rng.percent(30):
                self.add(3010, 4 if rng.percent(50) else 2, 0, 0, 1, 0, 0, rng.pick([50, 2000]))
            return
        if kind == 1 and rng.percent(80):
            # The engine leaves the number to the event
            text = f"\\c[4]\\v[{first + 5}]" if rng.percent(50) else f"\\v[{first + 5}] {self.words()}"
            string = "".join((DELIMITERS[0], text, DELIMITERS[0], "sys1", DELIMITERS[0], DELIMITERS[0]))
            self.add(3007, 1 << 4, 9, first + 2, first + 3, 100, 0, 100, 100, 100, 100, 0, 0, 0, 1, 0, 1, 1, 0, 0, 0, 0, 1, 0, string=string)
            self.add(11120, 9, 1, first + 2, first + 4, 0, 100, 100, 0, 100, 100, 100, 100, 0, 0, 5, 0, 0)
        for _ in range(rng.weighted([(3, 0), (2, 1), (1, 2)])):
            rng.weighted([(3, Script.monster_value), (2, Script.battle_info), (2, Script.gauge), (1, Script.string_set)])(self)
        if rng.percent(20):
            self.add(11410, rng.below(2))


    # ---------------- commands of this engine

    def json(self):
        """ProcessJson on a text of its own"""
        rng, game = self.rng, self.game
        document = rng.pick(DOCUMENTS)
        operation = rng.weighted([(4, 0), (4, 1), (2, 2), (2, 3), (2, 4), (3, 5), (3, 6), (3, 7), (2, 8), (1 if rng.percent(20) else 0, 9)])
        text = json.dumps(document, ensure_ascii=False, indent=rng.pick([None, None, None, 1]))
        if rng.percent(6):
            text = rng.pick(["{broken", "", "{'a': 1}"])
        paths = json_paths(document)
        inner = [path for path, value in paths.items() if isinstance(value, (list, dict))]
        if operation == 1:
            # Only where the original can put something: numbers behind a list, names behind an object
            new = [f"{path.rstrip('/')}/{'new' if isinstance(paths[path], dict) else rng.pick([len(paths[path]), '-'])}" for path in inner]
            path = rng.pick([*paths, *new])
        elif operation in (2, 3, 6, 7) and inner and rng.percent(75):
            path = rng.pick(inner)
        else:
            path = rng.pick([*paths, *paths, "/missing", "/list/99", "/a/b/c", "/hero/none"])
        path_text = rng.weighted([(20, path), (1, ""), (1, "name")])
        kind = rng.weighted([(1, 0), (3, 1), (5 if game.has_strings else 0, 2)])
        target = {0: lambda: rng.between(21, SWITCHES), 1: self.results, 2: self.text_result}[kind]()
        if operation in (1, 6):  # the value comes from there
            if kind == 1:
                target = rng.between(*NUMBERS)
            elif kind == 2:
                target = self.place_for(rng.pick(['{"x": [1, 2]}', "[]", "null", "true", "12.5", "-3", '"quoted"', "just words", "é ö",
                                                  '[1,"b",{"c":null}]']))
        # Codes of messages in the path, prettier texts, an object around the keys
        flags = rng.weighted([(5, 0), (2, 1), (1, 2)]) | rng.weighted([(3, 0), (1, 4)]) | rng.weighted([(3, 0), (1, 8)])
        front, _, last = path_text.rpartition("/")
        if flags & 3 and last.isdecimal():
            path_text = f"{front}/\\v[{self.put(int(last))}]"
        operation_mode, operation = self.arg(operation)
        kind_mode, kind = self.arg(kind)
        target_mode, target = self.arg(target)
        path_mode, path_arg, literal = self.name(path_text)
        if path_mode == 0:
            path_arg = len(literal)
        else:
            literal = ""
        if not game.has_strings or rng.percent(15):
            source_mode, source, literal = 0, len(text), literal + text
        else:
            source_mode, source = self.arg(self.place_for(text))
            source_mode += 1
        self.add(2055, operation_mode, operation, source_mode, source, kind_mode, kind, target_mode, target, path_mode, path_arg, flags, string=literal)
        if game.has_strings and source_mode in (1, 2):
            # What has become of the text
            self.strings(0, self.text_result(), [source], [source_mode])

    def clone(self):
        """CloneMapEvent. A map without a file ends the original, and the number of the map that is there makes it load this
        map or the saved game again."""
        rng = self.rng
        map_, event = rng.weighted([(5, (0, rng.pick(list(EVENTS)))), (3, (2, rng.between(1, 3))), (1, (0, 99))])
        target = rng.weighted([(3, 0), (4, rng.between(50, 53)), (2, rng.pick(list(EVENTS)))])
        name_mode, name, text = self.name(rng.pick(["", "copy", "Ärger"]))
        pairs = [self.arg(value) for value in (map_, event, rng.between(2, WIDTH - 3), rng.between(2, HEIGHT - 3), target)]
        values = [n for pair in pairs for n in pair] + [name_mode, name]
        self.add(2056, *values[:rng.weighted([(12, 12), (1, 10), (1, 6)])], string=text)
        self.look_at(target or rng.between(8, 12))

    def destroy(self):
        rng = self.rng
        event = rng.weighted([(4, rng.between(50, 53)), (2, rng.between(8, 12)), (2, rng.pick(list(EVENTS))), (1, 77)])
        self.add(2057, *self.arg(event))
        self.look_at(event)

    def look_at(self, event):
        """Where an event is, or that it is not there"""
        self.add(11410, 0)
        result = self.results(3)
        for i, what in enumerate((1, 2, 3)):
            self.add(10220, 0, result + i, result + i, 0, 6, event, what)

    def trigger(self):
        rng = self.rng
        x, y = rng.weighted([(6, rng.pick(list(EVENTS.values()))), (1, (rng.below(WIDTH), rng.below(HEIGHT)))])
        values = [*self.arg(x), *self.arg(y), rng.below(2)]
        self.add(2002, *values[:rng.pick([4, 5, 5])])

    def path(self):
        """Pathfinder"""
        rng = self.rng
        event = rng.weighted([(6, rng.pick(list(EVENTS))), (2, PLAYER), (1, 77)])
        x, y = rng.weighted([(5, (rng.below(WIDTH), rng.below(HEIGHT))), (2, START), (1, (WIDTH + 4, 3))])
        pairs = [self.arg(value) for value in (event, x, y, rng.pick([0, 0, 20, 300]), rng.pick([0, 0, 3, 10]))]
        flags = rng.pick([0, 1, 8] if self.asked else [0, 8]) | rng.pick([0, 2]) | rng.pick([0, 0, 0, 4]) | rng.pick([0, 0, 16])
        values = [n for pair in pairs for n in pair] + [flags]
        ignored = [rng.pick([*EVENTS, PLAYER, 77]) for _ in range(rng.below(4))]
        if rng.percent(60):
            values += [0, len(ignored), *ignored]
        else:
            first = rng.between(LISTS[0], LISTS[1] - 5)
            for i, value in enumerate([len(ignored), *ignored]):
                self.set(first + i, value)
            values += [1, self.put(first)]
        if rng.percent(60):
            values += self.arg(rng.between(1, 8))
        self.add(2003, *values)
        if rng.percent(40):
            self.single_wait(event)

    def single_wait(self, event=None):
        """WaitForSingleMovement"""
        rng = self.rng
        if event is None:
            event = rng.weighted([(8, rng.pick(list(EVENTS))), (2, PLAYER), (1, 77)])
            if rng.percent(80):
                self.add(11330, event, rng.between(5, 8), 0, int(rng.percent(20)),
                         *(rng.pick([0, 1, 2, 3, 8, 11, 12, 23]) for _ in range(rng.between(1, 4))))
        # A way that somebody blocks never ends without a limit
        limit = rng.pick([1, 5, 30])
        self.add(2051, *self.arg(event), *self.arg(limit), *self.arg(rng.weighted([(6, self.results()), (1, 0)])))

    def flag(self):
        """SetInterpreterFlag, and a command that it turns on or off"""
        rng, game = self.rng, self.game
        names = {1: ["destiny"], 2: ["dynrpg", "DynRPG"], 3: ["maniac", "Maniac"], 4: ["common-this"], 5: ["pic-unlock"], 6: ["key-patch"],
                 7: ["rpg2k3-cmds", "rpg2k3-commands"], 8: ["rpg2k-battle"], 0: ["nothing"]}
        which = rng.weighted([(6, 3), (3, 7), (3, 4), (2, 2), (1, 5), (1, 6), (1, 8), (1, 1), (1, 0)])
        # Names cannot come from strings here
        name = rng.pick(names[which]) if rng.percent(50) else ""
        value = rng.below(2)
        # Without the Maniac Patch this command itself reads the variable
        self.add(2053, *(rng.pick([(0, value), (1, self.put(value))])), *([which] if not name or rng.percent(30) else []), string=name)
        result, text = self.results(2), self.text_result()
        if which == 3:
            self.add(3005, result, result + 1)
            self.add(3020, 0, text, 0, 0, 0, 0, 0, 0, string="string")
            self.add(10220, 0, result, result, 1, 10, 1, 0)
        elif which == 4:
            self.add(11320, THIS_EVENT, 31, 10, 10, 20, 3, 0, 0)
            self.add(10220, 0, result, result, 0, 6, THIS_EVENT, 1)
        elif which == 7:
            self.add(10220, 0, result, result, 6, 0, 5, 0)
            self.add(11130, self.picture_id(), 2, LAST_PICTURE)
        elif which == 2:
            self.add(12410, string=f"@easyrpg_add {result}, 7, N1")
        elif which == 6:
            self.add(10220, 0, result, result, 0, 7, 7, 0)
        if which == 3 or rng.percent(50):
            self.add(2053, 0, 1 if which == 3 else 1 - value, which)  # the other steps cannot do without the patch

    def engine_comment(self):
        """Functions of the engine itself in comments"""
        rng = self.rng
        result = self.results()
        text = rng.weighted([
            (4, f"@easyrpg_add {result}, {rng.below(50)}, V{rng.between(*NUMBERS)}"),
            (2, f"@easyrpg_add {result},V{rng.between(*NUMBERS)},VV{rng.between(*POINTERS)}, -7"),
            (2, f'@easyrpg_output Warning, "value $1 and $2 for $$1", V{rng.between(*NUMBERS)}, N1'), (1, '@easyrpg_output info, "nothing"'),
            (1, "@easyrpg_output debug, word"), (1, "@easyrpg_nothing 1, 2"), (1, f"@easyrpg_add {result}"), (1, f"@easyrpg_add {result}, x"),
            (1, '@easyrpg_output warning, "$3", 1'), (1, f"@EasyRPG_Add {result}, 5"), (1, "@"), (1, "@call easyrpg_add")])
        cut = text.find(",") + 1
        if cut and rng.percent(30):  # the rest of it in the next line
            self.add(12410, string=text[:cut])
            self.add(22410, string=text[cut:])
        else:
            self.add(12410, string=text)

    def subscreen(self):
        """The menus for items, skills and so on without the main menu"""
        rng, game = self.rng, self.game
        if not self.asked or not game.has_strings:
            return self.engine_comment()
        mode, actor = self.arg(rng.weighted([(6, rng.between(1, len(game.party))), (1, 0), (1, 9)]))
        of_database = rng.below(2)
        self.add(11910, rng.weighted([(1, 200), (3, 201), (2, 202), (2, 203), (3, 204), (2, 205), (1, 207), (1, 208)]), mode, actor,
                 *self.arg(of_database, (0, 1)))
        return None

    def star_file(self):
        """A file whose name keeps its own ending"""
        if not self.game.has_strings:
            return self.engine_comment()
        source, _ = self.source()
        how, value, literal = self.name("both.log*")
        return self.strings(7, source, [value, self.rng.below(2)], [how, 0], literal)


    # ---------------- DynRPG

    def dyn_number(self, value):
        """A number as an argument of a comment"""
        rng = self.rng
        kind = rng.weighted([(6, 0), (3, 1), (1, 2)])
        if kind == 0:
            return str(value)
        place = self.put(value)
        return rng.pick([f"V{place}", f"v{place}"]) if kind == 1 else f"VV{self.put(place)}"

    def dyn_text(self, text):
        rng = self.rng
        kind = rng.weighted([(6, 0), (3 if text.isalnum() else 0, 1), (2 if self.game.has_strings else 0, 2)])
        if kind == 0:
            return '"' + text.replace('"', '""') + '"'
        if kind == 1:
            return text
        place = self.name_place()
        self.strings(0, place, [0], string=text)
        return f"T{place}"

    def comment(self, name, *args):
        """A function in a comment: numbers and texts as they come, other things (in a tuple) as they are"""
        rng = self.rng
        args = [arg[0] if isinstance(arg, tuple) else self.dyn_text(arg) if isinstance(arg, str) else self.dyn_number(arg) for arg in args]
        if args and rng.percent(5):
            args = rng.pick([args[:-1], [*args[:-1], "word"], [*args, "9"], [*args[:-1], '"what'], [*args[:-1], ""], [args[0] + ' "x"', *args[1:]]])
        if rng.percent(4):
            name = name.upper()
        text = rng.weighted([(10, "@"), (1, "@call ")]) + name + (" " + rng.pick([", ", ","]).join(args) if args else "")
        lines = [text]
        if len(text) > len(name) + 6 and rng.percent(20):
            cut = rng.between(len(name) + 2, len(text) - 1)
            lines = [text[:cut], text[cut:]]
        for i, line in enumerate(lines):
            self.add(12410 if i == 0 else 22410, string=line)

    def text_id(self):
        return self.rng.weighted([(3, "one"), (3, "two"), (2, "3"), (1, "V 1"), (1, "id\\v[61]")])

    def dyn_words(self):
        """What the texts say, with codes"""
        rng = self.rng
        return rng.weighted([(4, self.words()), (3, rng.pick(SENTENCES)),
                             (2, f"Value \\v[{rng.between(*NUMBERS)}], \\V[\\v[{self.put(rng.between(1, 30))}]]"),
                             (2, rng.pick(["\\n[1]", "\\N[1]!", "\\N[99]", "\\n[0]"])),
                             (2, rng.pick(["\\i[1]", "\\I[2]", "\\t[1]", "\\T[1]", "\\a[1]", "\\i[99] \\t[0] \\a[77]"])), (2, "again: \\x[one]"),
                             (1, "\\x[nobody]"), (1, "a \\\\ b \\$ $A"), (1, 'she says "hi"')])

    def plugin_text(self):
        """DynTextPlugin"""
        rng = self.rng
        if rng.percent(25):
            return self.show_picture()  # they show with their picture
        name = self.text_id()
        x, y = rng.between(-10, 250), rng.between(-10, 200)
        kind = rng.weighted([(6, "write"), (3, "line"), (2, "text"), (4, "change"), (3, "position"), (2, "remove"), (1, "all")])
        if kind == "write":
            args = [name, x, y, self.dyn_words(), rng.pick(["fixed", "no", ""]), rng.between(0, 19), rng.between(1, LAST_PICTURE)]
            return self.comment("write_text", *args[:rng.weighted([(3, 4), (2, 5), (2, 6), (3, 7)])])
        if kind == "line":
            return self.comment("append_line", name, self.dyn_words())
        if kind == "text":
            return self.comment("append_text", name, self.dyn_words())
        if kind == "change":
            return self.comment("change_text", name, self.dyn_words(), rng.pick(["end", rng.between(0, 19)]))
        if kind == "position":
            return self.comment("change_position", name, x, y)
        return self.comment("remove_text", name) if kind == "remove" else self.comment("remove_all")

    def dyn_float(self, a, b):
        return (f"{self.rng.between(100 * a, 100 * b) / 100:g}",)

    def particles(self):
        """The first plugin for particles"""
        rng = self.rng
        index = rng.weighted([(8, rng.below(3)), (1, 9), (1, -1)])
        x, y = rng.between(0, 320), rng.between(0, 240)
        color = [rng.below(256) for _ in range(3)]
        kind = rng.weighted([(3, "new_effect"), (1, "stop"), (3, "start"), (8, "burst"), (4, "heart"), (2, "color"), (2, "colorfade"), (2, "amount"),
                             (2, "random"), (2, "angle"), (2, "growth"), (2, "speed"), (2, "timeout"), (2, "delay"), (2, "file"), (1, "kill"),
                             (1, "nothing")])
        if kind in ("new_effect", "stop", "start"):
            return self.comment(kind)
        args = {
            "burst": [x, y], "heart": [x, y], "color": color, "colorfade": color, "amount": [rng.pick([0, 1, 10, 50])],
            "random": [rng.below(40), rng.below(40)], "angle": [self.dyn_float(0, 360), self.dyn_float(0, 360)],
            "growth": [rng.between(1, 12), rng.between(0, 20)], "speed": [self.dyn_float(0, 200), self.dyn_float(0, 100)][:rng.between(1, 2)],
            "timeout": [self.dyn_float(0, 3)], "delay": [self.dyn_float(0, 2)], "file": [rng.pick(TEXTURES), rng.pick(["true", "False", "True", ""])],
        }.get(kind, [])
        return self.comment(f"effect_{kind}", index, *args)

    def streams(self):
        """The second plugin for particles"""
        rng = self.rng
        tag, stream = rng.pick(["fire", "rain", "7"]), rng.pick(["left", "right"])
        x, y = rng.between(0, 320), rng.between(0, 240)
        color = [rng.below(256) for _ in range(3)]
        kind = rng.weighted([(4, "create_effect"), (1, "destroy_effect"), (2, "does_effect_exist"), (7, "burst"), (7, "start"), (2, "stop"),
                             (1, "stopall"), (2, "set_simul_effects"), (2, "set_amount"), (3, "set_timeout"), (2, "set_initial_color"),
                             (2, "set_final_color"), (2, "set_growth"), (2, "set_position"), (2, "set_random_position"), (1, "set_random_radius"),
                             (1, "set_radius"), (3, "set_texture"), (2, "set_acceleration_point"), (2, "set_gravity_direction"), (2, "set_velocity"),
                             (2, "set_angle"), (1, "set_secondary_angle"), (3, "set_generating_function"), (1, "use_screen_relative"),
                             (1, "unload_texture"), (1, "nothing"), (1, "load_effect"), (1 if rng.percent(40) else 0, "destroy_all")])
        args = {
            "create_effect": [rng.weighted([(6, "burst"), (6, "stream"), (1, "Burst"), (1, "wave")])], "does_effect_exist": [rng.between(21, SWITCHES)],
            "burst": [x, y], "start": [stream, x, y], "stop": [stream],
            # With 0 at a time the original writes outside of its lists
            "set_simul_effects": [rng.between(1, 4)], "set_amount": [rng.pick([0, 1, 10, 40])],
            "set_timeout": [rng.pick([0, 10, 30, 60, 300]), rng.pick([-1, 0, 10, 40])], "set_initial_color": color, "set_final_color": color,
            "set_growth": [self.dyn_float(0, 8), self.dyn_float(0, 12)], "set_position": [stream, x, y],
            "set_random_position": [rng.between(-9, 40), rng.below(40)], "set_random_radius": [rng.between(-9, 40)], "set_radius": [rng.below(60)],
            "set_texture": [rng.pick(["dot", "dot", "dot.png", "picX", "none", "Picture/dot.png"])],
            "set_acceleration_point": [self.dyn_float(0, 320), self.dyn_float(0, 240), self.dyn_float(-4, 4)],
            "set_gravity_direction": [self.dyn_float(0, 360), self.dyn_float(-4, 4)], "set_velocity": [self.dyn_float(0, 200), self.dyn_float(0, 100)],
            "set_angle": [self.dyn_float(0, 360), self.dyn_float(-90, 360)], "set_secondary_angle": [self.dyn_float(-360, 360)],
            "set_generating_function": [rng.pick(["standard", "Standard", "radial", "RADIAL", "odd shape"])],
            "use_screen_relative": [rng.pick(["true", "false"])],
        }.get(kind, [])
        if kind in ("stopall", "destroy_all", "load_effect") and rng.percent(50):
            return self.comment(f"pfx_{kind}")
        if kind == "does_effect_exist":
            args = [(str(args[0]),)]
        return self.comment(f"pfx_{kind}", tag, *args)

    def params(self):
        """DynParams, and the command that it changes"""
        rng = self.rng
        if rng.percent(12):
            return self.comment(rng.pick(["dynparams_start_record", "dynparams_stop_record", "dynparams_clear_params", "dynparams_list_params"]))
        what = rng.weighted([(4, "variable"), (3, "picture"), (2, "text"), (2 if self.asked else 0, "message"), (2 if self.asked else 0, "choice")])
        result = self.results(2)
        if what == "variable":
            # Which variable and what it gets
            given = rng.pick([[2, result + 1], [6, rng.below(1000)], [9, 1], [0, 5]])
            if rng.percent(50):
                self.comment("dynparams_set_index", given[0])
                self.comment("dynparams_add_param", given[1])
            else:
                self.comment("dynparams_add_param", *given)
        elif what in ("message", "choice"):
            for _ in range(rng.between(1, 3)):
                self.comment(f"dynparams_message_line_append_{rng.pick(['string', 'number'])}", rng.weighted([(4, rng.between(1, 4)), (1, 5)]),
                             rng.below(100))
            if what == "choice":
                self.comment(f"dynparams_choice_case_append_{rng.pick(['string', 'number'])}", rng.weighted([(4, rng.between(1, 3)), (1, 0)]),
                             rng.below(100))
        else:
            words = ["Hello", "pic1", "sheet", "déjà, vu"] if what == "text" else ["pic", "sheet"]
            self.comment("dynparams_append_string", (rng.pick(words),))
            if what == "text" or rng.percent(30):
                self.comment("dynparams_append_number", rng.between(0, 2))
        if rng.percent(20):
            self.comment("dynparams_list_params")
        self.comment("dynparams_overwrite_next")
        if what == "variable":
            for _ in range(2):  # the second one is as it was
                self.add(10220, 0, result, result, 0, 0, rng.between(1, 99), 0)
        elif what == "picture":
            self.show_picture()
        elif what == "text":
            self.add(10610, 1, string="Nobody")
        else:
            self.add(10110, string="first line")
            for i in range(rng.between(0, 3)):
                self.add(20110, string=f"line {i}")
            if what == "choice":
                self.both(10140, 0, string="a/b")
                for i in range(2):
                    self.add(20140, i, string="ab"[i])
                    self.block(lambda n=i: self.set(result, n + 1))
                self.add(20141)

    def clock(self):
        """The plugin for the time of the game and pictures of the menu"""
        rng = self.rng
        kind = rng.weighted([(3, "restart"), (3, "image"), (2, "menu"), (2, "copy")])
        if kind == "restart":
            self.set(CLOCK + 7, rng.between(0, 5000))
        elif kind == "image":
            self.set(CLOCK + rng.pick([8, 9]), rng.between(-1, 3))
        elif kind == "copy":
            self.add(10220, 0, self.results(), RESULTS[0], 0, 1, CLOCK + rng.below(7), 0)
        elif self.asked:
            self.add(11950)

    def destiny_comment(self):
        rng = self.rng
        result = self.results()
        text = rng.pick(["$", "$v[1] = 5;", f"$ v[{result}] = v[2] + 1; // a comment", "$/* over\nsome lines */ call();", "$ // only this\nx = 1;",
                         "$ if (s[1]) { v[3]++; }", "$\n\nd[0] = 0xFF;", "$ /* never ends", "$ / 2", '$ text[1] = "a\\n";', " $ not a script",
                         "v[1] = 1; $", "$ $", "$ö = ß;"])
        self.set(result, 1)
        for i, line in enumerate(text.split("\n")):
            self.add(22410 if i else 12410, string=line)
        if rng.percent(20):  # belongs to nothing
            self.add(12410, string="another")
        self.set(result, 1, 1)

    def comment_syntax(self):
        """Comments that are odd as such"""
        rng = self.rng
        result = self.results()
        self.add(12410, string=rng.pick([
            "@", "@ x", "@,1", "@nobody", '@nobody 1, "a"', f"@easyrpg_add {result} , 1 , 2", f"@easyrpg_add,{result},1", f'@easyrpg_add "{result}", " 7"',
            f'@easyrpg_add {result} "x", 1', f"@easyrpg_add {result}, 1.5", f"@easyrpg_add {result}, 0x10", f"@easyrpg_add {result}, N1",
            f"@easyrpg_add {result}, N99", f"@easyrpg_add {result}, NV{self.put(1)}", f"@easyrpg_add {result}, VN1", "@call", "@call call easyrpg_add 1",
            f"@easyrpg_add {result}, VX1", f"@easyrpg_add {result}, V", f"@easyrpg_add {result}, V V {rng.between(*POINTERS)}", " @easyrpg_add 61, 1",
            '@easyrpg_output info, "a ""b"" $1", "x, y"', "@easyrpg_output debug", "a word", f"@easyrpg_add {result},,5", f"@easyrpg_add {result}, 3,"]))


    # ---------------- the patch for keys by Ineluki

    def play_script(self):
        """A sound that is a script"""
        rng = self.rng
        name = rng.weighted([(6, rng.pick(self.game.ineluki)), (1, "saves.script"), (1, "gone.script")])
        if rng.percent(10):  # the menus and battles play it then
            return self.add(10670, rng.below(12), 100, 100, 50, string=name)
        return self.add(11550, rng.weighted([(12, 100), (1, 50), (1, 0)]), 100, 50, string=name)

    def read_output(self):
        """What the scripts have for the game comes out as the place in the music"""
        for _ in range(self.rng.between(1, 4)):
            result = self.results()
            self.add(10220, 0, result, result, 0, 7, 8, 0)

    def play_and_read(self):
        self.play_script()
        self.add(11410, self.rng.below(2))
        self.read_output()

    def play_link(self):
        """Music and sounds whose file has only the path of the real one"""
        rng = self.rng
        name = rng.pick(["hit.link", "far.link", "empty.link", "gone.link", "long.link"])
        if rng.percent(50):
            return self.add(11550, rng.pick([100, 60]), rng.pick([100, 80]), 50, string=name)
        self.add(11510, 0, 100, 100, 50, string=rng.pick(["song.link", "song.link", "mus0", "gone.link", "(OFF)"]))
        if rng.percent(40):
            self.add(11410, rng.between(1, 5))
        return self.read_output()

    # ---------------- PowerMode 2003, which is told what to do by the first variables

    def copy(self, *variables):
        first = self.results(len(variables))
        for i, variable in enumerate(variables):
            self.add(10220, 0, first + i, first + i, 0, 1, variable, 0)

    def power_maths(self):
        rng = self.rng
        kind = rng.weighted([(3, 1), (3, 2), (3, 3), (3, 4), (1, 0), (1, 9)])
        a, b = rng.pick([rng.between(-720, 720), rng.between(0, 90), number(rng)]), number(rng)
        # What does not fit into a variable then depends on the computer
        if kind == 2 and (abs(a) > 100000 or a % 180 == 90):
            a = 45
        elif kind == 3:
            a = abs(a)
        elif kind == 4:
            b = b or 3
        self.set(5, a)
        self.set(6, b)
        if rng.percent(10):  # several variables at once
            self.add(10220, 1, 5, 7, 0, 0, rng.pick([1, 3, 4]), 0)
        else:
            self.set(7, kind)
        self.copy(5, 6, 7)

    def power_mouse(self):
        self.set(3, self.rng.between(0, 5))
        self.copy(2, 3)

    def power_key(self):
        self.set(4, self.rng.weighted([(3, 0), (5, self.rng.pick(VIRTUAL_KEYS)), (1, 999), (1, -4)]))
        self.copy(4)

    def power_rotation(self):
        rng = self.rng
        kind = rng.weighted([(3, "variables"), (1, "off"), (4, "picture")])
        if kind == "variables":
            self.set(8, rng.between(*rng.pick([LISTS, (11, 30)])))
            self.set(rng.between(*LISTS), rng.between(-400, 400))
        elif kind == "off":
            self.set(8, rng.between(-1, 10))
        else:
            values = self.plain_picture()
            values[12:15] = [rng.weighted([(5, 1), (1, 2), (1, 0)]), rng.between(1, 10), rng.pick([0, 30, 50, 60, 100, 200])]
            self.add(11110, *values, string=rng.pick(["pic0", "pic1"]))

    def power_control(self):
        rng = self.rng
        self.set(1, rng.weighted([(3, 255 if self.asked else 1), (3, rng.between(0, 9)), (1, 256)]))
        self.copy(1)

    # ---------------- the small patches

    def this_event(self):
        """Commands of a common event for the event that has called it"""
        rng = self.rng
        result = self.results()
        rng.pick([
            lambda: self.add(10220, 0, result, result, 0, 6, THIS_EVENT, rng.between(0, 5)),
            lambda: self.add(11330, THIS_EVENT, rng.between(4, 8), 0, 0, *(rng.below(24) for _ in range(rng.between(1, 4)))),
            lambda: self.add(11320, THIS_EVENT, 31, rng.below(32), rng.below(32), rng.between(5, 31), rng.between(1, 9), 0),
            lambda: self.add(11210, rng.between(1, battle.ANIMATIONS), THIS_EVENT, 0, rng.below(2)),
            lambda: self.add(10860, THIS_EVENT, 0, rng.between(1, WIDTH - 2), rng.between(1, HEIGHT - 2)),
            lambda: self.add(10870, THIS_EVENT, rng.pick(list(EVENTS))),
            lambda: self.add(12330, 1, THIS_EVENT, 9),  # a page that is not there: calls of its own page would not end
            lambda: self.add(*([12320] if rng.percent(20) else [11410, 1])),
            self.is_this,
        ])()

    def is_this(self):
        result = self.results()
        self.add(12010, 6, THIS_EVENT, self.rng.below(4), 0, 0, 1)
        self.block(lambda: self.set(result, 1))
        self.add(22010)
        self.block(lambda: self.set(result, 2))
        self.add(22011)

    def later_command(self):
        """Commands of RPG Maker 2000 with the parameters that they have in RPG Maker 2003"""
        rng = self.rng
        result = self.results()

        def second_timer():
            self.add(10230, 0, 0, rng.between(1, 90), 0, 0, 1)
            self.add(10230, 1, 0, 0, rng.below(2), rng.below(2), 1)
            self.add(10220, 0, result, result, 0, 7, 9, 0)
            self.add(12010, 10, rng.between(1, 60), rng.below(2), 0, 0, 1)
            self.block(lambda: self.set(result, 77))
            self.add(22010)
            self.block(lambda: None)
            self.add(22011)
            if rng.percent(40):
                self.add(10230, 2, 0, 0, 0, 0, 1)

        rng.pick([
            second_timer, lambda: self.add(11410, rng.below(5), int(self.asked and rng.percent(60))),
            lambda: self.add(10860, rng.pick(list(EVENTS)), 0, rng.between(1, WIDTH - 2), rng.between(1, HEIGHT - 2), rng.below(5)),
            lambda: self.add(11040, 31, rng.below(32), rng.below(32), rng.between(5, 31), rng.between(1, 9), 0, rng.below(3)),
            lambda: self.add(11050, rng.between(1, 9), rng.between(1, 9), rng.between(0, 9), 0, rng.below(3)),
            lambda: self.add(11070, rng.below(6), rng.below(3)),
            lambda: self.add(1008, 1, rng.between(1, 3), rng.pick([0, 1]), rng.below(2), rng.below(3), rng.below(4), 0),
            lambda: self.add(1009, 1, rng.between(1, 3), rng.between(1, 7), rng.below(2)),
            lambda: self.add(10810, 1, rng.between(5, WIDTH - 5), rng.between(5, HEIGHT - 5),
                             rng.below(5)) if self.asked else self.add(11070, rng.below(6), 2),
        ])()

    def later_picture(self):
        """Pictures with the parameters that the English version of RPG Maker 2003 has added"""
        rng = self.rng
        kind = rng.weighted([(5, "show"), (3, "move"), (2, "erase")])
        id_mode, number = self.arg(self.picture_id())
        if kind == "erase":
            how = rng.below(4)
            first = min(self.picture_id(), LAST_PICTURE - 2)
            return self.add(11130, *{0: (number, id_mode), 1: (self.put(first), 1), 2: (first, 2, first + rng.below(3)), 3: (first, 3, first)}[how])
        size_mode, size = self.arg(rng.pick([100, 50, rng.between(10, 250)]))
        light_mode, light = self.arg(rng.below(101))
        place = [0, rng.between(0, 320), rng.between(0, 240)]
        if kind == "move":
            return self.add(11120, number, *place, 0, size, light, 0, *self.tones(), rng.below(3), rng.between(-9, 9), rng.below(6), 0, 0, id_mode, 0, 0,
                            size_mode, light_mode)
        name, digits, digits_from = rng.pick(["pic0", "sheet", "sheet"]), 0, 0
        if rng.percent(25):
            name, digits, digits_from = "picX", 1, self.put(rng.below(3))
        sheet = (4, 3, *rng.pick([(0, rng.between(1, 12)), (1, self.put(rng.between(1, 12))), (2, rng.between(1, 9))])) if name == "sheet" else (0,) * 4
        return self.add(11110, number, *place, rng.below(2), size, light, 1, *self.tones(), rng.below(3), rng.between(-9, 9), 0, 0, 0, id_mode, digits,
                        digits_from, size_mode, light_mode, *sheet, rng.below(2), rng.between(0, 9), rng.between(0, 9), rng.pick([0, 97, 112, 113, 1]),
                        string=name)

    def later_scene(self):
        """What version 1.11 has added: questions about the player, the menu for loading, the full screen, the end of the game"""
        rng = self.rng
        self.both(12010, 11, rng.below(4), 0, 0, 0, 1)
        if self.asked:
            self.add(rng.weighted([(9, 5001), (9, 5004), (1, 5002)]))

    def page_switch(self):
        """The switch that keeps the pages of events as they are, and others that would change them"""
        rng = self.rng
        if rng.percent(40):
            self.add(10210, 0, LAG, LAG, rng.weighted([(2, 0), (3, 1)]))
        for _ in range(rng.between(1, 3)):
            switch = rng.between(21, SWITCHES)
            self.add(10210, 0, switch, switch, 2)
        self.add(11410, rng.below(3))
        self.look_at(rng.pick(list(self.game.more_events)))

    def chosen_menu(self):
        """The menu, which opens one of its parts"""
        rng = self.rng
        members = len(self.game.party)
        self.set(MENU, rng.weighted([(1, 0), (3, 1), (3, 2), (3, 3), (3, 4), (2 if members > 1 else 0, 5), (1, 7), (1, 9)]))
        self.set(MENU + 1, rng.weighted([(5, rng.between(1, members)), (1, 0), (1, 5), (2, -rng.between(1, battle.ACTORS))]))
        if rng.percent(4):
            self.set(MENU + 1, rng.pick([4, -99]))  # nobody is there: the event waits for ever
        if self.asked and rng.percent(70):
            self.add(11950)

    def end_or_load(self):
        """The end of an event, which the title of a game uses for the menu for loading"""
        rng = self.rng
        # 2 leaves the game, and other values end the event as usual: this one then begins again
        self.set(TITLE, rng.weighted([(30, 1), (1, 0), (1, 5), (1, 2)]))
        if self.asked:
            self.add(12310)
        self.set(TITLE, 1)  # so that the event goes on when it ends for another reason


TEXTURES = ["Picture/dot.png", "Picture/dot", "Picture\\dot.png", "Picture/none.png", "picture/PICX.png"]
CLOCK = 1090  # variables of the plugin for the time
# What the small patches use: variables with what the monsters get (eight for each), the menu, the title and the troop that is met, and switches
SCALES, MENU, TITLE, MET, LAG, MET_SWITCH, LEVELS = 1000, 1080, 1082, 1083, 30, 31, 32


# Lists and objects in each other, and values of every kind
DOCUMENTS = [
    {"name": "hero", "level": 12, "list": [1, 2, 3], "hero": {"hp": 100, "mp": 20.5, "alive": True, "items": ["sword", "é", None]}},
    [1, "two", [3, 4], {"five": 5}, None, False], {}, [], {"a": {"b": {"c": [[], {}, [1]]}}, "list": ["x", "y"]},
    {"empty": "", "zero": 0, "big": 1234567890123, "list": []},
    42, "text", None,
]


def json_paths(document, path=""):
    """{path: value} of all places in a document"""
    result = {path or "/": document}
    places = document.items() if isinstance(document, dict) else enumerate(document) if isinstance(document, list) else ()
    for name, value in places:
        result.update(json_paths(value, f"{path}/{name}"))
    return result


DELIMITERS = [chr(0xE001 + mode) for mode in range(3)]  # how lcf2xml writes the bytes 1 to 3
PATTERNS = ["\\d+", "[a-z]+", "(\\w+) (\\w+)", "^.", "a|e", "[^ ]+$", "\\bt", "(a)(b)?", "e{1,2}", ".*?o", "(?:x|y|z)=(\\d+)", "\\s", "o(?=n)",
            "[0-9a-f]{2}", "", "nothing", "(.)\\1", "[A-Z][a-z]*", "\\.", "é|ö", "$", "([^,]*),"]
VIRTUAL_KEYS = [0x0D, 0x10, 0x11, 0x1B, 0x20, 0x21, 0x22, 0x25, 0x26, 0x27, 0x28, 0x2D, 0x2E, *range(0x30, 0x3A), *range(0x41, 0x5B),
                *range(0x60, 0x6A), 0x6A, 0x6B, 0x6D, 0x70, 0x7B, 0x01, 0x02, 0x04, 0, 7, 0xFF, 999]


def letters(number):
    """How a name says which string has it: five bits in every letter, the last one is a capital"""
    text = chr(64 + (number & 31))
    while number > 31:
        number >>= 5
        text = chr(96 + (number & 31)) + text
    return text


EXPRESSIONS = [(5, ("expression", Script.calculate)), (4, ("variables", Script.variables)), (2, ("condition", Script.condition))]
ARRAYS = [(5, ("list", Script.array)), (1, ("variables", Script.variables)), (1, ("expression", Script.calculate))]
STRINGS = [(6, ("string", Script.string_set)), (5, ("from a string", Script.string_get)), (1, ("condition", Script.condition))]
PICTURES = [(5, ("picture", Script.show_picture)), (3, ("move picture", Script.move_picture)), (1, ("erase picture", Script.erase_picture)),
            (2, ("picture number", Script.number_picture)), (2, ("picture info", Script.picture_info))]
WINDOWS = [(6, ("string picture", Script.window_picture)), (2, ("move picture", Script.move_picture)), (1, ("picture info", Script.picture_info)),
           (1, ("picture number", Script.number_picture)), (1, ("write pixels", Script.variables_to_pixels)), (1, ("erase picture", Script.erase_picture))]
PIXELS = [(3, ("read pixels", Script.pixels_to_variables)), (4, ("write pixels", Script.variables_to_pixels)), (2, ("picture file", Script.picture_file)),
          (2, ("picture", Script.show_picture)), (1, ("string picture", Script.window_picture)), (1, ("picture number", Script.number_picture)),
          (1, ("load", Script.load))]
MAPS = [(4, ("rewrite map", Script.rewrite_map)), (4, ("game info", Script.game_info)), (2, ("pan", Script.pan)), (2, ("flash", Script.flash_character)),
        (1, ("trade places", Script.trade_places)), (2, ("move", Script.move_character)), (2, ("erase event", Script.erase_event)),
        (2, ("values", Script.valued))]
SAVES = [(3, ("save", Script.save)), (3, ("save info", Script.save_info)), (5, ("global save", Script.global_save)),
         (1, ("end of loading", Script.end_load)), (1, ("picture", Script.show_picture)), (1, ("string picture", Script.window_picture)),
         (1, ("string", Script.string_set)), (1, ("load", Script.load))]
JSON = [(9, ("json", Script.json))]
CLONES = [(5, ("clone event", Script.clone)), (3, ("destroy event", Script.destroy)), (2, ("move", Script.move_character)), (1, ("save", Script.save)),
          (1, ("load", Script.load))]
WAYS = [(5, ("path", Script.path)), (4, ("wait for a movement", Script.single_wait)), (3, ("trigger event", Script.trigger)),
        (1, ("clone event", Script.clone))]
FLAGS = [(6, ("flag", Script.flag)), (4, ("comment", Script.engine_comment)), (2, ("menu", Script.subscreen)), (1, ("file", Script.star_file))]
EASYRPG = {"json": JSON, "events": CLONES, "ways": WAYS, "flags": FLAGS, "plain": JSON + CLONES[:2] + WAYS + FLAGS}
SAVING = [(1, ("save", Script.save)), (1, ("load", Script.load))]
PLUGIN_TEXTS = [(9, ("text", Script.plugin_text)), (1, ("comment", Script.comment_syntax)), *SAVING]
PARTICLES = [(9, ("particles", Script.particles)), (1, ("comment", Script.comment_syntax))]
STREAMS = [(9, ("streams", Script.streams)), (1, ("comment", Script.comment_syntax))]
PARAMS = [(9, ("parameters", Script.params)), (1, ("comment", Script.comment_syntax)), *SAVING]
CLOCKS = [(9, ("clock", Script.clock)), (1, ("comment", Script.comment_syntax)), *SAVING]
DYNRPG = {"texts": PLUGIN_TEXTS, "particles": PARTICLES, "streams": STREAMS, "params": PARAMS, "clock": CLOCKS,
          "mix": PLUGIN_TEXTS + PARTICLES + STREAMS + PARAMS + CLOCKS}
DESTINIES = [(8, ("destiny", Script.destiny_comment)), (1, ("message", Script.message)), (1, ("picture", Script.show_picture))]
SCRIPTS = [(5, ("script", Script.play_and_read)), (3, ("output", Script.read_output)), (1, ("save", Script.save)), (1, ("message", Script.message))]
LINKS = [(8, ("link", Script.play_link)), (1, ("script", Script.play_and_read)), (1, ("message", Script.message))]
KEYPATCH = {"scripts": SCRIPTS, "keys": SCRIPTS, "links": LINKS, "mix": SCRIPTS + LINKS}
MATHS = [(1, ("maths", Script.power_maths))]
POWER_KEYS = [(3, ("keys", Script.power_key)), (2, ("mouse", Script.power_mouse))]
ROTATIONS = [(6, ("rotation", Script.power_rotation)), (1, ("move picture", Script.move_picture)), (1, ("erase picture", Script.erase_picture))]
CONTROLS = [(4, ("control", Script.power_control)), (3, ("save", Script.save)), (1, ("message", Script.message))]
POWERMODE = {"maths": MATHS, "keys": POWER_KEYS, "rotation": ROTATIONS, "control": CONTROLS, "mix": MATHS + POWER_KEYS + ROTATIONS + CONTROLS}
# The patch matters in common events that an event has called
THIS = [(4, ("this event", Script.this_event)), (4, ("call event", Script.call_event)), (1, ("wait", Script.wait))]
SHOWN = [(5, ("message", Script.message)), (3, ("picture", Script.show_picture)), (3, ("move picture", Script.move_picture)),
         (1, ("erase picture", Script.erase_picture))]
LATER = [(8, ("later command", Script.later_command)), (4, ("later picture", Script.later_picture)), (1, ("later scene", Script.later_scene)),
         (1, ("wait", Script.wait))]
LAGS = [(6, ("pages", Script.page_switch)), (1, ("wait", Script.wait))]
MENUS = [(4, ("menu", Script.chosen_menu)), (2, ("title", Script.end_or_load)), (1, ("wait", Script.wait))]
WALKS = [(1, ("wait", Script.wait)), (1, ("move", Script.move_character))]
SMALLS = {"this": THIS, "pictures": SHOWN, "commands": LATER, "pages": LAGS, "menus": MENUS, "encounters": WALKS, "monsters": None}
KEYS = [(5, ("raw keys", Script.raw_keys)), (3, ("mouse", Script.mouse)), (5, ("keys", Script.keys))]
CALLS = [(6, ("command", Script.call_command)), (3, ("call event", Script.call_event)), (1, ("unknown command", Script.unknown)),
         (1, ("game info", Script.game_info)), (1, ("erase event", Script.erase_event))]
MESSAGES = [(6, ("message", Script.message)), (2, ("names", Script.named)), (1, ("string", Script.string_set))]
BATTLES = [(5, ("hook", Script.hook)), (6, ("battle info", Script.battle_info)), (4, ("gauge", Script.gauge)),
           (2, ("battle options", Script.battle_options)), (3, ("battle value", Script.monster_value)), (6, ("battle commands", Script.fighting)),
           (1, ("variables", Script.variables)), (1, ("expression", Script.calculate)), (1, ("string", Script.string_set)),
           (1, ("string picture", Script.window_picture)), (1, ("condition", Script.condition)), (1, ("picture", Script.show_picture))]
FLOWS = [(1, ("system function", Script.system_function)), (4, ("condition", Script.condition)), (4, ("loop", Script.loop)),
         (2, ("call event", Script.call_event)), (1, ("wait", Script.wait))]
NAMED = [(5, ("names", Script.named)), (4, ("values", Script.valued)), (2, ("option", Script.option)), (1, ("game info", Script.game_info)),
         (1, ("system function", Script.system_function))]
MIX = [(1, row[1]) for table in (EXPRESSIONS, ARRAYS, STRINGS, PICTURES, WINDOWS, PIXELS, MAPS, SAVES[:3], KEYS[:2], CALLS, FLOWS, NAMED) for row in table]
MANIAC = {
    "expressions": EXPRESSIONS, "strings": STRINGS, "pictures": PICTURES, "map": MAPS, "calls": CALLS, "windows": WINDOWS, "messages": MESSAGES,
    "arrays": ARRAYS, "pixels": PIXELS, "saves": SAVES, "flow": FLOWS, "names": NAMED, "keys": KEYS, "mix": MIX,
}


# ---------------------------------------------------------------- the games of a kind

TEXT_FILES = {
    "lines": "first line\r\nsecond, longer line\r\n\r\nfourth = 4\r\nlast".encode("ascii"),
    "ansi": "Ärger: déjà vu, 3 €\nöö".encode("cp1252"), "utf8": "Ärger: déjà vu, 3 €\nöö\n".encode("utf-8"),
    "marked": b"\xef\xbb\xbf" + "mit Marke: é\n".encode("utf-8"),
}


def maniac(game):
    """Main script, a second one at the same time, a common event at the same time, and those that the others call"""
    rng = game.rng
    table = MANIAC[game.theme]
    game.ini["Patch"] = {"Maniac": rng.weighted([(4, 1), (1, 2)])}
    game.files.update({f"Text/{name}.txt": data for name, data in TEXT_FILES.items()})
    others = MIX + [(1, ("message", Script.message))] * 2
    scripts(game, table, others)


def scripts(game, table, others, others_table=None):
    """The scripts of all events; those that run beside the main one can have a table of their own"""
    rng = game.rng
    main = Script(game, "event 1")
    main.parallel = rng.percent(30)
    main.prepare()
    main.random_steps(table, others, game.last // 6)
    game.main = main
    other = Script(game, "event 2")
    other.parallel, other.asked = True, False
    other.random_steps(others_table or table, others, game.last // 14, 50)
    game.other = other
    common = Script(game, "common event 2", False)
    common.parallel, common.asked = True, False
    common.random_steps(others_table or table, others, game.last // 20, 50)
    common.add(10210, 0, COMMON_ON, COMMON_ON, 1)
    game.common_events[2] = (4, COMMON_ON, common)
    for number in range(CALLED, COMMON + 1):
        script = Script(game, f"common event {number}", False)
        script.called, script.asked = True, False
        script.random_steps(table, others, rng.between(1, 3), 100 if game.theme == "this" else 50)
        game.common_events[number] = (5, 0, script)
    for number in EVENTS:
        script = Script(game, f"event {number}")
        script.called, script.asked = True, False
        script.random_steps(table, others, rng.between(1, 2), 50)
        game.figures[number] = script


def easyrpg(game):
    """The commands of this engine, alone and together with the Maniac Patch"""
    rng = game.rng
    game.has_strings = game.theme != "plain"
    game.ini["Patch"] = {"EasyRPG": 1, "Maniac": int(game.has_strings)}
    game.second_map = True
    game.files["Text/lines.txt"] = TEXT_FILES["lines"]
    table = EASYRPG[game.theme]
    every = JSON + CLONES[:2] + WAYS + FLAGS
    scripts(game, table, every + (MIX if game.has_strings else []))
    game.main.parallel = rng.percent(60)


def turn_on(game, *libraries):
    """Patches whose files are in the game. The engine looks for them only if its own settings name no patch."""
    for name in (*libraries, *(["accord.dll"] if game.has_strings else [])):
        game.files[name] = b""


def dynrpg(game):
    """The plugins of DynRPG"""
    rng = game.rng
    game.has_strings = rng.percent(40)
    if rng.percent(60):
        game.ini["Patch"] = {"DynRPG": 1, "Maniac": int(game.has_strings), "EasyRPG": rng.pick([0, 0, 1])}
    else:
        turn_on(game, "dynloader.dll")
    game.files["Text/lines.txt"] = TEXT_FILES["lines"]
    game.files["Picture/dot.png"] = draw.image("picture", 8, 8, 3, "png8")[1]
    game.files["Picture/menu1.png"] = draw.image("picture", 320, 240, 1, "png8")[1]
    game.files["Picture/menu2.png"] = draw.image("picture", 100, 60, 2, "png8")[1]
    ini = {}
    clock = game.theme == "clock" or rng.percent(25)
    if clock and rng.percent(75) or game.theme == "clock":
        names = ("SessionStart", "SessionCurrent", "SessionSecs", "PlaytimeSecs", "PlaytimeHH", "PlaytimeMM", "PlaytimeSS", "RestartTrigger",
                 "ForegroundVar", "BackgroundVar")
        ini["game_clock"] = {name: CLOCK + i for i, name in enumerate(names) if rng.percent(85)}
        ini["game_clock"].update({"ForegroundImage": "Picture\\dot.png", "ForegroundImage1": "Picture/menu2.png", "ForegroundImage2": "Picture/none.png",
                                  "BackgroundImage": "Picture/menu1.png", "BackgroundImage1": "Picture/menu2.png", "TimeTextDisplay": "Time ö"})
    elif clock:
        game.files["DynPlugins/game_clock.dll"] = b""  # on, but nothing says what it has to do
    if rng.percent(40):
        ini["DynTextPlugin"] = {"PictureID": rng.between(1, 5)}
    if rng.percent(40):
        ini["ParticleEffects"] = {"Bugfix": rng.pick(["true", "false"])}
    if rng.percent(40):
        ini["KazeParticles"] = {"Bugfix": rng.pick(["true", "1", "no"])}
    if rng.percent(60):
        ini["DynParams"] = {"DebugLog": rng.pick([1, 1, 0])}
    for name in ("DynTextPlugin", "ParticleEffects", "KazeParticles", "DynParams"):
        if rng.percent(4):
            ini.setdefault(name, {})["Enabled"] = rng.pick(["false", "true"])
    if ini:
        game.files["DynRPG.ini"] = ini_text(ini)
    game.opens_menu = game.opens_menu or game.theme == "clock"
    if game.theme in ("streams", "mix"):
        game.first_comments += ['@pfx_create_effect "fire", "burst"', '@pfx_create_effect "rain", "stream"']
    if game.theme in ("particles", "mix"):
        game.first_comments += ["@new_effect", "@start"]
    scripts(game, DYNRPG[game.theme], MIX if game.has_strings else DYNRPG["mix"])


# What scripts do, with the words that they may have for it
ACTIONS = [
    (6, ("addOutput", {"value": ["7", "4000", "-50", "word", "12x"]})),
    (2, ("midiTickFunction", {"command": ["output", "output", "original", "clear", "odd"]})), (1, ("midiTickFunction", {"value": ["Output", "Original"]})),
    (2, ("writeToLog", {"text": ["something", "a = b", ""]})), (1, ("execProgram", {"command": ["notepad.exe x", "SaveCount.dat"]})),
    (1, ("mciCommand", {"command": ["open x"]})), (2, ("enableKeySupport", {"enable": ["true", "true", "false"]})),
    (4, ("registerKeyDownEvent", {"key": None, "value": range(1, 100)})), (3, ("registerKeyUpEvent", {"key": None, "value": range(100, 200)})),
    (4, ("getMousePosition", {})), (1, ("setDebugLevel", {"level": ["3"]})),
    (2, ("enableMouseSupport", {"enable": ["true", "TRUE", "false"], "id": range(10), "automatic": ["false"]})),
    (3, ("registerCheatEvent", {"cheat": ["ab", "aab", "q", "ws0"], "value": range(200, 300)})),
    (1, ("setMouseAsReturn", {"value": ["left", "right", "both", "none", "up"]})),
    (1, ("setMouseWheelAsKeys", {"value": ["updown", "leftright", "none", "x"]})), (1, ("nonsense", {})),
]
# How the scripts call the keys
SCRIPT_KEYS = {"LEFT": "(links)", "RIGHT": "(rechts)", "UP": "(hoch)", "DOWN": "(runter)", "A": "a", "B": "b", "Q": "q", "S": "s", "W": "W", "N0": "0",
               "N9": "9", "PERIOD": ".", "DEL": "(entf)", "ENDS": "(ende)", "PGDN": "(bildrunter)", "PGUP": "(bildhoch)", "HOME": "(pos1)",
               "INSERT": "(einfg)", "ESCAPE": "(esc)", "RETURN": "(enter)", "SPACE": "(Space)", "LCTRL": "(strg)", "LSHIFT": "(lshift runter)",
               "RSHIFT": "(rshift hoch)"}


def ineluki_script(rng, first=()):
    """A sound that is a script: its actions one after the other"""
    actions = list(first)
    for _ in range(rng.between(1, 6)):
        name, fields = rng.weighted(ACTIONS)
        actions.append((name, {key: rng.pick(list(words or [*SCRIPT_KEYS.values(), "(nothing)"])) for key, words in fields.items()}))
    sections = {}
    for i, (name, fields) in enumerate(actions):
        sections["execute" if i == 0 else f"part{i}"] = {"action": name, **fields, **({"next": f"part{i + 1}"} if i + 1 < len(actions) else {})}
    return ini_text(sections)


def keypatch(game):
    """Scripts as sounds, and files that say where a sound is. RPG Maker lists them because their names end in .wav."""
    rng = game.rng
    game.has_strings = rng.percent(25)
    if rng.percent(60):
        game.ini["Patch"] = {"KeyPatch": 1, "Maniac": int(game.has_strings)}
    else:
        turn_on(game, "harmony.dll")
    game.ineluki = ["first.script", *(f"script{i}.script" for i in range(6)), "ends.script"]
    keys = [("registerKeyDownEvent", {"key": SCRIPT_KEYS[key], "value": 10 + i}) for i,
            key in enumerate(rng.pick([["A", "LEFT"], ["RETURN", "B"], ["LSHIFT", "N9", "W"]]))]
    for name in game.ineluki:
        first = [("midiTickFunction", {"command": "output"}), ("enableKeySupport", {"enable": "true"}),
                 ("enableMouseSupport", {"enable": "true", "id": 7}), *keys] if name == "first.script" else ()
        game.files[f"Sound/{name}.wav"] = ineluki_script(rng, first)
    game.files["Sound/ends.script.wav"] = ini_text({"execute": {"action": "addOutput", "value": 5, "next": "nothing"}})
    if rng.percent(2):
        game.files["Sound/ends.script.wav"] = ini_text({"execute": {"action": "execProgram", "command": rng.pick(["exitgame.exe", "taskkill /f"])}})
    if rng.percent(50):
        game.files["autorun.script"] = rng.pick([b"Sound/first.script.wav\r\n", b"Sound/first.script.wav\nSound/script1.script.wav\n",
                                                 b"\r\nSound/none.script\r\n"])
    game.files.update({"Sound/hit.link.wav": b"Sound/snd1.wav\r\n", "Sound/far.link.wav": b"Music\\mus0.wav\nSound/snd0.wav", "Sound/empty.link.wav": b"",
                       "Sound/gone.link.wav": b"Sound/none.wav\r\n", "Sound/long.link.wav": battle.SOUNDS["Sound/snd2"],
                       "Music/song.link.wav": b"Music\\mus1.wav\r\n", "Music/gone.link.wav": b"Music/none.wav"})
    game.files["Text/lines.txt"] = TEXT_FILES["lines"]
    if game.theme in ("keys", "mix"):
        game.key_names = list(SCRIPT_KEYS)
    scripts(game, KEYPATCH[game.theme], MIX if game.has_strings else KEYPATCH["mix"])
    if rng.percent(80):  # most of what is asked for needs this
        start = Script(game, "common event 3", False)
        start.add(11550, 100, 100, 50, string="first.script")
        start.add(10210, 0, STARTED, STARTED, 1)
        game.common_events[3] = (4, STARTED, start)
        game.main.out.insert(0, (10210, 0, "", (0, STARTED, STARTED, 0)))


STARTED = 33  # switch


def powermode(game):
    rng = game.rng
    game.has_strings = rng.percent(70 if game.theme == "control" else 20)
    if rng.percent(60):
        game.ini["Patch"] = {"PowerMode2003": 1, "Maniac": int(game.has_strings)}
    else:
        turn_on(game, "warp.dll")
    if game.theme in ("keys", "mix"):
        game.key_names = KEY_NAMES
    game.files["Text/lines.txt"] = TEXT_FILES["lines"]
    scripts(game, POWERMODE[game.theme], POWERMODE["mix"])
    if game.theme == "control" and rng.percent(10):
        game.main.set(1, 254)


def destiny(game):
    """Comments with DestinyScript, which this engine only reads and writes to its log"""
    rng = game.rng
    game.has_strings = rng.percent(40)
    game.last = rng.pick([120, 160, 200, 240])
    turn_on(game, "Destiny.dll")
    version = {"2000": 0x20000107, "2003": 0x20030104, "2003e": 0x20030110}[game.kind]
    # Without a known version the engine ends at once
    if rng.percent(4):
        version = 0x19990000
    values = [rng.pick([0, 10, 100]), rng.pick([0, 100]), rng.pick([100, 1000]), rng.below(8), version, rng.below(3), 0x00020000]
    if rng.percent(97):
        game.files["RPG_RT.exe"] = bytes(0x30689) + b"".join(value.to_bytes(4, "little") + b"\0" for value in values)
    game.files["Text/lines.txt"] = TEXT_FILES["lines"]
    scripts(game, DESTINIES, MIX if game.has_strings else PLUGIN_TEXTS)


def small(game):
    """The other patches, one or several of them"""
    rng = game.rng
    theme = game.theme
    game.has_strings = rng.percent(25) and theme != "monsters"
    game.files["Text/lines.txt"] = TEXT_FILES["lines"]
    patch = game.ini["Patch"] = {"Maniac": int(game.has_strings)}
    on = {name for name in SMALLS if name == theme or rng.percent(15)}
    if "this" in on:
        patch["CommonThisEvent"] = 1
    if "pictures" in on:
        patch["PicUnlock"] = 1
    if "commands" in on:
        patch["RPG2k3Commands"] = 1
    if "pages" in on:
        patch["AntiLagSwitch"] = LAG
        for number in (8, 9):
            pages = [page_xml(1, "", 0, 0, "chara0", character_direction=rng.below(4), move_type=1),
                     *(page_xml(n, "", 0, rng.between(21, SWITCHES), "chara1", character_direction=n, move_type=0) for n in (2, 3))]
            game.more_events[number] = (2 * number, 6, pages)
    if "menus" in on:
        patch.update({"DirectMenu": MENU, "BetterAEP": TITLE})
    if "encounters" in on:
        patch["EncounterAlert.Var"] = MET
        if rng.percent(75):
            patch["EncounterAlert.Switch"] = MET_SWITCH
    if theme == "encounters":
        game.map_info = {"encounter_steps": rng.between(1, 4),
                         "encounters": "".join(struct_xml("Encounter", {"troop_id": rng.between(1, battle.TROOPS)}, i + 1) for i in range(3))}
        game.walks = True
        met = Script(game, "event 10")
        met.asked = False
        for value in (MET, RESULTS[1]):
            met.add(10220, 0, RESULTS[1] - 1, RESULTS[1] - 1, 1, 1, value, 0)
        met.set(RESULTS[1], 1, 1)
        if rng.percent(20):
            met.add(11740, 0, rng.between(1, 5))
        met.add(10210, 0, MET_SWITCH, MET_SWITCH, 1)
        game.more_events[10] = (4, 0, [page_xml(1, ""), page_xml(2, met.xml(), 4, MET_SWITCH)])
    if theme == "monsters" or theme == "commands" and rng.percent(40):
        return monsters(game)
    game.opens_menu = game.opens_menu or theme == "menus"
    others = MIX if game.has_strings else SHOWN + LATER
    if theme == "encounters":
        others = SHOWN[1:]  # messages would stop the player
    # Pictures wait for the end of a message without the patch
    scripts(game, SMALLS[theme], others, SHOWN[1:] if theme == "pictures" else None)
    if theme == "encounters":
        game.main.parallel = True
        game.last = max(game.last, 420)
    return None


def monsters(game):
    """Battles with changed monsters, or with commands of another version"""
    rng = game.rng
    patch = game.ini["Patch"]
    game.fights = True
    game.last = rng.pick([900, 1100])
    values = {}
    if game.theme == "monsters":
        for i, name in enumerate(("MaxHP", "MaxSP", "Attack", "Defense", "Spirit", "Agility", "Experience", "Money", "ItemId", "ItemDropRate")):
            if rng.percent(60):
                patch[f"MonSca.{name}"] = SCALES + 8 * i
                for member in range(8):
                    mixed = rng.pick([0, 500, 700, 1500, 2000, 100, rng.between(1, 3000)])
                    values[SCALES + 8 * i + member] = rng.between(-1, 2) if name == "ItemId" else mixed
        if rng.percent(40):
            patch["MonSca.LevelScaling"] = LEVELS
        patch["MonSca.Plus"] = rng.below(2)
        if rng.percent(60):
            patch["EXPlus.VarExpBoost"] = MENU
            values.update({MENU + k: rng.pick([0, 50, 100, -50, 300]) for k in range(4)})
        if rng.percent(60):
            patch["EXPlus.VarActorInParty"] = MENU + 6
        if rng.percent(60):
            patch["GuardRevamp.NormalDefense"] = rng.pick([1, 25, 75, 100, 150])
        if rng.percent(60):
            patch["GuardRevamp.StrongDefense"] = rng.pick([1, 10, 50, 100])
    main = game.main = Script(game, "event 1")
    main.prepare()
    main.out += battle.stock(game).out
    if game.theme == "monsters":  # they are to be beaten
        main.add(10430, 0, 0, 0, 2, 0, rng.pick([100, 200, 300]))
    for variable, value in values.items():
        main.set(variable, value)
    if rng.percent(60):
        main.add(10210, 0, LEVELS, LEVELS, 0)
    result = main.results(4)
    for _ in range(3):
        main.set(main.mark, 1000, 1)
        main.add(10490, 0, 0)
        battle.encounter(main, game, result)
        for variable in list(values)[::8]:
            if rng.percent(30):
                main.set(variable, rng.pick([0, 700, 1000, 2500]))
        if game.theme == "commands":
            main.random_steps(LATER, None, 2)
        if "EXPlus.VarActorInParty" in patch:
            main.add(12010, 5, rng.pick([*game.party, rng.between(1, battle.ACTORS)]), 0, 0, 0, 0)  # a question whose side effect counts
            main.block(lambda: main.set(main.results(), 1))
            main.add(22011)
            main.copy(MENU + 6)
    game.other = Script(game, "event 2")
    if game.theme == "commands":
        page = Script(game, "")
        page.in_battle, page.asked = True, False
        for troop in range(1, battle.TROOPS + 1):
            conditions = [("turn_enemy", {"turn_enemy_id": 0, "turn_enemy_a": 1, "turn_enemy_b": 1}),
                          ("turn_actor", {"turn_actor_id": rng.between(1, 3), "turn_actor_a": 1, "turn_actor_b": 0}),
                          ("fatigue", {"fatigue_min": 1, "fatigue_max": 100}),
                          ("command_actor", {"command_actor_id": rng.between(1, 3), "command_id": rng.between(1, 5)})]
            game.troop_pages[troop] = []
            for number, condition in enumerate(conditions, 1):
                page.place, page.out = f"troop {troop} page {number}", []

                def body(n=number):
                    page.set(page.results(), n)
                    page.add(*rng.pick([(1005, rng.between(4, COMMON)), (1006, rng.below(3), rng.between(0, 2), 0),
                                        (1007, rng.between(1, 3), rng.between(1, 5), rng.between(2, 3)), (11070, 3, 1)]))

                page.step("page", body)
                game.troop_pages[troop].append(((0, 1), page.xml(), condition))
        for number in range(CALLED, COMMON + 1):
            called = Script(game, f"common event {number}", False)
            called.called, called.asked = True, False
            called.set(called.results(), number)
            game.common_events[number] = (5, 0, called)
    revive = Script(game, "common event 2", False)
    revive.set(revive.mark, 1, 1)
    revive.add(10490, 0, 0)
    game.common_events[battle.DEATH_EVENT] = (5, 0, revive)


def enemy_xml(game, number):
    xml = battle.enemy_xml(game, number)
    if game.patch != "small" or game.theme != "monsters":
        return xml
    # Everyone has a turn, and then the party wins: what happens after that matters here
    rng = game.random(f"monster {number}")
    fields = {
        "max_hp": rng.pick([10, 20, 60, 120]), "attack": rng.between(60, 200), "defense": rng.between(1, 20), "spirit": rng.between(20, 200),
        "agility": rng.between(100, 300), "levitate": "F", "miss": "F", "gold": rng.between(1, 500), "exp": rng.between(1, 300),
        "drop_id": rng.between(1, battle.ITEMS), "drop_prob": rng.between(20, 80)}
    for name, value in fields.items():
        xml = re.sub(f"<{name}>.*?</{name}>", f"<{name}>{value}</{name}>", xml)
    # They attack, or defend themselves in most rounds, some of them well, and use a skill at times
    actions, defends = "", number % 3 < (2 if any(name.startswith("GuardRevamp") for name in game.ini["Patch"]) else 1)
    for i, (kind, basic, rating) in enumerate([(0, 2 if defends else 0, 50), (0, 0, 42), (1, 0, 45)], 1):
        actions += struct_xml("EnemyAction", {"kind": kind, "basic": basic, "skill_id": rng.between(1, battle.SKILLS), "rating": rating}, i)
    xml = re.sub("<actions>.*?</actions>", f"<actions>{actions}</actions>", xml, flags=re.S)
    if number % 2:
        xml = xml.replace("</Enemy>", "<easyrpg_super_guard>T</easyrpg_super_guard></Enemy>")
    return xml


LOWEST, HUGE = -(1 << 31), 1 << 30


def frameless(script):
    """A sheet whose frame is not there, in the place of a picture that was"""
    script.add(11110, 1, 0, 100, 100, 0, 100, 0, 0, 100, 100, 100, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 3, 0, 99, 0, 0, 0, 0, 0, 0, string="sheet")
    script.add(11410, 1)


def lowest_by(operation):
    def body(script):
        script.set(RESULTS[0], LOWEST)
        script.set(RESULTS[0], -1, operation)
    return body


def with_json(operation, path, document='{"name": "x", "list": [1, 2]}'):
    """ProcessJson that writes to a string and has it read back"""
    def body(script):
        script.strings(0, TEXTS[0], [0], string=document)
        script.strings(0, TEXTS[0] + 1, [0], string="5")
        script.add(2055, 0, operation, 1, TEXTS[0], 0, 2, 0, TEXTS[0] + 1, 0, len(path), 0, string=path)
    return body


# Single commands that the original does not survive, or whose result nobody can rely on: {name: what the event does}
DEADLY = {
    "pan": lambda s: s.add(11060, 5, 0, 0, 0, 1, 10),
    "slow-pan": lambda s: s.add(11060, 4, 0, 1, 1, 1, 0),
    "write-frameless": lambda s: (frameless(s), s.add(3025, 0, 1, 0, 0, 2, 2, LISTS[0], 1)),
    "save-frameless": lambda s: (frameless(s), s.add(3026, 0, 1, 0, 0, string="lost")),
    "read-frameless": lambda s: (frameless(s), s.add(3008, 0, 3, 0, 1, 0, 0, 2, 2, LISTS[0])),
    "pixels-before": lambda s: s.add(3025, 0, 1, -200, -200, 4, 4, LISTS[0], 0),
    "substring-of-nothing": lambda s: s.strings(0, TEXTS[0], [EMPTY, 3, 2], (1,), "", 9),
    "picture-0": lambda s: s.add(11130, 0),
    "huge-picture": lambda s: s.add(11110, HUGE, *s.plain_picture()[1:], string="pic0"),
    "huge-variable": lambda s: s.set(HUGE, 1),
    "huge-string": lambda s: s.strings(0, HUGE, [0], string="x"),
    "huge-range": lambda s: s.add(10220, 1, RESULTS[0], HUGE, 0, 0, 1, 0),
    "backward-range": lambda s: s.add(10220, 1, -HUGE, 0, 0, 0, 1, 0),
    "lowest-divided": lowest_by(4),
    "lowest-modulo": lowest_by(5),
    "cut-expression": lambda s: s.add(10220, 0, RESULTS[0], RESULTS[0], 0, 21, 3, *packed([48, U8, 5])),
    "deep-expression": lambda s: s.add(10220, 0, RESULTS[0], RESULTS[0], 0, 21, 100002, *packed([NEGATE] * 100000 + [U8, 5])),
    "missing-operand": lambda s: s.add(10220, 0, RESULTS[0], RESULTS[0], 0, 13),
    "long-literal": lambda s: s.add(2055, 0, 0, 0, 90, 0, 1, 0, RESULTS[0], 0, 50, 0, string="/a{}"),
    "wrong-pattern": lambda s: s.strings(9, SOURCES[0], [0, RESULTS[0], 0, TEXTS[0]], string="(a"),
    "wrong-class": lambda s: s.strings(9, SOURCES[0], [0, RESULTS[0], 0, TEXTS[0]], string="[z-a]"),
    "json-escape": with_json(1, "/a~x"),
    "json-in-text": with_json(1, "/name/x"),
    "json-name-in-list": with_json(1, "/list/x"),
    "json-huge-place": with_json(1, "/list/99999999999999999999"),
    "json-far-place": with_json(1, "/list/1000000000"),
    "map-outside": lambda s: s.add(3021, 0, 1, 0, WIDTH - 1, HEIGHT - 1, 20, 20, LISTS[0]),
    "pixels-to-nowhere": lambda s: s.add(3021, 0, 3, 0, 0, 0, 4, 4, -5),
    "path-list": lambda s: s.add(2003, 0, 3, 0, 5, 0, 5, 0, 0, 0, 0, 0, 0, 90, 4),
    "path-from-nowhere": lambda s: s.add(2003, 0, 3, 0, 5, 0, 5, 0, 0, 0, 0, 0, 1, -5),
    "call-player": lambda s: s.add(12330, 1, PLAYER, 1),
    "cut-movement": lambda s: s.add(11330, 3, 8, 0, 0, 35, 9),
    "name-0": lambda s: s.strings(0, TEXTS[0], [13, 0, 0], (0, 0, 0), "", 3),
    "no-parameters": lambda s: [s.add(code) for code in range(3005, 3027)],
    "particles-at-once": lambda s: [s.add(12410, string=text) for text in ('@pfx_create_effect "a", "burst"', '@pfx_set_simul_effects "a", 0',
                                                                           '@pfx_burst "a", 10, 10')],
    "many-particles": lambda s: [s.add(12410, string=text) for text in ("@new_effect", "@effect_amount 0, -5", "@effect_burst 0, 1, 1")],
    "text-of-itself": lambda s: [s.add(12410, string=text) for text in ('@write_text "a", 5, 5, "\\x[a]"', '@change_text "a", "\\x[a]\\x[a]", end',
                                                                        '@append_line "a", "\\x[\\x[a]]"')],
    "copy-by-number": lambda s: s.add(2056, 0, 1, 0, 3, 0, 5, 0, 5, 0, 50, 0, 0),
    "flying-parallel": lambda s: s.add(10850, 2, 0, 2, 5, 5),
}


def deadly(game):
    rng = game.rng
    game.ini["Patch"] = {"Maniac": 1, "EasyRPG": 1, "DynRPG": 1}
    game.last = 120
    main = game.main = Script(game, "event 1")
    main.parallel = game.theme == "flying-parallel"
    main.prepare()
    main.step(game.theme, lambda: DEADLY[game.theme](main))
    main.step("wait", lambda: main.add(11410, 2))
    other = game.other = Script(game, "event 2")
    other.parallel, other.asked = True, False
    other.random_steps([(1, ("numbers", Script.variables))], None, 3)
    game.last = 120 + rng.below(3)


def ini_text(sections):
    return "".join(f"[{section}]\r\n" + "".join(f"{key}={value}\r\n" for key, value in values.items()) for section, values in sections.items()).encode()


def battles(game):
    """Battles whose events use the patch, one after the other"""
    rng = game.rng
    game.fights = True
    game.last = rng.pick([600, 800, 1000])
    game.ini["Patch"] = {"Maniac": rng.weighted([(4, 1), (1, 2)])}
    hooked = {"hooks": 100, "commands": 40, "mix": 70}[game.theme]
    main = game.main = Script(game, "event 1")
    main.prepare()
    main.out += battle.stock(game).out
    main.add(3018, 0, 5, rng.below(9), 0)  # where battles have their middle
    main.random_steps(MIX, None, 3)
    result = main.results(4)
    for _ in range(3):
        main.set(main.mark, 1000, 1)
        main.add(10490, 0, 0)
        battle.encounter(main, game, result)
        main.random_steps(MIX, None, 2)
    game.other = Script(game, "event 2")
    # All pages of the troops are steps of one script; no two of them run at the same time
    script = Script(game, "")
    script.in_battle = True
    for troop in range(1, battle.TROOPS + 1):
        script.troop_size = game.sizes[troop - 1]
        pages = game.troop_pages[troop] = []
        for page in range(1, 4):
            script.place = f"troop {troop} page {page}"
            script.out = []
            # At the start, then in every second or third turn
            turn = (0, 0) if page == 1 else (rng.below(2), rng.between(1, 3))
            script.may_choose = game.is_2k3 or turn[0] > 0
            if page == 1:
                if rng.percent(40):
                    script.battle_options()
                if game.is_2k3:
                    for target in (2, 4):  # nobody waits for the first turn
                        script.add(3010, target, 0, 0, 0, 1, 0, rng.pick([100, 90, 60]))
                for kind in range(5):
                    if rng.percent(hooked if kind else hooked // 3):
                        script.step("hook", lambda k=kind: script.hook(k))
            script.random_steps(BATTLES, None, rng.between(1, 4))
            pages.append((turn, script.xml()))
    for kind in range(5):
        hook = Script(game, f"common event {CALLED + kind}", False)
        hook.asked, hook.called = False, True
        hook.step("hook", lambda k=kind: hook.count_hook(k))
        hook.out.pop()  # without the wait
        game.common_events[CALLED + kind] = (5, 0, hook)
    # The patch has them, this engine never runs them
    never = Script(game, "common event 3", False)
    never.set(never.mark, 1)
    game.common_events[3] = (rng.pick([6, 7]), 0, never)
    revive = Script(game, "common event 2", False)
    revive.set(revive.mark, 1, 1)
    revive.add(10490, 0, 0)
    game.common_events[battle.DEATH_EVENT] = (5, 0, revive)
    if game.is_2k3 and rng.percent(50):
        game.terms = {"maniac_level_up_a": rng.pick(["", "reaches level"]), "maniac_level_up_b": rng.pick(["", "level"]),
                      "maniac_level_up_c": rng.pick(["", "!"]), "maniac_skill_learned_a": rng.pick(["", "learned"]),
                      "maniac_exp_received_a": rng.pick(["", "gained"]), "maniac_item_received_a": rng.pick(["", "got"])}


# ---------------------------------------------------------------- files of a game


def troop_xml(game, number):
    """A troop of the battle games. The pages with the patch come first, and there is one of the others."""
    rng = game.rng
    size = game.sizes[number - 1]
    members = "".join(struct_xml("TroopMember", {"enemy_id": rng.between(1, battle.ENEMIES), "x": rng.between(20, 200), "y": rng.between(20, 200),
                                                 "invisible": i > 0 and rng.percent(12)}, i + 1) for i in range(size))
    pages = []
    names = ("switch_a", "switch_b", "variable", "turn", "fatigue", "enemy_hp", "actor_hp", "turn_enemy", "turn_actor", "command_actor")
    for (first, every), commands, *others in game.troop_pages.get(number, []):
        what, values = others[0] if others else ("turn", {"turn_a": every, "turn_b": first})
        flags = {**dict.fromkeys(names, False), what: True}
        condition = struct_xml("TroopPageCondition", {"flags": struct_xml("TroopPageCondition_Flags", flags), **values})
        pages.append(struct_xml("TroopPage", {"condition": condition, "event_commands": commands}, len(pages) + 1))
    pages.append(battle.troop_page(game, len(pages) + 1, size))
    return struct_xml("Troop", {"name": game.name(), "members": members, "auto_alignment": rng.percent(40), "terrain_set": [True] * battle.TERRAINS,
                                "appear_randomly": rng.percent(10), "pages": "".join(pages)}, number)


def terms_xml(game):
    more = "".join(f"<{name}>{text}</{name}>" for name, text in game.terms.items())
    return battle.terms_xml(game).replace("</Terms>", more + "</Terms>")


def common_event_xml(game, number):
    trigger, switch, script = game.common_events.get(number, (5, 0, None))
    return struct_xml("CommonEvent", {"name": Text(f"common {number}"), "trigger": trigger, "switch_flag": bool(switch), "switch_id": switch or 1,
                                      "event_commands": script.xml() if script else ""}, number)


def chipset_xml(game, number):
    """The upper blocks from 100 on and some lower ones keep people out"""
    terrains = [1] * 162
    terrains[18:18 + battle.TERRAINS] = range(1, battle.TERRAINS + 1)
    lower = [15] * 162
    lower[18 + 20:18 + 30] = [0] * 10
    return struct_xml("Chipset", {"name": Text(f"set {number}"), "chipset_name": Text(f"chip{number - 1}"), "terrain_data": terrains,
                                  "passable_data_lower": lower, "passable_data_upper": [31] * 100 + [0] * 44, "animation_type": number - 1}, number)


def database_xml(game):
    rows = battle.rows
    fields = {
        "actors": rows(game, battle.actor_xml, battle.ACTORS), "skills": rows(game, battle.skill_xml, battle.SKILLS),
        "items": rows(game, battle.item_xml, battle.ITEMS), "enemies": rows(game, enemy_xml, battle.ENEMIES),
        "troops": rows(game, troop_xml if game.fights else battle.troop_xml, battle.TROOPS), "terrains": rows(game, battle.terrain_xml, battle.TERRAINS),
        "attributes": rows(game, battle.attribute_xml, battle.ATTRIBUTES), "states": rows(game, battle.state_xml, battle.STATES),
        "animations": rows(game, battle.animation_xml, battle.ANIMATIONS), "chipsets": rows(game, chipset_xml, 2),
        "terms": terms_xml(game), "system": battle.system_xml(game), "commonevents": rows(game, common_event_xml, COMMON),
        "version": 1 if game.kind == "2000" and game.english else 0,
        "switches": "".join(struct_xml("Switch", {"name": Text(f"s{i}")}, i) for i in range(1, COMMON_ON + 1)),
        "variables": "".join(struct_xml("Variable", {"name": Text(f"v{i}")}, i) for i in range(1, VARIABLES + 1)),
    }
    if game.is_2k3:
        fields.update(battlecommands=battle.battlecommands_xml(game), classes=rows(game, battle.class_xml, battle.CLASSES),
                      battleranimations=rows(game, battle.battler_animation_xml, battle.BATTLER_ANIMATIONS))
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LDB>\n' + struct_xml("Database", fields) + "</LDB>\n"


def page_xml(number, script, trigger=0, switch=0, character="", **fields):
    flags = dict.fromkeys(("switch_a", "switch_b", "variable", "item", "actor", "timer", "timer2"), False)
    flags["switch_a"] = bool(switch)
    condition = struct_xml("EventPageCondition", {"flags": struct_xml("EventPageCondition_Flags", flags), "switch_a_id": switch or 1})
    values = {"condition": condition, "character_name": Text(character), "character_index": number, "trigger": trigger,
              "layer": 1 if character else 0, "move_type": 0, **fields, "event_commands": script}
    return struct_xml("EventPage", values, number)


def map_xml(game):
    rng = game.random("map")
    lower = [rng.weighted([(20, 5000 + rng.below(20)), (1, 5000 + rng.between(20, 29))]) for _ in range(WIDTH * HEIGHT)]
    upper = [10000 + (rng.between(100, 143) if rng.percent(6) else rng.pick([0, 0, 0, 0, 0, rng.below(100)])) for _ in range(WIDTH * HEIGHT)]
    # A pond and a wood of tiles that change with their neighbours
    for tile, left, top, width, height in ((0, 1, 1, 5, 4), (4000 + 50 * rng.below(12), WIDTH - 7, HEIGHT - 6, 5, 4)):
        for y in range(top, top + height):
            for x in range(left, left + width):
                lower[y * WIDTH + x] = tile
    for x, y in [START, *EVENTS.values()]:
        lower[y * WIDTH + x], upper[y * WIDTH + x] = 5000, 10000

    def event(number, x, y, *pages):
        return struct_xml("Event", {"name": Text(game.event_names.get(number, f"EV{number:04}")), "x": x, "y": y, "pages": "".join(pages)}, number)

    events = [event(1, 0, 0, page_xml(1, game.main.xml(), 4 if game.main.parallel else 3), page_xml(2, "", switch=MAIN_DONE)),
              event(2, 1, 0, page_xml(1, game.other.xml(), 4, READY), page_xml(2, "", switch=OTHER_DONE))]
    for number, (x, y) in EVENTS.items():
        events.append(event(number, x, y, page_xml(
            1, game.figures[number].xml() if number in game.figures else "", 0, 0, "chara0", character_direction=rng.below(4),
            move_type=rng.pick([0, 0, 1, 1, 5]),
            move_frequency=rng.between(2, 8), move_speed=rng.between(2, 5), overlap_forbidden=rng.percent(30))))
    events += [event(number, x, y, *pages) for number, (x, y, pages) in game.more_events.items()]
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": 1, "width": WIDTH, "height": HEIGHT, "lower_layer": lower, "upper_layer": upper, "events": "".join(events)}) + "</LMU>\n"


def second_map_xml(game):
    """Three events to be copied from there"""
    rng = game.random("second map")
    events = []
    for number in range(1, 4):
        script = [struct_xml("EventCommand", {"code": 10220, "indent": 0, "string": Text(""), "parameters": [0, RESULTS[1], RESULTS[1], 1, 0, number, 0]}),
                  struct_xml("EventCommand", {"code": 0, "indent": 0, "string": Text(""), "parameters": []})]
        events.append(struct_xml("Event", {"name": Text(f"far {number}"), "x": number, "y": 2, "pages": page_xml(
            1, "".join(script), rng.pick([0, 4]), 0, "chara0", character_direction=2, move_type=rng.pick([0, 1]), move_frequency=6)}, number))
    size = 20 * 15
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMU>\n' + struct_xml("Map", {
        "chipset_id": 2, "width": 20, "height": 15, "lower_layer": [5000] * size, "upper_layer": [10000] * size, "events": "".join(events)}) + "</LMU>\n"


def tree_xml(game):
    root = struct_xml("MapInfo", {"name": Text("Game"), "type": 0}).replace("<MapInfo>", '<MapInfo id="0000">')
    info = struct_xml("MapInfo", {"name": Text("map one"), "parent_map": 0, "indentation": 1, "type": 1, "encounter_steps": 0, "save": 1,
                                  "background_type": 2, "background_name": Text("back2"), **game.map_info}, 1)
    start = struct_xml("Start", {"party_map_id": 1, "party_x": START[0], "party_y": START[1], "boat_map_id": 1, "boat_x": 3, "boat_y": 15,
                                 "ship_map_id": 1, "ship_x": 22, "ship_y": 2, "airship_map_id": 1, "airship_x": 17, "airship_y": 8})
    return '<?xml version="1.0" encoding="UTF-8"?>\n<LMT>\n' + struct_xml("TreeMap", {
        "maps": root + info + (struct_xml("MapInfo", {"name": Text("map two"), "parent_map": 0, "indentation": 1, "type": 1},
                                          2) if game.second_map else ""),
        "tree_order": [0, 1, 2] if game.second_map else [0, 1], "active_node": 1, "start": start}) + "</LMT>\n"


BATTLE_FILES = ("Backdrop/", "Monster/", "Battle2/", "BattleCharSet/", "BattleWeapon/", "Frame/")


def pictures(game):
    result = {path: data for path, data in battle.pictures(game).items() if game.fights or not path.startswith(BATTLE_FILES)}
    rng = game.random("pictures")
    for path, what, width, height in (("Picture/sheet", "picture", 128, 96), ("Picture/pic2", "picture", 200, 150), ("Picture/picX", "picture", 16, 16),
                                      ("ChipSet/chip1", "chipset", 480, 256), ("Panorama/sky0", "panorama", 320, 240),
                                      ("Panorama/sky1", "panorama", 160, 160)):
        result[path] = draw.image(what, width, height, rng.below(3), rng.weighted([(8, "png8"), (1, "xyz"), (1, "bmp8")]))
    return result


# ---------------------------------------------------------------- what the player does


def presses_of(game):
    """{frame: buttons}: the decision button again and again for the messages, some steps, and what a command waits for"""
    if game.fights:
        return fight_presses(game)
    rng = game.random("buttons")
    presses = {5: ["DECISION"]}  # ends the logo; the frames count anew when the game starts
    frame = 12
    while frame < game.last - 2:
        button = rng.weighted([(12, "DECISION"), (8 if game.theme == "menus" else 2, "CANCEL"), (2, "UP"), (2, "DOWN"), (2, "LEFT"), (2, "RIGHT"),
                               (1, "SHIFT"), (1, "N3"), (1, "N7"), (1, "PLUS")])
        if game.walks and rng.percent(70):
            button = rng.pick(list(scenarios.DIRECTIONS))
        hold = rng.between(4, 24) if button in scenarios.DIRECTIONS else 1
        for i in range(hold):
            if frame + i < game.last:
                presses.setdefault(frame + i, []).append(button)
        frame += hold + rng.between(1, 7)
    return presses


def fight_presses(game):
    """Quick choices, so that much happens in a battle"""
    rng = game.random("buttons")
    presses = {5: ["DECISION"]}
    frame = 12
    monsters = game.theme == "monsters"
    while frame < game.last - 2:
        for button in rng.weighted([(20 if monsters else 6, ["DECISION"]), (3, ["DOWN", "DECISION"]), (4 if monsters else 2, ["DOWN", "DOWN", "DECISION"]),
                                    (2, ["RIGHT", "DECISION"]), (1, ["UP", "DECISION"]), (1, ["CANCEL"]), (1, ["DOWN"])]):
            presses[frame] = [button]
            frame += rng.between(2, 6)
        frame += rng.weighted([(4, 0), (1, rng.between(5, 25))])
    return {frame: buttons for frame, buttons in presses.items() if frame < game.last}


KEY_NAMES = ["LSHIFT", "RSHIFT", "LCTRL", "RETURN", "SPACE", "ESCAPE", "PGUP", "PGDN", "HOME", "ENDS", "INSERT", "DEL", "UP", "DOWN", "LEFT", "RIGHT",
             "A", "B", "M", "Q", "S", "W", "Z", "N0", "N1", "N9", "KP0", "KP5", "KP9", "KP_ADD", "KP_MULTIPLY", "KP_SUBTRACT", "F1", "F12", "COMMA",
             "PERIOD"]


def keyboard(game):
    """Raw keys and the mouse, for --keys. These frames count from the start of the program."""
    rng = game.random("keyboard")
    lines = []
    frame = 1
    while frame < game.last + 100:
        keys = [rng.pick(game.key_names) for _ in range(rng.weighted([(4, 0), (5, 1), (2, 2), (1, 4)]))] if frame > 60 else []
        lines.append(" ".join([str(frame), f"{rng.between(-5, 330)},{rng.between(-5, 250)}", *dict.fromkeys(keys)]))
        frame += rng.between(1, 12)
    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------- program

def versions(*pairs):
    return lambda rng, theme: rng.weighted(list(pairs))


def small_version(rng, theme):
    if theme == "commands":
        return "2000"
    # The English version has already what two of the patches add
    return rng.weighted([(0 if theme in ("this", "pictures") else 1, "2003e"), (3, "2003"), (3, "2000")])


# Kind of games: (what makes them, their themes, version of RPG Maker)
PATCHES = {
    "maniac": (maniac, list(MANIAC), versions((8, "2003e"), (1, "2003"))),
    "easyrpg": (easyrpg, list(EASYRPG), versions((5, "2003e"), (3, "2000"), (1, "2003"))),
    "dynrpg": (dynrpg, list(DYNRPG), versions((5, "2003e"), (3, "2003"), (2, "2000"))),
    "destiny": (destiny, ["comments"], versions((1, "2003e"), (1, "2003"), (1, "2000"))),
    "keypatch": (keypatch, list(KEYPATCH), versions((2, "2003e"), (3, "2003"), (3, "2000"))),
    "powermode": (powermode, list(POWERMODE), versions((2, "2003e"), (4, "2003"), (1, "2000"))),
    "small": (small, [*SMALLS, "monsters"], small_version),
    "battle": (battles, ["hooks", "commands", "mix"], versions((5, "2003e"), (2, "2003"), (2, "2000"))),
}
KINDS = [*PATCHES, "none"]
PATCHES["deadly"] = deadly, list(DEADLY), versions((1, "2003e"))  # only when asked for


def case_of(game, games):
    """The run of a game, as scenarios.run_all takes it"""
    rng = game.random("run")
    log = scenarios.input_log(presses_of(game), game.last, False)
    args = ["--new-game", "--language", "none", *(["--no-patch"] if game.plain else []), "--max-frames", str(game.last + 400), *game.args]
    if game.key_names:
        args += ["--keys", str(Path(games).resolve() / game.folder / "keys.txt")]
    return {"name": game.folder, "game": game.folder, "folder": game.folder, "encoding": game.encoding, "seed": str(1 + rng.below(1000)),
            "args": args, "timeout": 60, "log": log}


def generator():
    """What the games are made with, so that older ones are made again"""
    sources = (__file__, battle.__file__, base.__file__, draw.__file__, scenarios.__file__, sound_cases.__file__)
    return f"{zlib.crc32(b''.join(Path(source).read_bytes() for source in sources)):08x}"


def make_game(kind, number, out, lcf2xml):
    game = Game(kind, number)
    root = Path(out) / game.folder
    stamp = root / "generator.txt"  # written last
    if stamp.exists() and stamp.read_text() == generator():
        return
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    files = {"Map0001.emu": map_xml(game), "RPG_RT.emt": tree_xml(game), "RPG_RT.edb": database_xml(game)}
    if game.second_map:
        files["Map0002.emu"] = second_map_xml(game)
    with tempfile.TemporaryDirectory() as temporary:
        paths = []
        for name, text in files.items():
            path = Path(temporary) / name
            path.write_text(text, encoding="utf-8")
            paths.append(str(path))
        done = subprocess.run([lcf2xml, "--2k3" if game.is_2k3 else "--2k", "--encoding", game.encoding, *paths],
                              cwd=root, capture_output=True, text=True)
        if done.returncode or len(list(root.iterdir())) != len(files):
            raise SystemExit(f"{game.folder}: {done.stdout}{done.stderr}")
    data = {f"{path}.{ending}": content for path, (ending, content) in pictures(game).items()}
    data.update({f"{path}.wav": content for path, content in {**battle.SOUNDS, **battle.MORE_SOUNDS}.items()})
    data.update(game.files)
    if game.kind == "2003e":
        data["ultimate_rt_eb.dll"] = b""  # how the engine knows this version
    if game.key_names:
        data["keys.txt"] = keyboard(game).encode()
    data["RPG_RT.ini"] = b"[RPG_RT]\r\nGameTitle=Patches\r\nMapEditMode=2\r\nMapEditZoom=0\r\nFullPackageFlag=1\r\n"
    if game.ini and not game.plain:
        data["EasyRPG.ini"] = ini_text(game.ini)
    data["steps.txt"] = ("\n".join(game.steps) + "\n").encode()
    for path, content in data.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(content)
    stamp.write_text(generator())


def make(options, wanted):
    lcf2xml = options.lcf2xml or os.environ.get("LCF2XML")
    if not lcf2xml or not Path(lcf2xml).exists():
        raise SystemExit("where is lcf2xml? --lcf2xml PROGRAM tells it")
    Path(options.games).mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        jobs = [pool.submit(make_game, kind, number, options.games, os.path.abspath(lcf2xml)) for kind, number in wanted]
        for job in jobs:
            job.result()


def numbers_of(options):
    last = options.first + (min(options.count, len(DEADLY)) if options.kind == "deadly" else options.count)
    return [(kind, number) for kind in ([options.kind] if options.kind else KINDS) for number in range(options.first, last)]


def messages(path):
    """The warnings and errors of an engine log, and what DestinyScript says: that is all that it does"""
    text = re.sub(rf"[^ \n]*/{path.parent.name}/", "", path.read_text(encoding="utf-8", errors="replace"))
    entries = re.split(r"\n(?=[0-4] )", text.rstrip("\n"))
    return [entry for entry in entries[1:] if entry[:2] in ("0 ", "1 ") or "Destiny" in entry]


def compare_logs(options):
    """What the engines complain about, as a count of its own: it is not part of the state"""
    names = sorted({p.parent.name for p in Path(options.a).glob("*/engine.log")} & {p.parent.name for p in Path(options.b).glob("*/engine.log")})
    if not names:
        print("no engine logs in both folders")
        return 0
    different = []
    for name in names:
        a, b = (messages(Path(folder) / name / "engine.log") for folder in (options.a, options.b))
        if a != b:
            at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            different.append((name, *(lines[at] if at < len(lines) else "(no more)" for lines in (a, b))))
    print(f"warnings and errors: {len(names)} logs, {len(different)} different")
    for name, a, b in different[:options.show]:
        print(f"  {name}\n    {a}\n    {b}")
    return 1 if different else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "make"):
        sub = commands.add_parser(name)
        sub.add_argument("--count", type=int, default=150, help="so many games of every kind")
        sub.add_argument("--first", type=int, default=0, help="number of the first game")
        sub.add_argument("--kind", choices=[*KINDS, "deadly"])
        sub.add_argument("--lcf2xml")
        sub.add_argument("--games", required=name == "make", help="folder of the games")
        if name == "run":
            sub.add_argument("--engine", required=True)
            sub.add_argument("--out", required=True)
            sub.add_argument("--sound", action="store_true", help="compare the sound as well")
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
        return max(scenarios.compare(options), compare_logs(options))
    wanted = numbers_of(options)
    if options.command == "make":
        make(options, wanted)
        return 0
    options.games = options.games or str(Path(options.out).resolve()) + ".games"
    cases = [case_of(Game(kind, number), options.games) for kind, number in wanted]
    number, parts = options.part
    names = {case["name"] for case in [c for c in cases if options.only in c["name"]][number::parts]}
    make(options, [which for which, case in zip(wanted, cases) if case["name"] in names])
    layers = "state,pixels,sound" if options.sound else "state,pixels"
    options.extra = ["--layers", layers, "--state-every", "1", *(["--audio"] if options.sound else []), *options.extra]
    Path(options.out).mkdir(parents=True, exist_ok=True)
    return scenarios.run_all(cases, options)


if __name__ == "__main__":
    sys.exit(main())
