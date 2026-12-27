#!/usr/bin/env python3
"""Compares variables, switches, random numbers, drawing and image files.

Both drivers read a script from stdin: `headless ops COMMAND < SCRIPT`. A script
has one operation per line, a word followed by numbers. An unknown word or a wrong
number of arguments ends with exit code 2.

random: the generator behind all random operations
  seed N | lock N | unlock     change the generator, print nothing
  raw                          the next number of the generator
  number FROM TO               a number of the range

variables: also seed, lock and unlock. Everything else prints "RESULT SIZE HASH" with
the number of stored variables and the hash of their values. Messages for the log
come before it as "log MESSAGE", so the counter of warnings is compared too.
OP is one of = + - * / % | & ^ << >>
  new MIN MAX                  start again with these limits, result: digits
  data VALUE...                replace all variables
  limit N                      number of variables in the database
  warnings N                   number of messages that can still be written
  hook 0|1                     with 1 every write is printed, some are refused
                               and some change the same or another variable
  get ID | getindirect ID | valid ID
  getrange ID LENGTH           result: hash of the values
  putrange ID LENGTH           writes 1, 2, 3 ...
  one OP ID VALUE
  range OP FIRST LAST VALUE
  variable OP FIRST LAST ID    operand: the variable ID
  indirect OP FIRST LAST ID    operand: the variable with the id in the variable ID
  random OP FIRST LAST MIN MAX
  array OP FIRST LAST OTHER    operands: the variables from OTHER on
  enumerate FIRST LAST VALUE
  sort FIRST LAST ASCENDING
  shuffle FIRST LAST | reverse FIRST LAST
  swap FIRST LAST OTHER | deref FIRST LAST OTHER
  sortsync FIRST LAST OTHER ASCENDING | shufflesync FIRST LAST OTHER
  dump                         all values

switches: prints like variables
  new | data VALUE... | limit N | warnings N | hook 0|1 | get ID | valid ID
  set ID VALUE | flip ID | setrange FIRST LAST VALUE | fliprange FIRST LAST

blit: images are in the slots 0 to 15. Every operation that changes an image prints
the hash of all its pixels. RECT is X Y WIDTH HEIGHT, OPACITY is TOP BOTTOM SPLIT.
  new SLOT WIDTH HEIGHT TRANSPARENT          prints nothing
  random SLOT opaque|clear|onebit|mixed|any SEED
  opacity SLOT | rectopacity SLOT RECT       0: 8 bit, 1: 1 bit, 2: opaque, 3: transparent
  readonly SLOT                              the same, and remember it for drawing
  clear SLOT | clearrect SLOT RECT
  fill SLOT R G B A | fillrect SLOT RECT R G B A
  blit SLOT X Y SOURCE RECT OPACITY
  fast SLOT X Y SOURCE RECT OPACITY
  tiled SLOT OX OY SOURCE RECT RECT OPACITY  source and destination rectangle
  stretch SLOT RECT SOURCE RECT OPACITY | double SLOT RECT SOURCE RECT
  zoom SLOT X Y OX OY SOURCE RECT OPACITY ZOOMX ZOOMY
  rotate SLOT X Y OX OY SOURCE RECT OPACITY ZOOMX ZOOMY ANGLE
  effects SLOT X Y OX OY SOURCE RECT OPACITY ZOOMX ZOOMY ANGLE DEPTH PHASE
  mixed SLOT ... PHASE MODE                  effects with a number of Bitmap::BlendMode
  waver SLOT X Y SOURCE RECT OPACITY ZOOMX ZOOMY DEPTH PHASE
  flipped SLOT X Y SOURCE RECT OPACITY HORIZONTAL VERTICAL
  mirrored SLOT X Y SOURCE RECT OPACITY HORIZONTAL VERTICAL
  tinted SLOT X Y SOURCE RECT OPACITY R G B GRAY
  blended SLOT X Y SOURCE RECT OPACITY R G B A
  hue SLOT X Y SOURCE RECT ANGLE
  masked SLOT RECT MASK MX MY SOURCE SX SY | maskedfill SLOT RECT MASK MX MY R G B A
  flip SLOT HORIZONTAL VERTICAL | tone SLOT R G B GRAY | blend SLOT R G B A
  part SLOT SOURCE RECT TRANSPARENT          a new image from a part of another one
  color SLOT X Y                             of one pixel
  check SLOT FLAGS                           what CheckPixels finds out
  load SLOT TRANSPARENT FLAGS FILE           size, depth, the same as check, and the hash
  rect size RECT WIDTH HEIGHT | rect adjust|sub|outside RECT RECT | rect pair RECT RECT RECT

Left out because the original has undefined behaviour there (see the comments in the
port for what it does instead): i32::MIN / -1, ranges from ids below 1 with getrange
and shuffle, clearrect with a negative corner, tiled with an empty source rectangle,
rectopacity far above or below an image, sums of ids or coordinates beyond 32 bits,
rotations with an inverse matrix that does not fit into 16 bits, parts outside of the
memory of an image, tinted below the end of the image, check with images that are too
large for pixman, BMP files that end before their pixels, PNG files that end between
two chunks.

The image files are all kinds that image_files.py makes and all images in DATA.
"""
import math
import random
import sys
import tempfile
from pathlib import Path

import image_files
from checklib import Check

