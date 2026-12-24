#!/usr/bin/env python3
"""Shows where the pictures of two engines differ. The first engine is the original.

  pixel_diff.py one WALK   --a HEADLESS --b HEADLESS --games DIR [--data XML_DIR] --out DIR
  pixel_diff.py set  A B   --a HEADLESS --b HEADLESS --games DIR [--data XML_DIR] --out DIR

The walks are those of one set: with --data the set `maps` of scenarios.py (DIR holds the test
games), without it a folder of games with cases.json (random_maps.py, draw_maps.py).

`one` plays a walk in both engines and finds the first frame with other pixels.
`set` takes two folders that `run` of the set wrote with `-- --layers state,pixels`, plays the
walks that differ once more and groups them by the scene and the size of the difference.

For each walk with other pixels OUT holds WALK.png: original, second engine and difference, one
row for the frame before the first difference, one for that frame and one that is enlarged to
the rectangle which holds all different pixels. Different pixels are pink, the frame around them
is yellow. The same numbers are in the text that is printed and in OUT/WALK.txt.
"""
import argparse
import collections
import concurrent.futures
import itertools
import os
import shutil
import struct
import sys
import zlib
from pathlib import Path

import random_maps
import scenarios

PIXELS = ["--layers", "state,pixels", "--state-every", "1"]
GAP, BACK, PINK, YELLOW = 8, b"\x40\x40\x60", b"\xff\x00\xff", b"\xff\xff\x00"


class Picture:
    def __init__(self, width, height, data=None):
        self.width, self.height = width, height
        self.data = bytearray(data if data is not None else BACK * (width * height))

    def row(self, y, x=0, width=None):
        width = self.width - x if width is None else width
        start = (y * self.width + x) * 3
        return self.data[start:start + width * 3]

    def put(self, x, y, pixels):
        start = (y * self.width + x) * 3
        self.data[start:start + len(pixels)] = pixels

    def draw(self, source, left, top, scale, box):
        """The part box = (x, y, width, height) of source, enlarged"""
        x, y, width, height = box
        for row in range(height):
            line = source.row(y + row, x, width)
            line = b"".join(line[i:i + 3] * scale for i in range(0, len(line), 3))
            for i in range(scale):
                self.put(left, top + row * scale + i, line)


def read_ppm(path):
    data = Path(path).read_bytes()
    magic, size, _, pixels = data.split(b"\n", 3)
    assert magic == b"P6"
    width, height = map(int, size.split())
    return Picture(width, height, pixels)


def write_png(path, picture):
    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    rows = b"".join(b"\0" + bytes(picture.row(y)) for y in range(picture.height))
    Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", picture.width, picture.height, 8, 2, 0, 0, 0))
                           + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))


def difference(a, b):
    """Rectangle (x, y, width, height), number of different pixels, largest difference of a colour, the first one"""
    xs, ys, count, largest, first = [], [], 0, 0, None
    for y in range(a.height):
        one, other = a.row(y), b.row(y)
        if one == other:
            continue
        ys.append(y)
        for x in range(a.width):
            p, q = one[x * 3:x * 3 + 3], other[x * 3:x * 3 + 3]
            if p == q:
                continue
            count += 1
            xs.append(x)
            largest = max(largest, *(abs(i - j) for i, j in zip(p, q)))
            first = first or (x, y, tuple(p), tuple(q))
    if not count:
        return None
    return (min(xs), ys[0], max(xs) - min(xs) + 1, ys[-1] - ys[0] + 1), count, largest, first


