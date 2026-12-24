#!/usr/bin/env python3
"""Play scenarios for comparing an engine with the original one.

EasyRPG's TestGame has no recorded inputs, so this script writes them. The sets:

  all           for every map a walk that starts next to an event and presses buttons
                in a fixed pseudo random order, for every monster party a battle, and
                a few written by hand
  maps          walks that stay on the map: no menu, shop, battle, name input or title
                screen. All patches are off, so the games run like plain RPG Maker games,
                and the first language is chosen without its menu
  menus         walks through menus, shops, name inputs, saved games and the title screen
                (menu_walks.py writes their buttons into menu_walks.json), and the walks of
                "maps" that end where one of these opens, without this end

  scenarios.py list     --data XML_DIR [--set NAME]
  scenarios.py run      --data XML_DIR [--set NAME] --games TESTGAME_DIR --engine HEADLESS --out DIR
                        [--only TEXT] [--part 1/3] [--jobs N]
  scenarios.py compare  DIR_A DIR_B [--common] [--show N]
  scenarios.py coverage --data XML_DIR --out DIR
  scenarios.py scenes   DIR
  scenarios.py trim     --data XML_DIR --set NAME --out DIR

XML_DIR holds one folder per game with the output of `lcf2xml --encoding 1252`.
Only the standard library is used and nothing depends on the clock or on hashing
order, so the same data always gives the same scenarios.

Checking another engine: run a set once with the original and once with the other engine
into two folders, then `compare` them. It says for every trace at which frame it differs
for the first time and in which part of the state. The driver writes the state of every
frame (its default, --layers state --state-every 1). --part and --only run some of the
walks, `compare --common` then leaves out what only one folder has.

The buttons are chosen without knowing what an event does, so some walks run into a
menu or a battle. scenario_ends.json says for these at which frame they have to end
and why. When the walks change, it has to be made again: remove the entry of the set from
it, run the set with the original and call `trim` with the folder of the run. A walk that
stops with an error message of the engine (exit code 1) stays: the message is part of
what is compared. SLOW_WALKS below holds ends that were chosen by hand.
"""
import argparse
import collections
import concurrent.futures
import filecmp
import itertools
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
# What the parts of a line in a trace stand for: top level chunks of a saved game
PARTS = {
    "65": "system, switches, variables", "66": "screen", "67": "pictures", "68": "party position", "69": "boat", "6a": "ship",
    "6b": "airship", "6c": "actors", "6d": "party, items, timers", "6e": "teleport goals", "6f": "map and its events", "70": "panorama",
    "71": "running event", "72": "running common events", "c8": "windows of EasyRPG", "rng": "random numbers", "gf": "frame counter",
}
HEADER = "H EasyRPG Player Recording\nV 2 0.8.1\n"
DIRECTIONS = ["UP", "RIGHT", "DOWN", "LEFT"]
SETS = ["all", "maps", "menus"]
ENDS = Path(__file__).resolve().with_name("scenario_ends.json")
MENU_WALKS = Path(__file__).resolve().with_name("menu_walks.json")
# Scenes that an engine with menus runs. In the set "menus" only other scenes end a walk.
MENU_SCENES = ("Menu", "Item", "Skill", "Equip", "Status", "Order", "ActorTarget", "Teleport", "Save", "Load", "End", "Shop", "Name",
               "Gameover")
# Scenes before the map appears. Every other scene ends a walk on the map.
BEFORE_MAP = ("Logo", "Title", "Language")
WALK_FRAMES = 600
LONG_WALK_FRAMES = 1800
SPARE_FRAMES = 1000  # so many frames more than its frame counter says may a walk on the map take
# Walks of the set "maps" that end early because the original needs too long for a frame
SLOW_WALKS = {
    "2003-walk0021-1": 233,  # a second for a frame: picture 50001 is shown, so the engine makes 50001 pictures
    # 40 ms for a frame: many events without a wait, each runs until the limit of commands is reached
    "2000-walk0068-1": 150, "2000-walk0069-0": 150, "2000-walk0069-1": 150, "2000-walk0069-long": 200,
}
KEY_INPUT = re.compile(r"<code>11610</code>")
PLAIN = ["--no-patch", "--no-patch-easyrpg", "--language", "none"]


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


