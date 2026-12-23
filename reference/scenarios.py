#!/usr/bin/env python3
"""Play scenarios for comparing an engine with the original one.

EasyRPG's TestGame has no recorded inputs, so this script writes them: for every
map a walk that starts next to an event and presses buttons in a fixed pseudo
random order, for every monster party a battle, and a few written by hand.

  scenarios.py list     --data XML_DIR
  scenarios.py run      --data XML_DIR --games TESTGAME_DIR --engine HEADLESS --out DIR [--only TEXT]
  scenarios.py compare  DIR_A DIR_B
  scenarios.py coverage --data XML_DIR --out DIR

XML_DIR holds one folder per game with the output of `lcf2xml --encoding 1252`.
Only the standard library is used and nothing depends on the clock or on hashing
order, so the same data always gives the same scenarios.
"""
import argparse
import collections
import concurrent.futures
import filecmp
import json
import os
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

GAMES = {
    # folder: starts with a language menu?
    "2000": True,
    "2003": False,
    "EasyRPG": True,
    "Maniac": False,
    "PowerMode2003": False,
}
FRAMES = 900
BATTLE_FRAMES = 2400
HEADER = "H EasyRPG Player Recording\nV 2 0.8.1\n"
DIRECTIONS = ["UP", "RIGHT", "DOWN", "LEFT"]


class Lcg:
    """Small generator with a fixed definition (Numerical Recipes constants)."""

    def __init__(self, seed):
        self.state = seed & 0xFFFFFFFF

    def below(self, n):
        self.state = (self.state * 1664525 + 1013904223) & 0xFFFFFFFF
        return (self.state >> 16) % n


def input_log(presses, last, language_menu):
    """presses: {frame: [button, ...]}. The run ends at the last line."""
    lines = [HEADER]
    if language_menu:
        # Confirms the first language; the frame counter restarts afterwards.
        lines.append("F 100,DECISION\n")
    for frame in sorted(presses):
        lines.append(f"F {frame},{','.join(presses[frame])}\n")
    lines.append(f"F {last}\n")
    return "".join(lines)


def walk(seed, last):
    rng = Lcg(seed)
    presses = {}
    frame = 40
    while frame < last - 40:
        action = rng.below(10)
        if action < 4:
            button, hold = DIRECTIONS[rng.below(4)], 6 + rng.below(40)
        elif action < 9:
            button, hold = "DECISION", 1
        else:
            button, hold = "CANCEL", 1
        for i in range(hold):
            presses.setdefault(frame + i, []).append(button)
        frame += hold + 4 + rng.below(12)
    return presses


def buttons_every(button, start, step, last):
    return {f: [button] for f in range(start, last - 10, step)}