MIN, MAX = -2**31, 2**31 - 1
OPS = "= + - * / % | & ^ << >>".split()
LIMITS = [(-999999, 999999), (-9999999, 9999999)]


class Variables:
    """Random operations on variables."""

    def __init__(self, rng):
        self.rng = rng
        # The original crashes for MIN / -1: no division when MIN can occur
        self.extreme = rng.random() < 0.2
        self.ops = [op for op in OPS if op not in "/%"] if self.extreme else OPS
        self.big = rng.random() < 0.1

    def id(self):
        kind = self.rng.random()
        if kind < 0.85:
            return self.rng.randint(1, 40)
        if kind < 0.95:
            return self.rng.randint(-5, 60)
        return self.rng.randint(-100, 3000 if self.big else 200)

    def range(self, lowest=-10):
        first = max(self.id(), lowest)
        kind = self.rng.random()
        if kind < 0.05:
            return first, self.id()
        return first, first + self.rng.randint(0, 1000 if self.big and kind > 0.9 else 30)

    def value(self):
        kind = self.rng.random()
        if kind < 0.4:
            return self.rng.randint(-50, 50)
        if kind < 0.6:
            return self.rng.choice([-1, 0, 1, 2, -2, 31, 32, 33, -31, 255, 65535, 65536])
        if kind < 0.8:
            return self.rng.randint(-20000000, 20000000)
        return self.any()

    def any(self):
        edges = [MAX, MAX - 1, MIN + 1, 2**30, -2**30, 46340, 46341, -46341] + [MIN] * self.extreme
        return self.rng.choice(edges) if self.rng.random() < 0.5 else self.rng.randint(MIN + 1, MAX)

    def setup(self):
        rng = self.rng
        if self.extreme:
            limits = rng.choice([(MIN, MAX), (MIN, 0), (MIN, MIN + 1)] + LIMITS)
        else:
            limits = rng.choice(LIMITS * 3 + [(MIN + 1, MAX), (-1, 0), (0, 1), (-100, 5), (3, 9), (-1000, -10)])
        yield "new", *limits
        yield "limit", rng.choice([0, 10, 50, 5000])
        if rng.random() < 0.5:
            yield "warnings", rng.choice([0, 1000, 100000, -1])
        yield "seed", rng.randint(MIN, MAX)
        yield ("data", *(self.value() for _ in range(rng.randint(0, 45))))

    def step(self):
        rng = self.rng
        op = rng.choice(self.ops)
        name = rng.choice(
            ["one"] * 8 + ["get"] * 3 + ["range", "variable", "indirect", "random", "array"] * 3
            + "getindirect valid getrange putrange enumerate sort shuffle reverse swap deref sortsync shufflesync"
              " data hook limit warnings seed lock unlock".split())
        flag = rng.randint(0, 1)
        if name in ("get", "valid"):
            return name, rng.choice([self.id(), self.id(), self.any()])
        if name == "getindirect":
            return name, self.id()
        if name in ("getrange", "putrange"):
            return name, max(1, self.id()), rng.randint(0, 40)
        if name == "one":
            return name, op, rng.choice([self.id(), self.id(), self.id(), -abs(self.any())]), self.value()
        if name == "range":
            return name, op, *self.range(), self.value()
        if name in ("variable", "indirect", "array"):
            return name, op, *self.range(), self.id()
        if name == "random":
            low, high = self.value(), self.value()
            if rng.random() < 0.95:
                low, high = min(low, high), max(low, high)
            return name, op, *self.range(), low, high
        if name == "enumerate":
            return name, *self.range(), self.value()
        if name == "sort":
            return name, *self.range(), flag
        if name == "shuffle":
            return name, *self.range(lowest=1)
        if name == "reverse":
            return name, *self.range()
        if name in ("swap", "deref", "shufflesync"):
            return name, *self.range(), self.id()
        if name == "sortsync":
            return name, *self.range(), self.id(), flag
        if name == "data":
            # Not often, it replaces everything that has happened
            return (name, *(self.value() for _ in range(40))) if rng.random() < 0.1 else ("get", 1)
        if name == "hook":
            return name, int(rng.random() < 0.2)
        if name == "limit":
            return name, rng.choice([0, 20, 100, 5000])
        if name == "warnings":
            return name, rng.randint(0, 20)
        if name in ("seed", "lock"):
            return name, self.value()
        return (name,)