def field_starts(path, limit):
    """Positions next to events with the button that turns the party to the event, and the number of events."""
    root = ET.parse(path).getroot()
    width = int(root.findtext(".//width", "20"))
    height = int(root.findtext(".//height", "15"))
    events = [(int(e.findtext("x")), int(e.findtext("y"))) for e in root.iter("Event")]
    taken = set(events)
    starts = []
    for x, y in events:
        for dx, dy, button in ((0, 1, "UP"), (1, 0, "LEFT"), (-1, 0, "RIGHT"), (0, -1, "DOWN")):
            spot = (x + dx, y + dy)
            if 0 <= spot[0] < width and 0 <= spot[1] < height and spot not in taken:
                starts.append((*spot, button))
                break
    if not starts:
        starts = [(width // 2, height // 2, "UP")]
    if len(starts) > limit:
        starts = [starts[i * (len(starts) - 1) // (limit - 1)] for i in range(limit)]
    return starts, len(events)


def field_walk(seed, last, toward, direction_share, extra):
    """Buttons for a walk on the map. direction_share: how many of ten actions are steps.
    extra: more buttons, each hit of them replaces a DECISION."""
    rng = Lcg(seed)
    presses = {5: ["DECISION"]}  # ends the logo, the frame counter restarts with the game
    for frame in range(20, 26):
        presses[frame] = [toward]
    presses[32] = ["DECISION"]
    frame = 40
    while frame < last - 10:
        if rng.below(10) < direction_share:
            button, hold = DIRECTIONS[rng.below(4)], 3 + rng.below(60)
        elif extra and rng.below(4) == 0:
            button, hold = extra[rng.below(len(extra))], 1 + rng.below(6)
        else:
            button, hold = "DECISION", 1
        for i in range(hold):
            if frame + i < last:
                presses.setdefault(frame + i, []).append(button)
        frame += hold + 3 + rng.below(12)
    return presses


def known_ends(name):
    return json.loads(ENDS.read_text()).get(name, {}) if ENDS.exists() else {}


def map_walks(data, ends):
    result = []
    for game in GAMES:
        folder = Path(data) / game
        game_uses_keys = KEY_INPUT.search((folder / "RPG_RT.edb").read_text(encoding="utf-8"))
        for path in sorted(folder.glob("Map*.emu")):
            number = re.fullmatch(r"Map(\d+)", path.stem)
            if not number:
                continue
            map_id = int(number.group(1))
            starts, events = field_starts(path, 3)
            keys = []
            if game_uses_keys or KEY_INPUT.search(path.read_text(encoding="utf-8")):
                keys = ["SHIFT", *(f"N{i}" for i in range(10)), "PLUS", "MINUS", "MULTIPLY", "DIVIDE", "PERIOD"]
            for i, (x, y, toward) in enumerate(starts):
                walks = [(f"{game}-walk{map_id:04}-{i}", WALK_FRAMES, 3 + i % 2 * 4)]
                if i == 0 and events >= 5:
                    walks.append((f"{game}-walk{map_id:04}-long", LONG_WALK_FRAMES, 5))
                for scenario, last, direction_share in walks:
                    extra = list(keys)
                    if i == 1 and game != "2000":
                        extra.append("CANCEL")  # these games switch the menu off at the start
                    end = min(ends.get(scenario, {"last": last})["last"], SLOW_WALKS.get(scenario, last))
                    if end == 0:
                        continue
                    presses = field_walk(map_id * 100 + i * 10 + (last > WALK_FRAMES), last, toward, direction_share, extra)
                    result.append({
                        "name": scenario, "game": game,
                        "args": ["--new-game", "--start-map-id", str(map_id), "--start-position", str(x), str(y), *PLAIN],
                        "log": input_log({f: b for f, b in presses.items() if f < end}, end, False),
                    })
    return result


def menu_walks(data):
    result = []
    for case in json.loads(MENU_WALKS.read_text()):
        lines = "".join(f"F {frame},{','.join(buttons)}\n" if buttons else f"F {frame}\n" for frame, buttons in case["lines"])
        result.append({"name": case["name"], "game": case["game"], "encoding": case["encoding"],
                       "args": [*case["args"], "--max-frames", "40000"], "log": HEADER + lines})
    # The walks on the map that stop where a menu, shop, name input or game over opens go on here
    maps = known_ends("maps")
    longer = {name for name, end in maps.items() if end["before"] in MENU_SCENES}
    ends = {**{name: end for name, end in maps.items() if name not in longer}, **known_ends("menus")}
    for scenario in map_walks(data, ends):
        if scenario["name"] in longer:
            result.append({**scenario, "name": scenario["name"] + "-on"})
    return result


def scenarios(data, name="all"):
    if name == "maps":
        return map_walks(data, known_ends("maps"))
    if name == "menus":
        return menu_walks(data)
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
    encoding = scenario.get("encoding", "1252")
    command = [
        str(engine), "play", "--trace", str(folder / "trace.txt"), "--coverage", str(folder / "coverage.txt"),
        "--log", scenario.get("engine_log", str(folder / "engine.log")), "--max-frames", "6000", *extra,
        "--project-path", str(Path(games) / scenario.get("folder", f"TestGame-{scenario['game']}")),
        "--save-path", str(save), *(["--encoding", encoding] if encoding else []),
        "--seed", scenario.get("seed", "1"), *scenario["args"], "--replay-input", str(log),
    ]
    try:
        done = subprocess.run(command, capture_output=True, timeout=scenario.get("timeout", 300), cwd=folder)
        return scenario["name"], done.returncode, (done.stdout + done.stderr)[-300:].decode(errors="replace")
    except subprocess.TimeoutExpired:
        return scenario["name"], "timeout", ""


def part_of(text):
    """"2/3": the second of three parts"""
    number, parts = map(int, text.split("/"))
    if not 1 <= number <= parts:
        raise argparse.ArgumentTypeError("the parts are numbered from 1")
    return number - 1, parts


def run(options):
    return run_all(scenarios(options.data, options.set), options)


def run_all(all_scenarios, options):
    number, parts = options.part
    chosen = [s for s in all_scenarios if options.only in s["name"]][number::parts]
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
    if options.common:
        # For runs of a part of a set
        in_a, in_b = ({f.split(os.sep)[0] for f in files} for files in (files_a, files_b))
        files_a, files_b = ({f for f in files if f.split(os.sep)[0] in in_a & in_b} for files in (files_a, files_b))
        print(f"{len(in_a & in_b)} scenarios in both folders, {len(in_a - in_b)} only in the first, "
              f"{len(in_b - in_a)} only in the second")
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
    first_parts = collections.Counter()
    for i, name in enumerate(different):
        found = None
        if name.endswith("trace.txt") and name in files_a and name in files_b:
            found = first_difference(os.path.join(a, name), os.path.join(b, name))
            first_parts[found[1]] += 1
        if i < options.show:
            print(" ", name, "" if name in files_a & files_b else f"only in {a if name in files_a else b}")
            if found:
                print("    first at", found[0], "in", found[1])
    if first_parts:
        print("traces by the parts that differ first:")
        for parts, count in first_parts.most_common(options.show):
            print(f"  {count:5} {parts}")
    return 1 if different else 0


def first_difference(path_a, path_b):
    """The first frame that is not the same, and the parts of its line"""
    with open(path_a, errors="replace") as fa, open(path_b, errors="replace") as fb:
        for line_a, line_b in itertools.zip_longest(fa, fb):
            if line_a == line_b:
                continue
            if line_a is None or line_b is None:
                return " ".join((line_a or line_b).split()[:2]), f"length, the {'first' if line_a is None else 'second'} trace has ended before"
            a, b = line_a.split(), line_b.split()
            frame = " ".join(a[:2])
            if a[:2] != b[:2]:
                return frame, "kind of line"  # one engine ends or reports an error
            a, b = (dict(x.partition("=")[::2] for x in words[2:]) for words in (a, b))
            different = [k for k in [*a, *(k for k in b if k not in a)] if a.get(k) != b.get(k)]
            return frame, ", ".join(f"{k} ({PARTS[k]})" if k in PARTS and len(different) < 6 else k for k in different)
    return "the end", "nothing"


def trace_scenes(path):
    """The scenes of a trace in their order: (name, frames, first frame counter, last frame counter).
    An error message is a scene with the name ERROR."""
    result = []
    for line in path.read_text(errors="replace").splitlines():
        if line.startswith("ERROR"):
            result.append(["ERROR " + line[6:], 0, -1, -1])
            continue
        scene = re.search(r" scene=(\S+)", line)
        if not scene:
            continue
        counter = re.search(r" gf=(\d+)", line)
        counter = int(counter.group(1)) if counter else -1
        if not result or result[-1][0] != scene.group(1):
            result.append([scene.group(1), 0, counter, counter])
        result[-1][1] += 1
        result[-1][3] = counter
    return result


def scenes(options):
    """How long the scenarios of a run stay in which scene."""
    frames = collections.Counter()
    other = []
    folders = [p for p in sorted(Path(options.a).iterdir()) if (p / "trace.txt").exists()]
    for folder in folders:
        found = trace_scenes(folder / "trace.txt")
        for name, count, *_ in found:
            frames[name.split()[0]] += count
        # The engine ends a run without a scene
        names = [name for name, *_ in found if name not in (*BEFORE_MAP, "Map", "Null")]
        if not re.search(r"^(END|ERROR)", (folder / "trace.txt").read_text(errors="replace"), re.M):
            names.append("(does not end)")
        if names or not any(name == "Map" for name, *_ in found):
            other.append((folder.name, names[:3]))
    print(f"{len(folders)} scenarios, {sum(frames.values())} frames:", ", ".join(f"{k} {v}" for k, v in frames.most_common()))
    print(f"{len(other)} scenarios with other scenes than the map")
    for name, names in other[:20]:
        print(" ", name, *names)


def trim(options):
    return trim_all(scenarios(options.data, options.set), options.set, options)


def trim_all(all_scenarios, set_name, options):
    """Writes the frames where walks have to end before another scene or a crash. Ends from earlier calls stay."""
    ends = json.loads(ENDS.read_text()) if ENDS.exists() else {}
    known = ends.setdefault(set_name, {})
    found = {}
    for scenario in all_scenarios:
        if set_name == "menus" and not scenario["name"].endswith("-on"):
            continue  # walker.py ends these itself
        path = Path(options.out) / scenario["name"] / "trace.txt"
        planned = int(scenario["log"].split()[-1].split(",")[0])
        allowed = MENU_SCENES if set_name == "menus" else ()
        end = field_end(path, planned, options.why, allowed) if path.exists() else None
        if end:
            found[scenario["name"]] = end
    known.update(found)
    ENDS.write_text(json.dumps(ends, indent=1, sort_keys=True) + "\n")
    print(f"{len(found)} new ends, {len(known)} walks of the set end early,", sum(1 for e in known.values() if e["last"] == 0), "of them are left out")
    return 0


def field_end(path, planned, why, allowed=()):
    """Where a walk has to end so that no other scene appears and the engine does not crash. None: where it ends now.
    allowed: scenes beside the map that may appear.
    planned: the frame counter where it ends now. The counter stands still during transitions, and events can start
    one after the other for ever. Such a walk only costs time."""
    last = frames = 0
    for line in path.read_text(errors="replace").splitlines():
        if line.startswith(("END", "ERROR")):
            return None
        scene = re.search(r" scene=(\S+)(?:.* gf=(\d+))?", line)
        if not scene:
            continue
        if scene.group(1) == "Map":
            frames += 1
            last = max(last, int(scene.group(2) or 0))
            if frames > planned + SPARE_FRAMES:
                return {"last": last, "before": "one transition after the other"}
        elif scene.group(1) not in (*BEFORE_MAP, "Null", *allowed):
            why = scene.group(1)
            break
    # The last lines are missing in the file when the program is stopped
    return {"last": last - 3 if last >= 60 else 0, "before": why}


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


def run_options(parser):
    parser.add_argument("--only", default="", help="run only the scenarios with this text in their name")
    parser.add_argument("--part", type=part_of, default=(0, 1), help="2/3 runs the second of three parts")
    parser.add_argument("--jobs", type=int, default=os.cpu_count())
    parser.add_argument("extra", nargs="*", help="more driver options, after --")


def trim_options(parser):
    parser.add_argument("--why", default="the original crashes or does not go on", help="reason for walks whose trace has no end")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("list", "run", "coverage", "trim"):
        sub = commands.add_parser(name)
        sub.add_argument("--data", required=True)
        if name == "trim":
            trim_options(sub)
        if name != "coverage":
            sub.add_argument("--set", choices=SETS, default="all")
        if name != "list":
            sub.add_argument("--out", required=True)
        if name == "run":
            sub.add_argument("--games", required=True)
            sub.add_argument("--engine", required=True)
            run_options(sub)
    sub = commands.add_parser("compare")
    sub.add_argument("a")
    sub.add_argument("b")
    sub.add_argument("--show", type=int, default=20, help="list so many differences")
    sub.add_argument("--common", action="store_true", help="compare only the scenarios that both folders have")
    commands.add_parser("scenes").add_argument("a", metavar="DIR")
    options = parser.parse_args()
    if options.command == "list":
        for s in scenarios(options.data, options.set):
            print(s["name"], *s["args"])
        return 0
    return {
        "run": run, "compare": compare, "coverage": coverage, "scenes": scenes, "trim": trim,
    }[options.command](options)


if __name__ == "__main__":
    sys.exit(main())