def map_starts(path):
    """Positions next to events, spread over the map, at most three."""
    root = ET.parse(path).getroot()
    width = int(root.findtext(".//width", "20"))
    height = int(root.findtext(".//height", "15"))
    events = [(int(e.findtext("x")), int(e.findtext("y"))) for e in root.iter("Event")]
    taken = set(events)
    starts = []
    for x, y in events:
        for dx, dy in ((0, 1), (1, 0), (-1, 0), (0, -1)):
            spot = (x + dx, y + dy)
            if 0 <= spot[0] < width and 0 <= spot[1] < height and spot not in taken:
                starts.append(spot)
                break
    if not starts:
        return [(width // 2, height // 2)]
    if len(starts) <= 3:
        return starts
    return [starts[0], starts[len(starts) // 2], starts[-1]]


def scenarios(data):
    result = []

    def add(name, game, args, presses, last, menu=None):
        menu = GAMES[game] if menu is None else menu
        result.append({"name": name, "game": game, "args": args, "log": input_log(presses, last, menu)})

    for game in GAMES:
        folder = Path(data) / game
        for path in sorted(folder.glob("Map*.emu")):
            number = re.fullmatch(r"Map(\d+)", path.stem)
            if not number:
                continue  # Map-0001: only reachable by its file name
            map_id = int(number.group(1))
            for i, (x, y) in enumerate(map_starts(path)):
                add(
                    f"{game}-map{map_id:04}-{i}", game,
                    ["--new-game", "--start-map-id", str(map_id), "--start-position", str(x), str(y)],
                    walk(map_id * 10 + i, FRAMES), FRAMES,
                )
        database = ET.parse(folder / "RPG_RT.edb").getroot()
        for troop in database.iter("Troop"):
            if troop.find("members") is None or not len(troop.find("members")):
                continue
            troop_id = int(troop.get("id"))
            add(
                f"{game}-troop{troop_id:04}", game, ["--battle-test", str(troop_id)],
                buttons_every("DECISION", 30, 25, BATTLE_FRAMES), BATTLE_FRAMES, menu=False,
            )

    # Menu -> Save -> first slot. The other games switch the menu off at the start.
    presses = {60: ["CANCEL"], 120: ["DOWN"], 140: ["DOWN"], 160: ["DOWN"], 220: ["DECISION"], 300: ["DECISION"]}
    add("2000-save", "2000", ["--new-game"], presses, 420)
    for game in GAMES:
        add(f"{game}-title", game, [], buttons_every("DECISION", 100, 60, 400), 400, menu=False)
        add(f"{game}-idle", game, ["--new-game"], {}, 300)
    return result


def run_one(engine, games, out, scenario, extra):
    folder = Path(out) / scenario["name"]
    shutil.rmtree(folder, ignore_errors=True)
    save = folder / "save"
    save.mkdir(parents=True)
    log = folder / "input.log"
    log.write_text(scenario["log"])
    command = [
        str(engine), "play", "--trace", str(folder / "trace.txt"), "--coverage", str(folder / "coverage.txt"),
        "--log", str(folder / "engine.log"), "--max-frames", "6000", *extra,
        "--project-path", str(Path(games) / f"TestGame-{scenario['game']}"), "--save-path", str(save),
        "--encoding", "1252", "--seed", "1", *scenario["args"], "--replay-input", str(log),
    ]
    try:
        done = subprocess.run(command, capture_output=True, timeout=300, cwd=folder)
        return scenario["name"], done.returncode, (done.stdout + done.stderr)[-300:].decode(errors="replace")
    except subprocess.TimeoutExpired:
        return scenario["name"], "timeout", ""


def run(options):
    chosen = [s for s in scenarios(options.data) if options.only in s["name"]]
    codes = collections.Counter()
    problems = {}
    paths = [Path(p).resolve() for p in (options.engine, options.games, options.out)]
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        jobs = [pool.submit(run_one, *paths, s, options.extra) for s in chosen]
        for job in concurrent.futures.as_completed(jobs):
            name, code, output = job.result()
            codes[code] += 1
            if code != 0 or output:
                problems[name] = [code, output]
    if not chosen:
        print("no scenario matches")
        return 2
    print(f"{len(chosen)} scenarios, exit codes {dict(codes)}")
    for name in sorted(problems):
        print(" ", name, *problems[name])
    (Path(options.out) / "problems.json").write_text(json.dumps(problems, indent=1, sort_keys=True))


def compared_files(folder):
    """Everything a run wrote, except the engine log (its first line has a build date)."""
    return {
        str(p.relative_to(folder)) for p in Path(folder).rglob("*")
        if p.is_file() and p.name not in ("engine.log", "problems.json")
    }


def compare(options):
    a, b = options.a, options.b
    files_a, files_b = compared_files(a), compared_files(b)
    for folder, files in ((a, files_a), (b, files_b)):
        if not any(f.endswith("trace.txt") for f in files):
            print(f"no traces in {folder}: nothing was compared")
            return 2
    different = sorted(
        (files_a ^ files_b)
        | {f for f in files_a & files_b if not filecmp.cmp(os.path.join(a, f), os.path.join(b, f), shallow=False)}
    )
    saves = sum(1 for f in files_a if f.endswith(".lsd"))
    print(f"{len(files_a | files_b)} files ({saves} saved games), {len(different)} different")
    for name in different[:20]:
        print(" ", name)
        if name.endswith("trace.txt") and name in files_a and name in files_b:
            with open(os.path.join(a, name)) as fa, open(os.path.join(b, name)) as fb:
                for line_a, line_b in zip(fa, fb):
                    if line_a != line_b:
                        parts = [x.split("=")[0] for x, y in zip(line_a.split(), line_b.split()) if x != y]
                        print("    first at", " ".join(line_a.split()[:2]), "in", ", ".join(parts))
                        break
    return 1 if different else 0


def coverage(options):
    used = collections.Counter()
    for path in Path(options.data).rglob("*.e??"):
        for code in re.findall(r"<EventCommand>\s*<code>(\d+)</code>", path.read_text(encoding="utf-8")):
            used[int(code)] += 1
    ran = collections.Counter()
    for path in Path(options.out).rglob("coverage.txt"):
        for line in path.read_text().splitlines():
            code, count = line.split()
            ran[int(code)] += int(count)
    missing = sorted(set(used) - set(ran))
    print(f"{len(used)} command kinds in the data, {len(set(used) & set(ran))} executed")
    print("not executed (uses):", ", ".join(f"{c} ({used[c]})" for c in missing) or "none")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("list", "run", "coverage"):
        sub = commands.add_parser(name)
        sub.add_argument("--data", required=True)
        if name != "list":
            sub.add_argument("--out", required=True)
        if name == "run":
            sub.add_argument("--games", required=True)
            sub.add_argument("--engine", required=True)
            sub.add_argument("--only", default="")
            sub.add_argument("--jobs", type=int, default=os.cpu_count())
            sub.add_argument("extra", nargs="*", help="more driver options, after --")
    sub = commands.add_parser("compare")
    sub.add_argument("a")
    sub.add_argument("b")
    options = parser.parse_args()
    if options.command == "list":
        for s in scenarios(options.data):
            print(s["name"], *s["args"])
        return 0
    return {"run": run, "compare": compare, "coverage": coverage}[options.command](options)


if __name__ == "__main__":
    sys.exit(main())