def variable_edges():
    """All operations with all pairs of special values, and the limits of the id."""
    values = [MIN, MIN + 1, -46341, -46340, -10, -3, -1, 0, 1, 2, 3, 7, 31, 32, 33, 46340, 46341, 65536, MAX - 1, MAX]
    for limits in [(MIN, MAX)] + LIMITS:
        for op in OPS:
            script = [("new", *limits)]
            for old in values:
                for value in values:
                    if op in "/%" and old == MIN and value == -1:
                        continue
                    script += [("data", old), ("one", op, 1, value)]
                    script += [("data", old, old, old, value), ("range", op, 1, 3, value)]
                    script += [("data", old, old, old, value), ("array", op, 1, 3, 2) if op not in "/%" else ("get", 1)]
            yield f"variables {op} {limits}", script
    ids = [MIN + 1, -10000, -1, 0, 1, 2, 3, 4, 5, 9]
    script = []
    for first in ids:
        for last in ids:
            for command in ("range + {} {} 5", "enumerate {} {} 2147483645", "sort {} {} 0", "variable + {} {} 2",
                            "indirect - {} {} 3", "random = {} {} -5 5"):
                script += [("new", MIN, MAX), ("data", 5, -4, 3, 1), (command.format(first, last),), ("dump",)]
            if min(first, last) >= -10000:
                for command in ("array = {} {} 3", "array = {} {} -2", "array * {} {} 1", "swap {} {} 2", "deref {} {} 1",
                                "sortsync {} {} 2 1", "shufflesync {} {} 3", "reverse {} {}"):
                    script += [("new", MIN, MAX), ("data", 5, -4, 3, 1), (command.format(first, last),), ("dump",)]
    yield "variables ranges", script
    # Every read of an id below 1 is a warning, so the log shows what is read in which order
    script = []
    for first in (-4, -1, 0, 1, 2):
        for last in (-3, -1, 0, 2, 4):
            for other in (-6, -1, 0, 1, 3):
                for command in ("array = {} {} {}", "array + {} {} {}", "variable + {} {} {}", "indirect = {} {} {}",
                                "swap {} {} {}", "deref {} {} {}", "sortsync {} {} {} 1", "sortsync {} {} {} 0",
                                "shufflesync {} {} {}"):
                    script += [("new", MIN, MAX), ("data", 5, -4, 3, 1), ("warnings", 100),
                               (command.format(first, last, other),)]
    yield "variables warnings", script
    limits = [(-1, 0), (0, 9), (0, 10), (-99, 10), (-100, 99), (-999, 1000), (-99999, 99999), (0, 999999999),
              (0, 1000000000), (MIN, 0), (0, MAX), (MIN, MAX)]
    yield "variables digits", [("new", *limit) for limit in limits]
    yield "variables large id", [("one", "=", 9999999, 5), ("range", "+", 9999990, 9999999, 1), ("get", MAX), ("get", MIN)]


def switch_step(rng):
    name = rng.choice("get set flip setrange fliprange".split() * 4 + "valid data limit warnings hook".split())
    any_id = lambda: rng.choice([rng.randint(1, 40), rng.randint(1, 40), rng.randint(-5, 200)])
    first = any_id()
    last = first + rng.randint(-2, 40)
    flag = rng.randint(0, 1)
    if name in ("get", "valid"):
        return name, rng.choice([first, first, rng.randint(MIN, MAX)])
    return {
        "set": (name, first, flag),
        "flip": (name, first),
        "setrange": (name, first, last, flag),
        "fliprange": (name, first, last),
        "data": (name, *(rng.randint(0, 1) for _ in range(30))) if rng.random() < 0.1 else ("get", 1),
        "limit": (name, rng.choice([0, 20, 5000])),
        "warnings": (name, rng.randint(0, 20)),
        "hook": (name, int(rng.random() < 0.2)),
    }[name]


SIZES = [0, 1, 2, 3, 5, 7, 8, 9, 15, 16, 17, 24, 31, 32, 33, 40, 50, 64]
KINDS = ["opaque", "clear", "onebit", "mixed", "mixed", "any"]


