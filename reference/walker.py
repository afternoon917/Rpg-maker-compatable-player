"""Chooses the buttons of a walk through menus by playing the game with the original.

A walk through menus cannot be written blind: the keys depend on the scene that is open and on
what the party has, and after a saved game is loaded the frame counter goes back, so the input log
has to name other frames. So the engine reads the log from a pipe here, one line at a time, and
`--follow` (reference/host) tells after every frame where the game is. What has been written to
the pipe is the input log of the walk, and replaying it gives the same frames again.

Used by menu_games.py (random games) and menu_walks.py (the test games). Linux only.
"""

import os
import select
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from collections import namedtuple
from pathlib import Path

import scenarios

# Menu commands of the database, and Quit, which the engine adds
ITEM, SKILL, EQUIP, SAVE, STATUS, ROW, ORDER, WAIT, QUIT = range(1, 10)
SLOTS = 15
MENU_SCENES = ("Menu", "Item", "Skill", "Equip", "Status", "Order", "ActorTarget", "Teleport", "Save", "Load", "End", "Shop")

# Scenes of the keyboard (window_keyboard.cpp). One row per line: o a key, . empty, S space, P the next page, D done
_FULL = ["oooooooooo"] * 8
KEYBOARDS = {
    "kana": _FULL + ["ooooooP.D."],
    "hangul1": _FULL + ["ooooS.P.D."],
    "hangul2": _FULL + ["ooooS.P.D."],
    "chinese": _FULL + ["ooooo.P.D."],
    "trad": _FULL + ["ooooooP.D."],
    "cyrillic": ["oooooooooo"] * 6 + ["ooo..ooo..", "oooooooooo", "o.....P.D."],
    "letter": ["oooooooooo"] * 5 + ["o....o....", "oooooooooo", "S.........", "......P.D."],
    "symbol": ["oooooooooo"] * 5 + ["o....o....", "..........", "..........", "......P.D."],
}
PAGES = {
    "932": ["kana", "kana"], "949": ["hangul1", "hangul2"], "936": ["chinese", "chinese"], "950": ["trad", "trad"],
    "1251": ["cyrillic"],
}


def keyboard_pages(encoding):
    return PAGES.get(encoding, []) + ["letter", "symbol"]


class Stuck(Exception):
    """The engine does not reach the frame that was asked for, or has ended"""


class Battle(Stuck):
    """A battle has started: the walk ends before it"""


Actor = namedtuple("Actor", "id hp sp level skills equipment states")


class Database:
    """What the walker needs to know about a game, from the XML of lcf2xml"""

    def __init__(self, path, is_2k3):
        root = ET.parse(path).getroot()
        self.is_2k3 = is_2k3

        def table(tag):
            return {int(e.get("id")): e for e in root.iter(tag) if e.get("id")}

        self.items = table("Item")
        self.skills = table("Skill")
        self.actors = table("Actor")
        system = root.find(".//System")
        commands = [int(x) for x in (system.findtext("menu_commands") or "").split()]
        battle_type = int(root.findtext(".//BattleCommands/battle_type", "0"))
        if is_2k3:
            self.commands = [c for c in commands if ITEM <= c <= WAIT]
            if battle_type < 0:
                self.commands = [c for c in self.commands if c not in (ROW, WAIT)]
        else:
            self.commands = [ITEM, SKILL, EQUIP, SAVE]
        self.commands.append(QUIT)

    def number(self, table, key, field):
        entry = getattr(self, table).get(key)
        return int(entry.findtext(field, "0") or 0) if entry is not None else 0