def difference_picture(a, b, rect):
    out = Picture(a.width, a.height, bytes(a.width * a.height * 3))
    for y in range(a.height):
        one, other = a.row(y), b.row(y)
        for x in range(a.width):
            p, q = one[x * 3:x * 3 + 3], other[x * 3:x * 3 + 3]
            out.put(x, y, PINK if p != q else bytes([sum(p) // 9]) * 3)
    if rect:
        x0, y0, width, height = rect
        for x in range(max(0, x0 - 1), min(a.width, x0 + width + 1)):
            for y in (y0 - 1, y0 + height):
                if 0 <= y < a.height:
                    out.put(x, y, YELLOW)
        for y in range(max(0, y0), min(a.height, y0 + height)):
            for x in (x0 - 1, x0 + width):
                if 0 <= x < a.width:
                    out.put(x, y, YELLOW)
    return out


def compose(pairs, rect):
    """pairs: [(original, other), ...] one for each frame, the last one is the first that differs"""
    scale = 2
    width, height = pairs[-1][0].width, pairs[-1][0].height
    panel = width * scale
    rows = [(a, b, difference(a, b)) for a, b in pairs]
    zoom = None
    if rect:
        x, y, w, h = rect
        x0, y0 = max(0, x - 4), max(0, y - 4)
        box = (x0, y0, min(width, x + w + 4) - x0, min(height, y + h + 4) - y0)
        zoom = (box, max(1, min(panel // box[2], height * scale // box[3], 24)))
    total = len(rows) * (height * scale + GAP) + (zoom[0][3] * zoom[1] if zoom else -GAP)
    out = Picture(3 * panel + 2 * GAP, total)
    top = 0
    for a, b, found in rows:
        d = difference_picture(a, b, found and found[0])
        for i, source in enumerate((a, b, d)):
            out.draw(source, i * (panel + GAP), top, scale, (0, 0, width, height))
        top += height * scale + GAP
    if zoom:
        a, b, _ = rows[-1]
        for i, source in enumerate((a, b, difference_picture(a, b, rect))):
            out.draw(source, i * (panel + GAP), top, zoom[1], zoom[0])
    return out


def first_pixel_difference(path_a, path_b):
    """(frame, scene, text): the first frame with other pixels. frame is None if there is none; text then says
    why the traces still differ, or is empty. The second result: the first frame where something else differs."""
    state = None
    scene = "-"
    with open(path_a, errors="replace") as fa, open(path_b, errors="replace") as fb:
        for line_a, line_b in itertools.zip_longest(fa, fb, fillvalue=""):
            a, b = line_a.split(), line_b.split()
            scene = next((w[6:] for w in a if w.startswith("scene=")), scene)
            if a == b:
                continue
            pixels = [next((w for w in words if w.startswith("px=")), None) for words in (a, b)]
            if a[:1] != ["F"] or b[:1] != ["F"]:
                return (None, scene, f"one trace goes on with `{line_a[:80].strip()}`, the other with `{line_b[:80].strip()}`"), state
            if None in pixels:
                return (None, scene, "a trace has no pixels: run both with --layers state,pixels"), state
            if state is None and [w for w in a if w != pixels[0]] != [w for w in b if w != pixels[1]]:
                state = int(a[1])
            if pixels[0] != pixels[1]:
                return (int(a[1]), scene, ""), state
    return (None, scene, ""), state


def play(engine, options, case, folder, extra):
    """One run; returns its trace"""
    name, code, output = scenarios.run_one(Path(engine).resolve(), Path(options.games).resolve(), folder.resolve(),
                                           case, PIXELS + extra)
    trace = folder.resolve() / name / "trace.txt"
    if not trace.exists():
        raise SystemExit(f"{engine}: {name}: exit code {code}, no trace. {output}")
    return trace


def examine(options, case, traces=None):
    """Compares one walk, writes the picture and the text. Returns what `set` groups by and the text."""
    name = case["name"]
    out = Path(options.out)
    work = out / "work"
    engines = (("a", options.a), ("b", options.b))
    if traces is None:
        traces = [play(engine, options, case, work / key, []) for key, engine in engines]
    (frame, scene, note), state = first_pixel_difference(*traces)
    state_text = f"; the state differs from frame {state} on" if state else ""
    if frame is None:
        if not note:
            return None, f"{name}: no difference{state_text}"
        return (scene, "traces of other length or an error"), f"{name}: {note}{state_text}"
    dumps = [n for n in (frame - 1, frame) if n >= 1]
    extra = [word for n in dumps for word in ("--dump-frame", str(n))]
    traces = [play(engine, options, case, work / key, extra) for key, engine in engines]
    pairs = []
    for n in dumps:
        files = [Path(f"{trace}.{n}.ppm") for trace in traces]
        if not all(f.exists() for f in files):
            return (scene, "no dump"), f"{name}: frame {frame} differs but was not dumped"
        pairs.append(tuple(map(read_ppm, files)))
    a, b = pairs[-1]
    if (a.width, a.height) != (b.width, b.height):
        return (scene, "other screen size"), f"{name}: frame {frame}: {a.width}x{a.height} and {b.width}x{b.height}"
    found = difference(a, b)
    if not found:
        return (scene, "dump is equal"), f"{name}: frame {frame}: the hashes differ, the dumped frames do not"
    rect, count, largest, (px, py, p, q) = found
    before = ""
    if len(pairs) == 2 and difference(*pairs[0]):
        before = ", the frame before differs too"
    out.mkdir(parents=True, exist_ok=True)
    write_png(out / f"{name}.png", compose(pairs, rect))
    x, y, w, h = rect
    text = (f"{name}: frame {frame}, scene {scene}: {count} pixels differ in the rectangle x={x} y={y} {w}x{h} of "
            f"{a.width}x{a.height}; largest difference of a colour {largest}; pixel {px},{py} is {p} in the original "
            f"and {q} in the other{before}{state_text}; {out / f'{name}.png'}")
    (out / f"{name}.txt").write_text(text + "\n")
    return (scene, kind_of(rect, largest, a.width, a.height)), text


def kind_of(rect, largest, width, height):
    """What `set` puts together: how large the rectangle is, where it is and how much the colours differ"""
    x, y, w, h = rect
    column = ("left", "middle", "right")[min(2, (2 * x + w) * 3 // (2 * width))]
    row = ("top", "centre", "bottom")[min(2, (2 * y + h) * 3 // (2 * height))]
    if w * h * 10 >= width * height * 8:
        kind = "whole screen"
    elif w * 10 >= width * 8:
        kind = f"band over the width, {row}"
    elif w <= 16 and h <= 16:
        kind = f"up to 16x16, {row} {column}"
    elif w <= 64 and h <= 64:
        kind = f"up to 64x64, {row} {column}"
    else:
        kind = f"large part, {row} {column}"
    return kind + (", colours off by at most 3" if largest <= 3 else "")


def walks(options):
    if options.data:
        return scenarios.scenarios(options.data, "maps")
    return random_maps.read_cases(options.games)


def one(options):
    cases = [c for c in walks(options) if c["name"] == options.walk]
    if not cases:
        raise SystemExit(f"no walk {options.walk} in this set")
    key, text = examine(options, cases[0])
    print(text)
    return 1 if key else 0


def whole_set(options):
    cases = {c["name"]: c for c in walks(options)}
    a, b = Path(options.run_a), Path(options.run_b)
    names = sorted(p.parent.name for p in a.glob("*/trace.txt") if (b / p.parent.name / "trace.txt").exists() and p.parent.name in cases)
    if not names:
        raise SystemExit("no walk of this set has a trace in both folders")
    different = []
    for name in names:
        traces = [a / name / "trace.txt", b / name / "trace.txt"]
        (frame, _, note), _ = first_pixel_difference(*traces)
        if frame is not None or note:
            different.append((name, traces))
    print(f"{len(names)} walks in both folders, {len(different)} with other pixels or traces")
    groups = collections.defaultdict(list)
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        # A walk whose traces only differ in length is not played again
        jobs = {pool.submit(examine, options, cases[name], traces): name for name, traces in different[:options.limit]}
        for job in concurrent.futures.as_completed(jobs):
            key, text = job.result()
            groups[key or ("-", "equal when played again")].append(text)
    for key, texts in sorted(groups.items(), key=lambda item: (-len(item[1]), item[0])):
        print(f"\n{len(texts)} x scene {key[0]}: {key[1]}")
        for text in sorted(texts)[:options.show]:
            print("  " + text)
    if len(different) > options.limit:
        print(f"\n{len(different) - options.limit} more walks differ and were not examined (--limit)")
    return 1 if different else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for command in ("one", "set"):
        sub = commands.add_parser(command)
        if command == "one":
            sub.add_argument("walk")
        else:
            sub.add_argument("run_a")
            sub.add_argument("run_b")
            sub.add_argument("--jobs", type=int, default=os.cpu_count())
            sub.add_argument("--limit", type=int, default=100, help="examine at most so many walks")
            sub.add_argument("--show", type=int, default=3, help="walks listed for each group")
        sub.add_argument("--a", required=True, help="the original")
        sub.add_argument("--b", required=True)
        sub.add_argument("--games", required=True)
        sub.add_argument("--data", help="XML of the test games: the set maps")
        sub.add_argument("--out", required=True)
    options = parser.parse_args()
    code = one(options) if options.command == "one" else whole_set(options)
    shutil.rmtree(Path(options.out) / "work", ignore_errors=True)
    return code


if __name__ == "__main__":
    sys.exit(main())
