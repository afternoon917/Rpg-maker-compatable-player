#!/usr/bin/env python3
"""Writes menu_walks.json: walks through menus, shops and name inputs in the games of EasyRPG's TestGame.

A walk starts next to an event that opens one of these or gives something to open it with, activates
it and then goes through the menu. walker.py chooses the buttons while it plays the walk with the
original, so this is run again only when the walks change:

  menu_walks.py --data XML_DIR --games TESTGAME_DIR --engine HEADLESS [--jobs N] [--only TEXT]

scenarios.py plays the walks, as the set "menus".
"""

import argparse
import concurrent.futures
import json
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

import scenarios
import walker
from random_maps import Random

OUT = Path(__file__).resolve().with_name("menu_walks.json")
# Commands of an event, and what a walk does after it
KINDS = {
    10720: "shop", 10730: "inn", 10740: "name", 11910: "save", 11950: "menu", 12420: "gameover", 12510: "title",
    10320: "gift", 10440: "gift", 10330: "gift", 10450: "gift", 11810: "gift", 11830: "gift", 11960: "menu",
}
ORDER = ["shop", "inn", "name", "save", "menu", "gameover", "title", "gift"]
# So many events of one kind in one game, spread over all of them
LIMITS = {"shop": 14, "inn": 8, "name": 8, "save": 6, "menu": 6, "gameover": 2, "title": 2, "gift": 16}
# Keyboard pages of other languages: the names of one game are typed once with every encoding
ENCODINGS = ["932", "949", "936", "950", "1251"]
TOWARD = ((0, 1, "UP"), (1, 0, "LEFT"), (-1, 0, "RIGHT"), (0, -1, "DOWN"))


def events_of(folder):
    """(kind, map, event, start x, start y, button that turns to it) of one game"""
    result = []
    for path in sorted(folder.glob("Map*.emu")):
        if not path.stem[3:].isdigit():
            continue
        root = ET.parse(path).getroot()
        width = int(root.findtext(".//width", "20"))
        height = int(root.findtext(".//height", "15"))
        taken = {(int(e.findtext("x")), int(e.findtext("y"))) for e in root.iter("Event")}
        for event in root.iter("Event"):
            found = set()
            for page in event.iter("EventPage"):
                if page.findtext("trigger") != "0":
                    continue
                for command in page.iter("EventCommand"):
                    kind = KINDS.get(int(command.findtext("code")))
                    if kind:
                        found.add(kind)
            if not found:
                continue
            x, y = int(event.findtext("x")), int(event.findtext("y"))
            for dx, dy, button in TOWARD:
                spot = (x + dx, y + dy)
                if 0 <= spot[0] < width and 0 <= spot[1] < height and spot not in taken:
                    result.append((min(found, key=ORDER.index), int(path.stem[3:]), int(event.get("id")), *spot, button))
                    break
    return result


def specs(data):
    result = []
    for game in scenarios.GAMES:
        events = events_of(Path(data) / game)
        for kind, limit in LIMITS.items():
            chosen = [e for e in events if e[0] == kind]
            if len(chosen) > limit:
                chosen = [chosen[i * (len(chosen) - 1) // (limit - 1)] for i in range(limit)]
            for event in chosen:
                result.append((f"{game}-menu{event[1]:04}-{event[2]}", game, "1252", event))
        names = [e for e in events if e[0] == "name"]
        for i, encoding in enumerate(ENCODINGS if names else []):
            event = names[i % len(names)]
            result.append((f"{game}-name{event[1]:04}-{event[2]}-{encoding}", game, encoding, event))
    return result


def again(play):
    """The party still faces the event"""
    if play.back_to_map():
        play.press("DECISION", gap=8)
        play.follow_up()


def menus(play):
    """Everything that the party has is looked at"""
    for _ in range(2):
        play.use_item()
    play.use_skill()
    play.equip()
    play.status()
    play.order()
    play.rows()


def to_title_and_back(play):
    play.save()
    play.back_to_map()
    play.end_game()
    play.follow_up()  # the title screen, Continue
    play.use_item()


def plan(play, kind):
    rng = play.rng
    if kind in ("shop", "inn"):
        again(play)
        play.use_item()
        again(play)
        if rng.percent(40):
            play.equip()
            play.save()
    elif kind == "name":
        play.status()
        again(play)
        play.status()
        play.save()
    elif kind == "gift":
        menus(play)
        again(play)
        menus(play)
        to_title_and_back(play)
    elif kind in ("save", "menu"):
        again(play)
        menus(play)
        to_title_and_back(play)
        again(play)
    else:  # gameover, title
        play.follow_up()
        again(play)


def make(spec, data, games, engine):
    name, game, encoding, (kind, map_id, _, x, y, toward) = spec
    rng = Random("test game menus", name)
    database = walker.Database(Path(data) / game / "RPG_RT.edb", ET.parse(Path(data) / game / "RPG_RT.edb").findtext(".//ldb_id") == "2003")
    args = ["--new-game", "--start-map-id", str(map_id), "--start-position", str(x), str(y), *scenarios.PLAIN]
    play = walker.Walker(engine, Path(games) / f"TestGame-{game}", args, encoding, "1", rng, database)
    stuck = None
    try:
        play.start_game()
        play.press(toward, hold=4, gap=8)
        again(play)
        plan(play, kind)
        if rng.percent(10):
            play.quit_game()
    except walker.Stuck as problem:
        stuck = f"{problem} {play.scene}@{play.gf}"
        play.cut(problem)
    finally:
        play.close()
    return {"name": name, "game": game, "encoding": encoding, "args": args, "lines": play.log()}, stuck


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--data", required=True)
    parser.add_argument("--games", required=True)
    parser.add_argument("--engine", required=True)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--only", default="", help="make only the walks with this text in their name, the others stay")
    options = parser.parse_args()
    data, games, engine = (Path(p).resolve() for p in (options.data, options.games, options.engine))
    wanted = [s for s in specs(data) if options.only in s[0]]
    old = {case["name"]: case for case in json.loads(OUT.read_text())} if options.only and OUT.exists() else {}
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        for case, stuck in pool.map(make, wanted, *([x] * len(wanted) for x in (data, games, engine))):
            old[case["name"]] = case
            if stuck:
                print(f"{case['name']}: {stuck} after {len(case['lines'])} lines")
    # One walk in a line, so that a change shows
    text = ",\n".join(json.dumps(old[name], separators=(",", ":")) for name in sorted(old))
    OUT.write_text(f"[\n{text}\n]\n")
    print(f"{len(old)} walks")
    return 0


if __name__ == "__main__":
    sys.exit(main())