class Walker:
    """One run of the engine that waits for its buttons"""

    def __init__(self, engine, game, args, encoding, seed, rng, database):
        self.rng, self.db, self.encoding = rng, database, encoding
        self.folder = Path(tempfile.mkdtemp(prefix="walker-"))
        pipe = self.folder / "input.log"
        os.mkfifo(pipe)
        (self.folder / "save").mkdir()
        command = [
            str(engine), "play", "--follow", "--trace", os.devnull, "--log", str(self.folder / "engine.log"), "--state-every", "1000000000", "--max-frames", "40000",
            "--project-path", str(game), "--save-path", str(self.folder / "save"),
            *(["--encoding", encoding] if encoding else []), "--seed", seed, *args, "--replay-input", str(pipe),
        ]
        self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, cwd=self.folder, bufsize=0)
        self.buffer = b""
        self.lines = []  # of the input log: (frame, buttons)
        self.saved = {}  # slot: frame counter in the file
        self.frame = self.gf = 0
        self.scene = "-"
        self.map = self.x = self.y = self.gold = 0
        self.busy = False
        self.items, self.party = [], []
        self.map_gf = 0  # the frame counter when the map was last open
        self.keys = [None, 0, 0]  # page and cursor of the name input that is open
        self.frames = 0  # frames of the engine so far
        try:
            # Waits for the engine to open the other end, which it does at its start
            self.pipe = open(pipe, "w")
            self.pipe.write(scenarios.HEADER)
        except OSError:
            self.close()
            raise

    # ------------------------------------------------ the engine

    def complaint(self):
        """The end of the log of the engine, for a walk that got stuck"""
        try:
            return (self.folder / "engine.log").read_text(errors="replace")[-600:]
        except OSError:
            return ""

    def read_line(self):
        while b"\n" not in self.buffer:
            ready = select.select([self.process.stdout], [], [], 60)[0]
            data = os.read(self.process.stdout.fileno(), 65536) if ready else b""
            if not data:
                raise Stuck("the engine has ended or hangs")
            self.buffer += data
        line, self.buffer = self.buffer.split(b"\n", 1)
        return line.decode()

    def parse(self, line):
        words = line.split(" ")
        self.frames = int(words[0])
        self.scene, _, page = words[1].partition(":")
        self.gf = int(words[2])
        if self.scene != "Name":
            self.keys = [None, 0, 0]
        elif self.keys[0] is None:
            self.keys[0] = int(page)
        if self.scene == "Battle":
            raise Battle("a battle")
        if self.scene == "Map":
            self.map_gf = self.gf
        if len(words) < 4:
            return
        place, position = words[3].split(":")
        self.map = int(place)
        self.x, self.y = map(int, position.split(","))
        self.busy, self.gold = words[4] == "1", int(words[5])
        self.items = [tuple(map(int, e.split(":"))) for e in words[6][1:].split(",") if e]
        self.party = []
        for word in words[7:]:
            parts = word[1:].split("/")
            lists = [[int(v) for v in p.split(",") if v] for p in parts[4:7]]
            self.party.append(Actor(*(int(v) for v in parts[:4]), *lists))

    def write(self, frame, buttons=()):
        try:
            self.pipe.write(f"F {frame},{','.join(buttons)}\n" if buttons else f"F {frame}\n")
            self.pipe.flush()
        except OSError:
            raise Stuck("the engine has ended")
        self.lines.append((frame, list(buttons)))

    def line(self, frame, buttons=()):
        """Writes a line of the input log and runs until the engine has used it"""
        self.write(frame, buttons)
        for _ in range(3000):
            before = self.gf
            self.parse(self.read_line())
            if self.gf == frame:
                return
            if buttons and frame == before + 1 and self.gf not in (before, before + 1):
                return  # the frame of the press has set the counter anew
            if self.gf > frame:
                raise Stuck("the frame counter has passed the line")
        raise Stuck(f"frame {frame} does not come")

    def press_and_jump(self, target, *buttons):
        """For the buttons after which the frame counter is another one: load, new game, title.
        The line of the press and the one after it go in together."""
        scene = self.scene
        self.write(self.gf + 1, buttons or ("DECISION",))
        self.write(target)
        changed = False
        for _ in range(3000):
            self.parse(self.read_line())
            changed = changed or self.scene != scene
            if changed and self.gf == target:
                return
        raise Stuck(f"frame {target} does not come")

    def press(self, *buttons, hold=1, gap=5):
        for _ in range(hold):
            self.line(self.gf + 1, buttons)
        self.line(self.gf + gap)

    def wait(self, frames):
        self.line(self.gf + frames)

    def close(self):
        try:
            self.pipe.close()
        except (OSError, AttributeError, ValueError):
            pass
        try:
            self.process.wait(timeout=60)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        self.process.stdout.close()
        shutil.rmtree(self.folder, ignore_errors=True)

    def cut(self, problem):
        """After a problem: takes the lines that would repeat it off the end of the log"""
        if isinstance(problem, Battle):
            while self.lines and self.lines[-1][0] > self.map_gf - 3:
                self.lines.pop()
            if not self.lines or self.lines[-1][0] < self.map_gf - 3:
                self.lines.append((self.map_gf - 3, []))
        else:
            del self.lines[-1:]

    def log(self):
        return [[frame, buttons] for frame, buttons in self.lines]

    # ------------------------------------------------ helpers

    def start_game(self):
        """Ends the logo. With --new-game or --load-game-id the game follows."""
        self.line(5, ("DECISION",))
        self.line(30)

    def times(self, button, count, gap=3):
        for _ in range(count):
            self.press(button, gap=gap)

    def back_to_map(self, tries=80):
        """Closes what is open. Messages are read and choices taken."""
        for _ in range(tries):
            if self.scene == "Map":
                if not self.busy:
                    return True
                self.talk()
            elif self.scene in MENU_SCENES:
                self.press("CANCEL", gap=6)
            elif self.scene == "Name":
                self.name_input()
            elif self.scene == "Gameover":
                self.game_over()
            elif self.scene == "Title":
                self.title()
            else:
                self.wait(20)
        return False

    def talk(self):
        """One button for a message, a choice or a number"""
        rng = self.rng
        if rng.percent(25):
            self.press(rng.pick(["DOWN", "DOWN", "UP", "RIGHT", "LEFT"]), gap=3)
        if rng.percent(4):
            self.press(f"N{rng.below(10)}", gap=3)  # for a number input
        self.press(rng.weighted([(12, "DECISION"), (1, "CANCEL")]), gap=rng.pick([4, 9, 20]))

    def open_menu(self):
        if not self.back_to_map():
            return False
        self.press("CANCEL", gap=8)
        return self.scene == "Menu"

    def choose(self, command):
        """From the map into the entry of the menu. False: there is no such entry or it did not open."""
        if command not in self.db.commands or not self.open_menu():
            return False
        index = self.db.commands.index(command)
        if index > len(self.db.commands) // 2 and self.rng.percent(50):
            self.times("UP", len(self.db.commands) - index)
        else:
            self.times("DOWN", index)
        self.press("DECISION", gap=8)
        return True

    def pick_actor(self, actor=None):
        """In the menu, after an entry that asks for an actor"""
        if not self.party:
            return
        actor = self.rng.below(len(self.party)) if actor is None else actor % len(self.party)
        self.times("DOWN", actor)
        self.press("DECISION", gap=8)

    def go_to(self, index, count):
        """To an entry of a list with two columns"""
        self.times("UP", count // 2 + 1, gap=2)
        self.press("LEFT", gap=2)
        self.times("RIGHT", index, gap=2)
        self.wait(6)  # scrolling takes some frames

    def browse(self, count):
        """Through a list with two columns, to its end and back"""
        rng = self.rng
        self.times("RIGHT", count + rng.below(3), gap=2)
        for _ in range(rng.between(1, count + 2)):
            self.press(rng.weighted([(6, "LEFT"), (2, "UP"), (1, "PAGE_UP"), (1, "PAGE_DOWN"), (1, "DOWN")]), gap=rng.pick([2, 9]))

    # ------------------------------------------------ scenes of the menu

    def use_item(self, item=None, kinds=None):
        """Uses one item of the party. kinds: item types that are wanted"""
        if not self.choose(ITEM) or self.scene != "Item":
            return
        for _ in range(self.rng.between(1, 3)):
            if self.scene != "Item" or not self.items:
                break
            wanted = [i for i, (key, _) in enumerate(self.items)
                      if (item is None or key == item) and (kinds is None or self.db.number("items", key, "type") in kinds)]
            if self.rng.percent(15):
                self.browse(len(self.items))
            index = self.rng.pick(wanted) if wanted else self.rng.below(len(self.items))
            self.go_to(index, len(self.items))
            self.press("DECISION", gap=10)
            self.after_use()

    def after_use(self):
        if self.scene == "ActorTarget":
            self.use_on_target()
        elif self.scene == "Teleport":
            self.teleport()
        elif self.scene == "Map":
            self.wait(self.rng.between(5, 60))

    def use_on_target(self):
        rng = self.rng
        for _ in range(rng.between(1, 3)):
            self.times(rng.pick(["DOWN", "DOWN", "UP"]), rng.below(max(1, len(self.party))))
            for _ in range(rng.weighted([(5, 1), (3, 2), (1, 5)])):
                self.press("DECISION", gap=rng.pick([3, 3, 12]))
        self.press("CANCEL", gap=8)

    def teleport(self):
        rng = self.rng
        for _ in range(rng.below(4)):
            self.press(rng.pick(["DOWN", "UP", "LEFT", "RIGHT"]), gap=4)
        self.press(rng.weighted([(5, "DECISION"), (1, "CANCEL")]), gap=40)

    def use_skill(self, actor=None, skill=None):
        if not self.choose(SKILL) or self.scene != "Menu":
            return
        self.pick_actor(actor)
        for _ in range(self.rng.between(1, 3)):
            if self.scene != "Skill":
                break
            who = self.skill_actor(actor)
            skills = who.skills if who else []
            if skills:
                index = skills.index(skill) if skill in skills else self.rng.below(len(skills))
                self.go_to(index, len(skills))
            self.press("DECISION", gap=10)
            self.after_use()

    def skill_actor(self, actor):
        if actor is None or not self.party:
            return self.rng.pick(self.party) if self.party else None
        return self.party[actor % len(self.party)]

    def equip(self, actor=None):
        if not self.choose(EQUIP) or self.scene != "Menu":
            return
        self.pick_actor(actor)
        rng = self.rng
        slot = 0
        for _ in range(rng.between(2, 9)):
            if self.scene != "Equip":
                return
            if rng.percent(18) and len(self.party) > 1:
                self.press(rng.pick(["LEFT", "RIGHT"]), gap=10)
                continue
            wanted = rng.below(5)
            if rng.percent(75):
                self.times("DOWN", (wanted - slot) % 5)
            else:
                self.times("UP", (slot - wanted) % 5)
            slot = wanted
            self.press("DECISION", gap=6)
            # The list of what fits: it is short, the empty entry ends it
            count = len(self.items) + 1
            for _ in range(rng.between(0, 3)):
                self.press(rng.pick(["RIGHT", "RIGHT", "RIGHT", "DOWN", "LEFT", "UP"]), gap=rng.pick([3, 8]))
            if rng.percent(10):
                self.times("RIGHT", rng.below(min(count, 12)), gap=2)
            self.press(rng.weighted([(6, "DECISION"), (1, "CANCEL")]), gap=8)
        self.press("CANCEL", gap=8)

    def status(self, actor=None):
        if not self.choose(STATUS) or self.scene != "Menu":
            return
        self.pick_actor(actor)
        button = self.rng.pick(["RIGHT", "LEFT"])
        for _ in range(self.rng.between(1, len(self.party) + 2)):
            if self.scene != "Status":
                return
            self.press(button if self.rng.percent(80) else self.rng.pick(["RIGHT", "LEFT", "UP", "DECISION"]), gap=self.rng.pick([5, 12]))
        self.press("CANCEL", gap=8)

    def rows(self):
        if not self.choose(ROW):
            return
        for _ in range(self.rng.between(1, 5)):
            if self.scene != "Menu":
                return
            self.pick_actor()
            if self.rng.percent(10):
                self.press("CANCEL", gap=6)
                return
            self.press("DECISION", gap=6)

    def wait_entry(self):
        if self.choose(WAIT):
            for _ in range(self.rng.below(4)):
                self.press("DECISION", gap=4)

    def order(self):
        if not self.choose(ORDER) or self.scene != "Order":
            return
        rng = self.rng
        for _ in range(rng.between(4, 30)):
            if self.scene != "Order":
                return
            self.press(rng.weighted([(6, "DECISION"), (4, "DOWN"), (1, "UP"), (1, "CANCEL")]), gap=rng.pick([3, 6]))
        for _ in range(12):  # to the end: all of them, then confirm
            if self.scene != "Order":
                return
            self.press("DECISION", gap=4)
            self.press("DOWN", gap=4)

    def to_slot(self, slot):
        """In the scene of the files: from wherever the cursor is"""
        for _ in range(5):
            self.press("PAGE_UP", gap=9)
        if slot >= SLOTS - 3 and self.rng.percent(70):
            for _ in range(SLOTS - slot):
                self.press("UP", gap=9)  # around the end
        elif slot >= 6 and self.rng.percent(50):
            for _ in range(slot // 3):
                self.press("PAGE_DOWN", gap=9)
            for _ in range(slot % 3):
                self.press("DOWN", gap=9)
        else:
            for _ in range(slot):
                self.press("DOWN", gap=9)

    def save_here(self, slot=None):
        """With the scene of saving open"""
        rng = self.rng
        if self.scene != "Save":
            return
        if slot is None:
            slot = rng.weighted([(6, rng.below(3)), (2, rng.below(6)), (2, rng.below(SLOTS)), (1, SLOTS - 1)])
        self.to_slot(slot)
        if rng.percent(10):
            self.press("CANCEL", gap=10)
            return
        self.line(self.gf + 1, ("DECISION",))
        self.saved[slot] = self.gf
        self.wait(10)

    def save(self, slot=None):
        if self.choose(SAVE):
            self.save_here(slot)

    def load_here(self, slot=None):
        """With the scene of loading open. Without a saved game it is left again."""
        if self.scene != "Load":
            return
        if not self.saved or self.rng.percent(8):
            for _ in range(self.rng.below(4)):
                self.press(self.rng.pick(["DOWN", "UP", "DECISION", "PAGE_DOWN"]), gap=9)
                if self.scene != "Load":
                    return
            if not self.saved:
                self.press("CANCEL", gap=20)
                return
        if slot not in self.saved:
            slot = self.rng.pick(sorted(self.saved))
        self.to_slot(slot)
        self.press_and_jump(self.saved[slot] + 30)

    def end_game(self):
        """Menu, end of the game: mostly back to the title screen and from there on"""
        if not self.choose(QUIT) or self.scene != "End":
            return
        if self.rng.percent(20):
            self.press(self.rng.pick(["DECISION", "CANCEL"]), gap=10)  # No is chosen
            return
        self.press("UP", gap=5)
        self.press_and_jump(40)

    def quit_game(self):
        """To the title screen and from there out of the program. The walk ends with it."""
        if not self.choose(QUIT) or self.scene != "End":
            return
        self.press("UP", gap=5)
        self.press_and_jump(40)
        self.wait(20)
        if self.scene != "Title":
            return
        self.times("DOWN", 1 if self.saved else 2, gap=6)
        try:
            self.press("DECISION", gap=200)
        except Stuck:
            pass  # the engine has ended, as it should

    def game_over(self):
        self.wait(30)
        self.press_and_jump(40)

    def title(self, load=None):
        """Continue or a new game"""
        self.wait(20)
        if self.scene != "Title":
            return
        cursor = 1 if self.saved else 0
        if load is None:
            load = bool(self.saved) and self.rng.percent(75)
        if load:
            if cursor == 0:
                self.press("DOWN", gap=6)
            self.press("DECISION" if cursor == 0 or self.rng.percent(80) else "SHIFT", gap=20)
            if self.scene == "Load" and self.rng.percent(15):
                self.press("CANCEL", gap=60)  # back to the title screen
                return self.title(load)
            self.load_here()
        else:
            if cursor:
                self.press("UP", gap=6)
            elif self.rng.percent(30):
                self.press("DOWN", gap=6)
                self.press("DECISION", gap=20)  # Continue without a saved game: nothing or an empty list
                self.load_here()
                if self.scene != "Title":
                    return
                self.press("UP", gap=6)
            self.press_and_jump(30)

    # ------------------------------------------------ shop, name, events

    def shop(self):
        rng = self.rng
        for step in range(rng.between(8, 70)):
            if self.scene != "Shop":
                return
            self.press(rng.weighted([(10, "DECISION"), (5, "DOWN"), (2, "UP"), (3, "RIGHT"), (1, "LEFT"), (3, "CANCEL")]),
                       gap=rng.weighted([(12, 3), (3, 20), (1, 75)]), hold=rng.weighted([(15, 1), (1, 30)]))
        for _ in range(5):
            if self.scene != "Shop":
                return
            self.press("CANCEL", gap=8)

    def name_input(self):
        """Types, changes pages, erases, and ends with the key for done"""
        rng = self.rng
        pages = keyboard_pages(self.encoding)
        page, row, col = self.keys
        page = min(max(page, 0), len(pages) - 1)  # the engine clamps it when the scene starts

        def cell():
            return KEYBOARDS[pages[page]][row][col]

        def move(button, gap=2):
            nonlocal row, col
            self.press(button, gap=gap)
            direction = -1
            while True:  # as Window_Keyboard::Update, which calls itself for empty cells
                if button == "DOWN":
                    row = (row + 1) % 9
                elif button == "UP":
                    row = (row + 8) % 9
                elif button == "RIGHT":
                    col = (col + 1) % 10
                    direction = 1
                elif button == "LEFT":
                    col = (col + 9) % 10
                if col > 0 and ((row == 8 and col in (7, 9)) or KEYBOARDS[pages[page]][row][col - 1] == "S"):
                    col = min(col + direction, 9)
                if cell() != ".":
                    return

        def go(kind):
            while cell() != kind:
                # Up and down pass the last row where it has nothing under the cursor
                keys = KEYBOARDS[pages[page]]
                if row != 8 and keys[8][col] != ".":
                    move(rng.pick(["DOWN", "UP"]) if row == 0 else "DOWN")
                elif row != 8 and all(keys[8][c] == "." for c, key in enumerate(keys[row]) if key != "."):
                    move("UP")  # no key of this row is over one of the last row
                else:
                    move("RIGHT")

        def decide():
            nonlocal page
            self.press("DECISION", gap=4)
            if cell() == "P":
                page = (page + 1) % len(pages)

        def wander(steps):
            for _ in range(steps):
                if self.scene != "Name":
                    return
                what = rng.weighted([(8, "move"), (5, "type"), (1, "erase"), (1, "page")])
                if what == "move":
                    move(rng.pick(["DOWN", "UP", "LEFT", "RIGHT"]))
                elif what == "type":
                    if cell() != "D":
                        decide()
                elif what == "erase":
                    self.press("CANCEL", gap=3)
                else:
                    go("P")
                    decide()

        kind = rng.weighted([(6, "type"), (3, "pages"), (2, "erase"), (1, "long")])
        if kind == "erase":
            for _ in range(14):
                self.press("CANCEL", gap=2)
            if rng.percent(50):
                go("D")
                decide()  # empty: the old name comes back
        elif kind == "long":
            for _ in range(16):
                decide() if cell() != "D" else move("LEFT")
        elif kind == "pages":
            for _ in range(len(pages) + rng.below(2)):
                for _ in range(rng.between(1, 3)):
                    wander(rng.between(2, 6))
                go("P")
                decide()
        wander(rng.between(3, 25))
        self.keys = [page, row, col]
        for _ in range(3):
            if self.scene != "Name":
                return
            go("D")
            self.keys = [page, row, col]
            decide()
            self.wait(10)

    def follow_up(self):
        """Plays whatever has opened until the map is free again"""
        rng = self.rng
        for _ in range(200):
            if self.scene == "Shop":
                self.shop()
            elif self.scene == "Name":
                self.name_input()
            elif self.scene == "Save":
                self.save_here()
                if self.scene == "Save":
                    self.press("CANCEL", gap=20)
            elif self.scene == "Load":
                self.load_here()
            elif self.scene == "Menu":
                if rng.percent(60):
                    self.menu_visit()
                else:
                    self.press("CANCEL", gap=10)
            elif self.scene == "Gameover":
                self.game_over()
            elif self.scene == "Title":
                self.title()
            elif self.scene == "Map":
                if not self.busy:
                    return
                self.talk()
            else:
                return

    def menu_visit(self):
        """With the menu open from an event: some buttons, then out"""
        rng = self.rng
        for _ in range(rng.between(3, 25)):
            if self.scene not in MENU_SCENES:
                return
            if self.scene == "Save":
                self.save_here()
            elif self.scene == "Load":
                self.load_here()  # these two count what is in which slot
                continue
            self.press(rng.weighted([(5, "DECISION"), (5, "DOWN"), (2, "UP"), (2, "RIGHT"), (1, "LEFT"), (3, "CANCEL")]), gap=9)
        self.back_to_map()

    def monkey(self, count):
        """Buttons without a plan"""
        rng = self.rng
        for _ in range(count):
            if self.scene in ("Title", "Gameover", "Load"):
                break
            if self.scene == "Name":
                self.name_input()
                continue
            button = rng.weighted([(10, "DECISION"), (5, "DOWN"), (3, "UP"), (3, "RIGHT"), (2, "LEFT"), (4, "CANCEL"),
                                   (1, "SHIFT"), (1, "PAGE_DOWN"), (1, "PAGE_UP")])
            if button == "DECISION" and self.scene in ("End", "Save"):
                button = "DOWN"  # these would end the walk or make a save that nobody knows of
            self.press(button, gap=rng.weighted([(10, 3), (4, 9), (1, 30)]), hold=rng.weighted([(20, 1), (2, 12), (1, 40)]))

    # ------------------------------------------------ the map

    def walk_to(self, passable, goals):
        """Steps to the nearest of the goals. passable(x, y): whether the party can stand there."""
        for _ in range(60):
            here = (self.x, self.y)
            if here in goals:
                return True
            if self.scene != "Map" or self.busy:
                return False
            came = {here: None}
            queue = [here]
            found = None
            for x, y in queue:
                if (x, y) in goals:
                    found = (x, y)
                    break
                for dx, dy, button in ((0, -1, "UP"), (1, 0, "RIGHT"), (0, 1, "DOWN"), (-1, 0, "LEFT")):
                    spot = (x + dx, y + dy)
                    if spot not in came and passable(*spot):
                        came[spot] = ((x, y), button)
                        queue.append(spot)
            if not found:
                return False
            while came[found][0] != here:
                found = came[found][0]
            self.press(came[found][1], gap=12)
        return False

    def activate(self, passable, spot):
        """Walks next to the event at spot, turns to it and presses the action button. False: not reached."""
        x, y = spot
        sides = {(x, y + 1): "UP", (x + 1, y): "LEFT", (x - 1, y): "RIGHT", (x, y - 1): "DOWN"}
        goals = {p for p in sides if passable(*p)}
        if not goals or not self.walk_to(passable, goals):
            return False
        self.wait(10)
        self.press(sides[self.x, self.y], gap=10)
        if (self.x, self.y) not in sides:
            return False
        self.press("DECISION", gap=6)
        return True