class Blit:
    """Random operations on images."""

    slots = 6

    def __init__(self, rng):
        self.rng = rng
        self.sizes = {}

    def new(self, slot):
        rng = self.rng
        width, height = rng.choice(SIZES), rng.choice(SIZES)
        if rng.random() < 0.02:
            width, height = rng.choice([(32766, 2), (32767, 2), (2, 32766), (2, 32767), (70000, 1), (3, 700)])
        self.sizes[slot] = width, height
        return "new", slot, width, height, int(rng.random() < 0.7)

    def setup(self):
        for slot in range(self.slots):
            yield self.new(slot)
            yield "random", slot, self.rng.choice(KINDS), self.rng.randint(0, MAX)
            if self.rng.random() < 0.4:
                yield "readonly", slot

    def part(self, size, inside):
        """Start and length of a part of an image, for one direction."""
        rng = self.rng
        kind = rng.random()
        if kind < 0.35:
            return 0, max(size, int(inside))
        if inside or kind < 0.65:
            start = rng.randint(0, max(size - 1, 0))
            return start, rng.randint(1, max(size - start, 1))
        if kind < 0.97:
            return rng.randint(-20, size + 10), rng.randint(-3, size + 20)
        start = rng.choice([-32769, -32768, -32767, -40000, 32765, 32766, 32767, 40000, 10**9, -10**9, MIN])
        return start, rng.choice([1, 2, -start if start > MIN else 5, 5 - start if start > MIN else MAX, 40000, 65536, 10**9])

    def rect(self, slot, inside=False):
        width, height = self.sizes[slot]
        (x, w), (y, h) = self.part(width, inside), self.part(height, inside)
        return x, y, w, h

    def position(self, slot):
        if self.rng.random() < 0.4:
            return 0, 0
        width, height = self.sizes[slot]
        if self.rng.random() < 0.02:
            return self.rng.choice([-40000, -32768, -32760, 32767, 10**9]), 0
        return self.rng.randint(-20, width + 3), self.rng.randint(-20, height + 3)

    def opacity(self, height):
        rng = self.rng
        height = min(height, MAX // 2)
        value = lambda: rng.choice([0, 1, 127, 128, 254, 255, 255, -5, 256, 300, rng.randint(0, 255)])
        kind = rng.random()
        if kind < 0.4:
            return 255, 255, 0
        if kind < 0.7:
            return (value(),) * 2 + (rng.choice([0, 0, 4]),)
        split = rng.choice([rng.randint(0, max(height, 0)), rng.randint(-3, 80), 1, height, height + 1, 2 * height, 32767, 40000])
        return value(), value(), split

    def step(self):
        rng = self.rng
        dst = rng.randrange(self.slots)
        src = (dst + rng.randrange(1, self.slots)) % self.slots
        name = rng.choice(["blit"] * 10 + ["fast"] * 4 + ["tiled"] * 7 + ["fillrect"] * 3
                          + "new random random clear fill clearrect opacity rectopacity rectopacity readonly".split())
        color = [rng.choice([0, 1, 128, 254, 255, rng.randint(0, 255)]) for _ in range(4)]
        if name == "new":
            return self.new(dst)
        if name == "random":
            return name, dst, rng.choice(KINDS), rng.randint(0, MAX)
        if name == "fill":
            return name, dst, *color
        if name == "fillrect":
            return name, dst, *self.rect(dst), *color
        if name == "clearrect":
            x, y, w, h = self.rect(dst)
            x, y = max(x, 0), max(y, 0)
            return name, dst, x, y, min(w, MAX - x), min(h, MAX - y)
        if name == "rectopacity":
            x, y, w, h = self.rect(dst)
            return name, dst, x, min(max(y, -10000), 10000), w, max(h, -10000)
        if name in ("blit", "fast"):
            rect = self.rect(src)
            return name, dst, *self.position(dst), src, *rect, *self.opacity(rect[3])
        if name == "tiled":
            if rng.random() < 0.8:
                rect = self.rect(src, inside=True)
            else:
                rect = rng.randint(-9, 40), rng.randint(-9, 40), rng.randint(1, 60), rng.randint(1, 60)
            offset = lambda size: rng.choice([0, 0, size - 1, size, rng.randint(-100, 100), rng.randint(-10**6, 10**6)])
            return name, dst, offset(rect[2]), offset(rect[3]), src, *rect, *self.rect(dst), *self.opacity(rect[3])
        return name, dst


def blit_edges():
    """Every kind of image on every kind of image, with special sizes and opacities."""
    opacities = [(255, 255, 0), (0, 0, 0), (1, 1, 0), (128, 128, 0), (254, 254, 0), (255, 128, 5), (0, 255, 3), (255, 0, 9),
                 (1, 254, 1), (300, 100, 4), (-1, 200, 4)]
    for size in [(0, 0), (0, 4), (4, 0), (1, 1), (1, 9), (9, 1), (8, 8), (19, 11), (33, 10)]:
        script = []
        for src_alpha in (1, 0):
            for dst_alpha in (1, 0):
                for kind in KINDS:
                    script += [("new", 0, 24, 13, dst_alpha), ("new", 1, *size, src_alpha), ("random", 1, kind, 7),
                               ("opacity", 1)]
                    for readonly in ([], [("readonly", 1)]):
                        script += readonly
                        for opacity in opacities:
                            for x, y in [(0, 0), (-1, -1), (3, 2), (20, 10), (24, 0), (0, 13)]:
                                script += [("random", 0, "any", 5), ("blit", 0, x, y, 1, 0, 0, *size, *opacity)]
                            script += [("blit", 0, 1, 1, 1, -2, -2, size[0] + 4, size[1] + 4, *opacity),
                                       ("fast", 0, 1, 1, 1, -2, -2, size[0] + 4, size[1] + 4, *opacity)]
                            if min(size) > 0:
                                script += [("tiled", 0, 2, 3, 1, 0, 0, *size, 1, 1, 21, 9, *opacity),
                                           ("tiled", 0, -2, -3, 1, 1, 0, *size, -3, -2, 40, 40, *opacity)]
        yield f"blit {size[0]}x{size[1]}", script
    # pixman accepts a negative size when the other one is 0
    script = [("new", 2, 9, 9, 1)]
    for slot, size in enumerate([(0, -5), (-5, 0)]):
        script += [("new", slot, *size, 1), ("opacity", slot), ("rectopacity", slot, 0, 0, 5, 5), ("clear", slot),
                   ("fill", slot, 1, 2, 3, 4), ("clearrect", slot, 0, 0, 5, 5), ("fillrect", slot, 0, 0, 5, 5, 1, 2, 3, 4)]
        for name in ("blit", "fast"):
            for opacity in (255, 128):
                script += [("random", 2, "any", 5), (name, 2, 1, 1, slot, 0, 0, 4, 4, opacity, opacity, 0),
                           (name, slot, 0, 0, 2, 0, 0, 4, 4, opacity, opacity, 0)]
        script += [("random", 2, "any", 5), ("tiled", 2, 0, 0, slot, 0, 0, 2, 2, 0, 0, 5, 5, 128, 128, 0)]
    yield "blit negative size", script
    script = [("new", 0, 9, 3, 1)]
    for alpha in (0, 1, 2, 127, 128, 254, 255):
        for color in (0, 1, 127, 128, 254, 255):
            script += [("random", 0, "any", color), ("fillrect", 0, 0, 0, 9, 2, color, 255 - color, color // 2, alpha),
                       ("fill", 0, color, 255 - color, color // 2, alpha)]
    yield "blit colors", script
    # All pairs of an alpha value and a color value, for every rounding error
    script = [("new", 0, 256, 1, 1), ("new", 1, 256, 1, 1)]
    for y in range(256):
        script += [("fill", 0, 255, 128, 3, 255), ("random", 1, "mixed", y), ("random", 0, "any", y), ("blit", 0, 0, 0, 1, 0, 0, 256, 1, y, y, 0),
                   ("random", 0, "mixed", y), ("fillrect", 0, 0, 0, 256, 1, y, 100, 255 - y, y)]
    yield "blit rounding", script
    # Large rectangles of which only a small part is visible: with an opacity pixman
    # also counts the part that is cut off, and the split has steps of 1 / 65536
    script = [("new", 0, 9, 9, 1), ("new", 1, 9, 9, 1), ("random", 1, "mixed", 1)]
    for opacity in [(255, 255, 0), (128, 128, 0), (255, 100, 3)]:
        for far in (32750, 32757, 32758, 32759, 32766, 32767, 32768, 40000, 65535, 65536, 65537, 10**6):
            script += [("random", 0, "any", far),
                       ("blit", 0, -far, 0, 1, -far, 0, far + 9, 9, *opacity),
                       ("blit", 0, 0, -far, 1, 0, -far, 9, far + 9, *opacity),
                       ("blit", 0, 0, 0, 1, 0, 0, far, 9, *opacity),
                       ("blit", 0, 0, 0, 1, 0, 0, 9, far, *opacity),
                       ("blit", 0, 9 - far, 0, 1, 9 - far, 0, far, 9, *opacity)]
    yield "blit large rectangles", script
    # Narrow patterns on wide images
    script = []
    for src_alpha, dst_alpha in ((1, 1), (1, 0), (0, 1), (0, 0)):
        script += [("new", 0, 200, 5, dst_alpha), ("new", 1, 40, 4, src_alpha), ("random", 1, "mixed", 6)]
        for width in (1, 2, 3, 5, 7, 8, 16, 31, 32, 33):
            for opacity in ((255, 255, 0), (128, 128, 0), (200, 100, 1)):
                for x, size in ((0, 200), (-3, 90), (7, 64), (7, 65)):
                    script += [("random", 0, "any", size), ("tiled", 0, 5, -1, 1, 0, 0, width, 4, x, -1, size, 9, *opacity),
                               ("tiled", 0, 0, 0, 1, 40 - width, 1, width, 2, x, 0, size, 5, *opacity)]
    yield "blit narrow patterns", script
    # pixman does not draw images and patterns from 32767 pixels on
    script = [("new", 0, 9, 9, 1), ("new", 1, 9, 9, 1), ("random", 1, "mixed", 1)]
    for size in (32765, 32766, 32767, 32768):
        for width, height in ((size, 2), (2, size)):
            whole = 0, 0, width, height
            script += [("new", 2, width, height, 1), ("random", 2, "mixed", 2), ("new", 3, width, height, 0)]
            for opacity in ((255, 255, 0), (128, 128, 0), (200, 100, 1)):
                script += [("random", 0, "any", size), ("blit", 0, 1, 1, 2, 0, 0, 2, 2, *opacity),
                           ("fast", 0, 3, 3, 2, 0, 0, 2, 2, *opacity),
                           ("tiled", 0, 1, 1, 2, *whole, 0, 0, 9, 4, *opacity),
                           ("tiled", 0, -2, -2, 2, *whole, 0, 4, 9, 5, *opacity),
                           # Larger than its image
                           ("tiled", 0, 0, 0, 1, *whole, 0, 0, 9, 9, *opacity),
                           ("random", 3, "any", size), ("blit", 3, 0, 0, 2, *whole, *opacity),
                           ("tiled", 3, 0, 0, 1, 0, 0, 9, 9, *whole, *opacity),
                           ("fillrect", 3, *whole, 5, 6, 7, opacity[1])]
    yield "blit limits of pixman", script
    # Patterns of one row and one column over many pixels
    script = [("new", 0, 32766, 2, 1), ("new", 1, 2, 32766, 1), ("new", 2, 1, 1, 1), ("random", 2, "opaque", 1)]
    for split in (1, 2, 32766, 32767, 32768, 32769, 65534, 65535, 65536):
        for dst, size in ((0, (32766, 2)), (1, (2, 32766)), (1, (2, 32767))):
            script += [("clear", dst), ("tiled", dst, 0, 0, 2, 0, 0, 1, 1, 0, 0, *size, 200, 100, split)]
    yield "blit split of a pixel", script
    # The position of the split has rounding errors for tall images
    for height in (239, 240, 300, 1000, 3000, 20000):
        script = [("new", 0, 2, height, 1), ("new", 1, 2, height, 1), ("random", 1, "opaque", 1)]
        for split in (1, 2, height // 2, height - 1, height, height + 1, 2 * height, 32767, 32768, 65535, 65536):
            script += [("clear", 0), ("blit", 0, 0, 0, 1, 0, 0, 2, height, 200, 100, split)]
        yield f"blit split {height}", script


def angles(rng):
    """In 256 steps for a circle as the engine does it, and others."""
    kind = rng.random()
    if kind < 0.6:
        return rng.randint(0, 255) * (2 * math.pi) / 256
    if kind < 0.8:
        return rng.randint(-5, 5) * math.pi / 2
    return rng.choice([0.0, rng.uniform(-10, 10), rng.uniform(-0.01, 0.01), 1e-6, 1e9])


def zooms(rng):
    """The engine divides percentages by 100."""
    def one():
        if rng.random() < 0.04:
            return rng.choice([0.0, -1.0, -0.5, 1e-5, 1e-3, 300.0, 40000.0, 1e6, 1e10, rng.uniform(-3, 3)])
        return rng.choice([1.0, 0.5, 2.0, rng.randint(1, 100) / 100, rng.randint(1, 400) / 100, rng.randint(0, 2000) / 100])
    x = one()
    return x, x if rng.random() < 0.6 else one()


def has_inverse(position, origin, zoom, angle):
    """Whether the numbers of the inverse matrix fit into 16 bits. The original does not notice when they do not."""
    x, y = ((number + 0x8000 & 0xffff) - 0x8000 for number in position)
    if min(map(abs, zoom)) < 1e-4:
        return False
    cos, sin = math.cos(angle), math.sin(angle)
    numbers = 1 / zoom[0], 1 / zoom[1], origin[0] - (x * cos + y * sin) / zoom[0], origin[1] - (y * cos - x * sin) / zoom[1]
    return max(map(abs, numbers)) < 32700


class Drawing(Blit):
    """Random operations that change more than the position of the pixels."""

    names = ("stretch double zoom zoom rotate rotate rotate rotate effects mixed mixed mixed waver waver flipped flipped mirrored tinted tinted "
             "tinted blended blended hue masked maskedfill flip tone blend part color check random random readonly new").split()

    def tone(self):
        rng = self.rng
        parts = [rng.choice([128, 128, 128, 0, 255, 100, 150, rng.randint(0, 255)]) for _ in range(3)]
        return *parts, rng.choice([128, 128, 0, 255, 129, rng.randint(0, 255)])

    def color(self):
        return [self.rng.choice([0, 1, 128, 254, 255, self.rng.randint(0, 255)]) for _ in range(4)]

    def point(self, slot):
        width, height = self.sizes[slot]
        return self.rng.choice([(0, 0), (width // 2, height // 2), (self.rng.randint(-9, 70), self.rng.randint(-9, 70))])

    def step(self):
        rng = self.rng
        name = rng.choice(self.names)
        dst = rng.randrange(self.slots)
        src, other = ((dst + i) % self.slots for i in rng.sample(range(1, self.slots), 2))
        flags = rng.randint(0, 1), rng.randint(0, 1)
        if name in ("new", "part") and max(self.sizes[dst]) > 1000:
            return self.new(dst)
        if name == "new":
            return self.new(dst)
        if name == "random":
            return name, dst, rng.choice(KINDS), rng.randint(0, MAX)
        if name == "readonly":
            return name, dst
        if name == "flip":
            return name, dst, *flags
        if name == "tone":
            return name, dst, *self.tone()
        if name == "blend":
            return name, dst, *self.color()
        if name == "color":
            return name, dst, *self.inner_point(dst)
        if name == "check" and max(self.sizes[dst]) > 32766:
            # The original does not set the colors
            return "readonly", dst
        if name == "check":
            return name, dst, rng.choice([2, 4, 6, 1 << 16, 6 | 1 << 16])
        if name == "part":
            rect = self.rect(src, inside=True)
            self.sizes[dst] = rect[2:]
            return name, dst, src, *rect, flags[0]
        if name in ("masked", "maskedfill"):
            rect = self.rect(dst)
            mask = name, dst, *rect, src, *self.point(src)
            return *mask, *((other, *self.point(other)) if name == "masked" else self.color())
        rect = self.rect(src)
        if name in ("stretch", "double"):
            target = self.rect(dst)
            return name, dst, *target, src, *rect, *(self.opacity(rect[3]) if name == "stretch" else ())
        position = self.position(dst)
        if name == "hue":
            return name, dst, *position, src, *rect, rng.choice([0.0, 360.0, 720.0, -90.0, rng.randint(0, 360) * 1.0, rng.uniform(-400, 900)])
        opacity = self.opacity(rect[3])
        if name in ("zoom", "rotate", "effects", "mixed"):
            if name != "zoom":
                # Other parts are read from the wrong place, also from outside of the memory
                rect = 0, 0, *self.sizes[src]
            origin, zoom, angle = self.point(src), zooms(rng), angles(rng)
            if name in ("effects", "mixed"):
                angle = rng.choice([0.0, angle])
            if name == "mixed" and rng.random() < 0.4:
                zoom = 1.0, 1.0
            if name != "zoom" and not has_inverse(position, origin, zoom, angle):
                zoom = 1.0, 1.0
            numbers = name, dst, *position, *origin, src, *rect, *opacity, *zoom
            if name == "zoom":
                return numbers
            if name == "rotate":
                return *numbers, angle
            numbers = *numbers, angle, rng.choice([0, 0, rng.randint(-20, 100)]), angles(rng)
            return numbers if name == "effects" else (*numbers, rng.choice([4, 5, 6, rng.randint(-1, 17)]))
        if name == "tinted" and self.tints_outside(dst, *position, *rect[2:]):
            position = 0, 0
        numbers = name, dst, *position, src, *rect, *opacity
        if name == "waver":
            return *numbers, *zooms(rng), rng.choice([0, rng.randint(1, 10), rng.randint(-50, 200)]), angles(rng)
        if name in ("flipped", "mirrored"):
            return *numbers, *flags
        return *numbers, *(self.tone() if name == "tinted" else self.color())

    def tints_outside(self, slot, x, y, w, h):
        """Whether the original changes the memory behind the image."""
        width, height = self.sizes[slot]
        w, h = min(w & 0xffff, width & 0xffff), min(h & 0xffff, height & 0xffff)
        return 0 <= x < width and 0 <= y < height and w * h > 0 and (y + h - 1) * width + x + w > width * height

    def inner_point(self, slot):
        width, height = self.sizes[slot]
        return self.rng.randint(-1, width), self.rng.randint(-1, height)


def drawing_edges():
    """All angles, zooms and tints that the engine uses."""
    circle = 2 * math.pi
    whole = 0, 0, 80, 60
    for src_alpha, dst_alpha in ((1, 1), (1, 0), (0, 0), (0, 1)):
        formats = f"{src_alpha}{dst_alpha}"
        images = [("new", 0, 160, 120, dst_alpha), ("new", 1, *whole[2:], src_alpha), ("random", 1, "mixed", 1), ("random", 0, "any", 1)]
        script = [*images]
        for step in range(256):
            zoom = 1.0 if step % 2 else (step + 1) / 100
            opacity = (255, 255, 0) if step % 4 < 2 else (step, 255 - step, step % 60)
            script += [("rotate", 0, 80, 60, 40, 30, 1, *whole, *opacity, zoom, zoom, step * circle / 256),
                       ("waver", 0, 40, 30, 1, *whole, *opacity, zoom, zoom, step % 11, step * circle / 256)]
        yield f"rotated {formats}", script
        script = [*images]
        for percent in range(201):
            opacity = (255, 255, 0) if percent % 4 < 2 else (percent, 255 - percent, percent % 60)
            script += [("zoom", 0, 80, 60, 40, 30, 1, *whole, *opacity, percent / 100, percent / 100),
                       ("zoom", 0, 0, 0, 0, 0, 1, 5, 7, 40, 30, *opacity, percent / 50, percent / 100)]
        yield f"zoomed {formats}", script
        script = [*images]
        for opaque in ([("random", 1, "opaque", 1)], [("random", 1, "onebit", 1)], [("random", 1, "mixed", 1)]):
            for readonly in ([], [("readonly", 1)]):
                script += opaque + readonly
                for value in range(0, 256, 3):
                    for tone in ((value, 128, 255 - value, 128), (128, 128, 128, value), (255 - value, value, 100, 255 - value)):
                        script += [("tinted", 0, 0, 0, 1, *whole, 255, 255, 0, *tone)]
                    script += [("blended", 0, 0, 60, 1, *whole, 255, 255, 0, value, 255 - value, 100, value)]
                script += [("random", 1, "mixed", 2)]
        yield f"tinted {formats}", script
    # All pairs of a color and a tint, with an alpha value for the third mode
    script = [("new", 0, 256, 2, 1), ("new", 1, 256, 2, 1), ("new", 2, 1, 1, 1)]
    for value in range(256):
        script += [("fill", 0, value, value, value, 255), ("tone", 0, value, value, value, 255 - value)]
        for y in range(2):
            script += [("random", 0, "any", value), ("random", 1, "clear", 0), ("tone", 0, value, 255 - value, 127 + y, 128),
                       ("random", 0, "mixed", value), ("tone", 0, 128, 128, 128, value), ("hue", 1, 0, 0, 0, 0, 0, 256, 2, value * 1.5)]
    yield "tints", script


def mode_edges():
    """All ways to mix pixels, with all pairs of an alpha value of both images and all opacities."""
    for mode in range(17):
        for src_alpha, dst_alpha in ((1, 1), (1, 0), (0, 0), (0, 1)):
            script = [("new", 0, 80, 70, dst_alpha), ("new", 1, 64, 64, src_alpha)]
            for i in range(256):
                opacity = (255, 255, 0) if i % 4 < 2 else (i, i, 0) if i % 4 == 2 else (i, 255 - i, i % 60)
                script += [("random", 0, KINDS[i % 5], i), ("random", 1, KINDS[i // 5 % 6], i + 1000),
                           ("mixed", 0, i % 21 - 2, i % 9 - 1, 0, 0, 1, -(i % 3), i % 2, 70, 66, *opacity, 1.0, 1.0, 0.0, 0, 0.0, mode)]
            script += [("readonly", 1), ("random", 0, "any", 1), ("mixed", 0, 1, 1, 0, 0, 1, 0, 0, 64, 64, 255, 255, 0, 1.0, 1.0, 0.0, 0, 0.0, mode)]
            yield f"mode {mode} {src_alpha}{dst_alpha}", script


def rect_script(rng, count):
    def rect():
        return [rng.randint(-20, 40), rng.randint(-20, 40), rng.randint(-5, 50), rng.randint(-5, 50)]
    for _ in range(count):
        name = rng.choice(["size", "adjust", "sub", "outside", "pair"])
        yield ("rect", name, *rect(), *(rect()[:2] if name == "size" else rect()), *(rect() if name == "pair" else ()))


def number_edges():
    """The first number of seed 1 is the smallest that is accepted, then the largest that is thrown away."""
    first = 1791095845
    for highest in (MAX - first, MAX - first - 1):
        yield from [("seed", 1), ("raw",), ("seed", 1), ("number", MIN, highest), ("raw",)]


def number_script(rng, count):
    yield ("raw",)
    for _ in range(count):
        kind = rng.random()
        if kind < 0.02:
            yield "seed", rng.randint(MIN, MAX)
        elif kind < 0.04:
            yield "lock", rng.randint(-200, 200)
        elif kind < 0.08:
            yield ("unlock",)
        elif kind < 0.2:
            yield ("raw",)
        else:
            low = rng.choice([0, 1, MIN, rng.randint(MIN, MAX), rng.randint(-200, 200)])
            high = rng.choice([MAX, low, rng.randint(low, MAX), min(MAX, low + rng.randint(0, 200)), rng.randint(MIN, MAX)])
            yield "number", low, high


IMAGE_FLAGS = {"system": 2 | 8 | 1 << 16, "chipset": 4 | 1 << 16}


def compare_images(check, rng, rounds, folder):
    """Compares files that are made here and those of the test games. Returns their number."""
    def load(files, flags):
        lines = (f"load 0 {transparent} {flag} {file}\n" for file, flag in zip(files, flags) for transparent in (1, 0))
        return "".join(lines).encode()

    def compare(name, files, flags):
        text = load(files, flags)
        a = check.run(check.cpp, ["ops", "blit"], text)
        b = check.run(check.rust, ["ops", "blit"], text)
        if a[0]:
            sys.exit(f"{name}: the original ends with exit code {a[0]}")
        if not check.record(name, a[:2], b[:2], a[2], b[2]):
            for file, flag in zip(files, flags):
                one = load([file], [flag])
                if check.run(check.cpp, ["ops", "blit"], one)[:2] != check.run(check.rust, ["ops", "blit"], one)[:2]:
                    print(f"  first different file: {file}")
                    break

    count = 0
    for name, contents in image_files.groups(rng, rounds):
        files = [folder / f"{name} {i}" for i in range(len(contents))]
        for file, content in zip(files, contents):
            file.write_bytes(content)
        compare(name, files, [rng.choice([0, 2, 2 | 8, 4, 1 << 16]) for _ in files])
        count += len(files)
        if not check.options.keep:
            for file in files:
                file.unlink()
    games = sorted(file for file in Path(check.options.data).rglob("*") if file.suffix.lower() in (".png", ".bmp", ".xyz"))
    # The original reads what is behind these files in the memory
    games = [file for file in games if not file.name.endswith("pixeldata-cropped.bmp")]
    for start in range(0, len(games), 100):
        files = games[start:start + 100]
        compare(f"images of games {start}", files, [IMAGE_FLAGS.get(file.parent.name.lower(), 1 << 16) for file in files])
    return count + len(games)


def main():
    check = Check.from_args(__doc__, lambda parser: parser.add_argument("--keep", help="folder that keeps the images made here"))
    rng = random.Random(check.options.seed)
    rounds = check.options.rounds or 200
    operations = {}

    def compare(name, command, script, code=0):
        script = list(script)
        operations[command] = operations.get(command, 0) + len(script)
        text = "".join(" ".join(map(str, line)) + "\n" for line in script).encode()
        a = check.run(check.cpp, ["ops", command], text)
        b = check.run(check.rust, ["ops", command], text)
        # Two programs that stop at the same mistake in a script would look equal
        if a[0] != code:
            sys.exit(f"{name}: the original ends with exit code {a[0]} after {len(a[1].splitlines())} lines of output")
        check.record(name, a[:2], b[:2], a[2], b[2])

    compare("variables refused limits", "variables", [("new", 5, 5)], code=1)
    compare("variables wrong line", "variables", [("get",)], code=2)
    compare("random edges", "random", number_edges())
    for name, script in variable_edges():
        compare(name, "variables", script)
    for name, script in blit_edges():
        compare(name, "blit", script)
    for name, script in (*drawing_edges(), *mode_edges()):
        compare(name, "blit", script)
    for i in range(rounds):
        variables = Variables(rng)
        compare(f"variables {i}", "variables",
                [*variables.setup(), *(variables.step() for _ in range(600)), ("dump",)])
        blit = Blit(rng)
        compare(f"blit {i}", "blit", [*blit.setup(), *(blit.step() for _ in range(150))])
        drawing = Drawing(rng)
        compare(f"drawing {i}", "blit", [*drawing.setup(), *(drawing.step() for _ in range(300))])
        if i % 4 == 0:
            compare(f"switches {i}", "switches", [switch_step(rng) for _ in range(600)])
            compare(f"random {i}", "random", number_script(rng, 600))
            compare(f"rect {i}", "blit", rect_script(rng, 200))
    with tempfile.TemporaryDirectory() as folder:
        images = compare_images(check, rng, rounds // 20, Path(check.options.keep or folder))
    print(", ".join(f"{command}: {count} lines" for command, count in operations.items()), f"and {images} images")
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
