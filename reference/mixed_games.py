#!/usr/bin/env python3
"""Random small games that use many features at once, to compare an engine with the original one.

patch_games.py and extra_games.py have games for one feature each. Here a game has several patches
together, and with them fonts, languages, the debug menu, modules, battles, a second map, resets
(F12) and saved games that are loaded from the title, perhaps in another language. The steps are
those of patch_games.py, so steps.txt in the folder of a game and the variables 51 to 65 say what runs.

  mixed_games.py run     --engine HEADLESS --out DIR [--games GAMES] [--count 200] [--first 0] [--jobs 2]
                         [--only TEXT] [--part 1/3] [--fonts DIR] [-- driver options]
  mixed_games.py make    --games GAMES [--count 200] [--first 0] [--jobs 2] [--fonts DIR]
  mixed_games.py compare DIR_A DIR_B [--show 20] [--common]

Themes: patches, languages (the language changes during the game), debug, battles, resets. Every
fourth game has its sound in the trace. --fonts and LCF2XML are those of extra_games.py.

Left out, besides what the other two scripts leave out:
- another language in games with battles, animations on the map or shops that the settings can
  interrupt: the original reads memory of the old database
- pixels in pictures (3025) in games that load from a menu: no bitmap in the original
- the speed of the game in games with the clock of DynRPG: its time is that of the frames here

Two differences are left, about one game in 700 (rust/ARCHITECTURE.md, section 16):
- the last frame, if the log of the keys ends while an event needs a file. With a later end in the
  log both engines are equal
- a second warning about an image that is missing, in a game that changes its speed: the time after
  which an image is forgotten counts frames here, seconds in the original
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
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path
from unittest import mock

import battle_games as battle
import draw_maps as draw
import extra_games as extra
import patch_games as patch
import random_maps as base
import scenarios
import sound_cases
from patch_games import Script
from random_maps import Random, Text, struct_xml

THEMES = ["patches", "languages", "debug", "battles", "resets"]
VERSIONS = [(6, "2003e"), (3, "2003"), (3, "2000")]
LANGUAGES = {**{name: extra.LANGUAGES[name] for name in ("de", "Ja", "ru", "pl", "builtin", "bare", "ar")}, "zh": extra.LANGUAGES["zh"]}
DLLS = {"Maniac": "accord.dll", "DynRPG": "dynloader.dll", "KeyPatch": "harmony.dll", "PowerMode2003": "warp.dll", "Destiny": "Destiny.dll"}
SECOND_MAP = 2


# ---------------------------------------------------------------- steps that patch_games.py does not have

def language_menu(script):
    script.add(11910, 207, 0, 0, 0, 0)


def font_picture(script):
    """A string picture with a font of the game. The commands of extra_games.py have real bytes below 32"""
    start = len(script.out)
    extra.font_picture(script.game, script, script.game.font_names)
    script.out[start:] = [(code, indent, escaped(text), parameters) for code, indent, text, parameters in script.out[start:]]


def picture_file(script):
    """Not over a picture of the game: the original can miss a file in a folder that it has just made"""
    start = len(script.out)
    Script.picture_file(script)
    script.out[start:] = [(code, indent, "Picture/new" if text == "Picture/pic1" else text, parameters)
                          for code, indent, text, parameters in script.out[start:]]


def escaped(text):
    return "".join(chr(0xE000 + ord(c)) if c < " " and c != "\n" else c for c in text)


Script.string_picture = extra.Events.string_picture


def shop(script):
    rng = script.rng
    script.add(10720, rng.below(3), rng.below(3), 0, 0, *[script.game.item() for _ in range(rng.between(1, 6))])


def asked_only(command):
    """A step that needs the player: scripts that run beside the main one do something else"""
    return lambda script: command(script) if script.asked else Script.show_picture(script)


SCENES = [
    (3, ("menu", asked_only(lambda s: s.add(11950)))), (3, ("shop", asked_only(shop))),
    (1, ("inn", asked_only(lambda s: s.add(10730, s.rng.below(2), s.rng.below(300), 0)))),
    (1, ("name", asked_only(lambda s: s.add(10740, s.rng.between(1, battle.ACTORS), s.rng.below(2), s.rng.below(2))))),
    (2, ("teleport", asked_only(lambda s: s.add(10810, SECOND_MAP, s.rng.between(3, 15), s.rng.between(3, 11))))),
    (2, ("save menu", asked_only(lambda s: s.add(11910)))),
]
ENDS = [(2, ("title", asked_only(lambda s: s.add(12510)))), (1, ("game over", asked_only(lambda s: s.add(12420))))]
TALKS = [(8, ("message", Script.message)), (2, ("names", Script.named)), (2, ("this", Script.is_this))]


def song(script):
    rng, game = script.rng, script.game
    script.add(11510, rng.weighted([(4, 0), (1, 500)]), rng.pick([100, 60]), rng.pick([100, 100, 70, 150]), rng.pick([50, 20]), string=rng.pick(game.songs))


def fight(script):
    rng = script.rng
    script.add(10490, 0, 0)
    script.add(10710, 0, rng.between(1, battle.TROOPS), 0, 1, 1, 0, 0, 0, 1, 0, string="back1")


# ---------------------------------------------------------------- a game

class Game(patch.Game):
    vocabulary = ("latin", "western")
    word, words = extra.Game.word, extra.Game.words

    def __init__(self, number):
        super().__init__("mixed", number)
        self.folder = f"mixed{number:04}-{self.theme}"


def only_files(game, *makers):
    """What the kinds of patch_games.py put into their games, without their scripts"""
    game.main = Script(game, "setup")
    with mock.patch.object(patch, "scripts", lambda *_: None), mock.patch.object(game, "theme", "mix"):
        for make in makers:
            make(game)
    game.scripts = 0
    return game.main.out


def weighted_together(groups):
    """[(weight of the table, table)] as one table"""
    return [(max(1, weight * 1000 // sum(w for w, _ in table) * w), row) for weight, table in groups for w, row in table]


def mixed(game):
    rng, theme = game.rng, game.theme
    game.last = rng.pick([240, 320, 420])
    chances = {"Maniac": 85, "EasyRPG": 50, "DynRPG": 50, "KeyPatch": 30, "PowerMode2003": 20, "CommonThisEvent": 25, "PicUnlock": 25,
               "AntiLagSwitch": 15, "DirectMenu": 15, "BetterAEP": 8, "RPG2k3Commands": 60 * (game.kind == "2000"), "Destiny": 0}
    game.dlls = rng.percent(25)  # the engine finds these patches by their files, if no settings name one
    if game.dlls:
        chances = {**dict.fromkeys(chances, 0), "Maniac": 85, "DynRPG": 60, "KeyPatch": 35, "PowerMode2003": 25, "Destiny": 25}
    on = game.on = {name for name, percent in chances.items() if rng.percent(percent)} | ({"Maniac"} if theme == "debug" else set())
    maniac = "Maniac" in on

    # What must not come together, see above
    game.battles = theme == "battles"
    game.speaks = theme == "languages" or rng.percent(60)
    game.changes_language = game.speaks and not game.battles and maniac and (theme == "languages" or rng.percent(40))
    game.settings_open = game.speaks and theme == "languages" and rng.percent(50)
    game.starts_at_title = not game.battles and rng.percent(45 if theme in ("resets", "languages") else 10)
    game.resets = rng.between(1, 3) if theme == "resets" else int(rng.percent(20))
    game.debugs = theme == "debug" or theme == "battles" and maniac and rng.percent(40)
    game.sounds = game.number % 4 == 0

    first = only_files(game, *([patch.dynrpg] if "DynRPG" in on else []), *([patch.keypatch] if "KeyPatch" in on else []))
    game.has_strings, game.odd_frames, game.opens_menu = maniac, False, game.opens_menu or rng.percent(25)
    game.files = {name: data for name, data in game.files.items() if not name.endswith(".dll")}
    settings = {}
    if game.dlls:
        game.files.update({DLLS[name]: b"" for name in on})
        if "Destiny" in on:
            version = {"2000": 0x20000107, "2003": 0x20030104, "2003e": 0x20030110}[game.kind]
            game.files["RPG_RT.exe"] = bytes(0x30689) + b"".join(value.to_bytes(4, "little") + b"\0" for value in (0, 100, 1000, 0, version, 0, 0x00020000))
    else:
        values = {"AntiLagSwitch": patch.LAG, "DirectMenu": patch.MENU, "BetterAEP": patch.TITLE}
        settings = {name: values.get(name, 1) for name in on}
        settings.setdefault("Maniac", 0)
    game.ini = {"Patch": settings} if settings else {}
    game.patch = "powermode" if "PowerMode2003" in on else "mixed"  # its first variables are not for everybody
    if "PowerMode2003" in on or rng.percent(30):
        game.key_names = game.key_names or patch.KEY_NAMES
    game.second_map = True
    game.files["Text/lines.txt"] = patch.TEXT_FILES["lines"]
    game.font_names = ["Own", "Own", "Font", "Font2", "", "nothing here"]
    game.modules = [kind for kind in extra.MODULES if game.sounds and rng.percent(50)]
    game.songs = ["mus0", "mus1", "(OFF)", "midi", *(f"module_{kind}" for kind in game.modules)]

    if "AntiLagSwitch" in on:
        for number in (8, 9):
            pages = [patch.page_xml(1, "", 0, 0, "chara0", character_direction=rng.below(4), move_type=1),
                     *(patch.page_xml(n, "", 0, rng.between(21, patch.SWITCHES), "chara1", character_direction=n) for n in (2, 3))]
            game.more_events[number] = (2 * number, 6, pages)
    loads_from_menu = game.debugs or game.resets or game.starts_at_title
    game.paints = not loads_from_menu
    if game.debugs:
        # The first command of all: the debug menu needs test play
        first = [(3018, 0, "", (0, 1, 0, 2)), *first]
    elif theme != "battles" and rng.percent(30):
        first = [(3018, 0, "", (0, 1, 0, 2)), *first]

    groups = [(5, patch.MIX if maniac else patch.SHOWN), (3, TALKS), (3, SCENES)]
    if maniac:
        groups += [(2, patch.WINDOWS), (2, [(1, ("font picture", font_picture))]), (1, patch.SAVING), (2, patch.STRINGS)]
    if "EasyRPG" in on:
        groups.append((4, patch.JSON + patch.CLONES + patch.WAYS + patch.FLAGS))
    for name, table in (("DynRPG", patch.DYNRPG["mix"]), ("KeyPatch", patch.KEYPATCH["mix"]), ("PowerMode2003", patch.POWERMODE["mix"]),
                        ("RPG2k3Commands", patch.LATER), ("AntiLagSwitch", patch.LAGS), ("DirectMenu", patch.MENUS[:1]), ("BetterAEP", patch.MENUS[1:2]),
                        ("Destiny", patch.DESTINIES[:1])):
        if name in on:
            groups.append((4, table))
    if "CommonThisEvent" in on:
        groups.append((2, [(1, ("this event", Script.is_this if game.changes_language else Script.this_event)), (1, ("call event", Script.call_event))]))
    if game.changes_language:
        groups.append((5 if theme == "languages" else 2, [(1, ("language", asked_only(language_menu)))]))
    elif not game.speaks and theme != "resets":
        groups.append((1, [(1, ("battle", asked_only(fight)))]))
    others = {"picture file": picture_file}
    if b"game_clock" in game.files.get("DynRPG.ini", b""):
        others["option"] = Script.game_info
    groups = [(weight, [(w, (name, others.get(name, step))) for w, (name, step) in rows]) for weight, rows in groups]
    if game.sounds:
        groups.append((4, [(1, ("song", song))]))
    if theme == "resets":
        groups.append((1, ENDS))
    table = weighted_together(groups)
    if game.battles:
        ini, game.ini = game.ini, {}
        with mock.patch.object(patch, "MIX", table), mock.patch.object(game, "theme", rng.pick(["hooks", "commands", "mix"])):
            patch.battles(game)
        if maniac and ini:
            ini["Patch"]["Maniac"] = game.ini["Patch"]["Maniac"]
        game.ini = ini
        game.common_events.pop(3, None)
        game.last = rng.pick([600, 800])
        if not maniac:  # its hooks never come, but the events run
            game.terms = {}
    else:
        patch.scripts(game, table, table)
    game.main.out[:0] = first
    if game.theme in ("resets", "languages") or loads_from_menu:
        at = next(i for i, command in enumerate(game.main.out) if command[0] == 11410 or i == len(game.main.out) - 1)
        game.main.out.insert(at, (3002, 0, "", (0, 1, 0, 0)))  # something that the title can load


patch.PATCHES["mixed"] = mixed, THEMES, patch.versions(*VERSIONS)


def second_map_xml(game):
    """Somebody talks there, and after a while the way goes back to the first map, where the main event begins again"""
    xml = patch.second_map_xml(game)
    rng = game.random("far map")
    there = Script(game, "map 2 event 5")
    there.asked = False
    there.mark = patch.MARKS[1]
    for _ in range(2):
        there.add(10110, string=f"Far away: \\n[{rng.between(1, 3)}] \\v[{rng.between(1, 9)}]" + (" \\t[1]" if game.has_strings else ""))
        there.add(20110, string=there.words())
        there.show_picture()
    back = Script(game, "map 2 event 6")
    back.asked = False
    back.add(11410, rng.between(10, 40))
    back.add(10810, 1, *patch.START)
    events = "".join(struct_xml("Event", {"name": Text(name), "x": x, "y": 1, "pages": patch.page_xml(1, script.xml(), trigger, 0, "")}, x)
                     for name, x, script, trigger in (("five", 5, there, 3), ("six", 6, back, 4)))
    return xml.replace("</events>", events + "</events>")


# ---------------------------------------------------------------- languages

def command_entries(translator, xml):
    """As in extra_games.py, but for any commands of the patches"""
    rng, result = translator.rng, []

    def texts(command):
        return "".join(chr(ord(c) - 0xE000) if "\ue000" <= c < "\ue020" else c for c in command.findtext("string") or "")

    commands = list(ET.fromstring(f"<r>{xml}</r>").iter("EventCommand"))
    i = 0
    while i < len(commands):
        code, string = int(commands[i].findtext("code")), texts(commands[i])
        i += 1
        context, box = "", True
        if code == 10110:
            while i < len(commands) and commands[i].findtext("code") == "20110":
                string += "\n" + texts(commands[i])
                i += 1
        elif code == 10140:
            string = string.replace("/", "\n")
        elif code in (10610, 10620):
            context, box = {10610: "actors.name", 10620: "actors.title"}[code], False
        elif code == 3007 and string.startswith("\x01"):
            context, string = "strpic", re.split("[\x01\x02\x03]", string[1:])[0].replace("\r\n", "\n")
        else:
            continue
        if string and rng.percent(75):
            result.append((context, string, translator.box(string) if box else translator.text(string)))
    return result


def write_languages(root, game, database, maps, fonts):
    """Folder names in the order of the menu"""
    if not game.speaks:
        return []
    rng = game.random("languages")
    names = list(LANGUAGES)
    battle.shuffle(rng, names)
    names = sorted(names[:rng.between(1, 3)], key=str.lower)
    for name in names:
        folder = root / "Language" / name
        folder.mkdir(parents=True)
        translator = extra.Translator(game, name)
        r = translator.rng
        meta = extra.meta_ini(r, name)
        if meta is not None:
            (folder / "Meta.ini").write_bytes(meta)
        tree = ET.fromstring(database.split("?>", 1)[1]).find("Database")

        def commands_of(table):
            return "".join(ET.tostring(c, encoding="unicode") for c in tree.find(table).iter("EventCommand"))

        entries = {
            "RPG_RT.ldb.po": extra.database_entries(translator, database), "RPG_RT.ldb.common.po": command_entries(translator, commands_of("commonevents")),
            "RPG_RT.ldb.battle.po": command_entries(translator, commands_of("troops")),
            "RPG_RT.lmt.po": [("", "map one", translator.words()), ("", "map two", translator.words())],
        }
        for number, text in enumerate(maps, 1):
            events = ET.fromstring(text.split("?>", 1)[1]).find("Map/events")
            entries[f"Map{number:04}.po"] = command_entries(translator, "".join(ET.tostring(c, encoding="unicode") for c in events.iter("EventCommand")))
        for file, texts in entries.items():
            if r.percent(90):
                (folder / file).write_bytes(extra.po_file(r, texts))
        for path, width, height, percent in (("Picture/pic0", 96, 72, 50), ("Picture/sheet", 128, 96, 30)):
            if r.percent(percent):
                (folder / "Picture").mkdir(exist_ok=True)
                (folder / f"{path}.png").write_bytes(draw.image("picture", width, height, r.below(3), "png8")[1])
        if r.percent(35):
            (folder / "System").mkdir()
            (folder / "System" / "sys0.png").write_bytes(extra.system_png(2 + r.below(2)))
        if r.percent(40):
            fonts.put(folder, "Font/Font", r.pick(["sans", "gulim", "vl", "bdf", "fnt2", "garbage"]))
        if r.percent(30):
            fonts.put(folder, "Font/Own", r.pick(["serif", "loma", "bdf"]))
    return names


# ---------------------------------------------------------------- what the player does

class Player:
    """Lines of an input log. The frames of a log count anew when a game starts, so there are parts"""

    def __init__(self, game, languages):
        self.game, self.rng, self.languages, self.lines = game, game.random("player"), languages, []

    def presses(self, presses):
        self.lines += [f"F {frame},{','.join(presses[frame])}\n" for frame in sorted(presses)]

    def press(self, frame, *buttons, pause=8):
        for button in buttons:
            self.lines.append(f"F {frame},{button}\n")
            frame += pause
        return frame

    def choose_language(self, frame):
        index = self.rng.below(len(self.languages) + 1)
        return self.press(frame, *["DOWN"] * index, "DECISION")

    def play(self, first, last):
        """A part of the game itself"""
        game, rng = self.game, self.rng
        if game.debugs:
            keys = extra.Keys(rng, first + 20)
            keys.presses = {f: b for f, b in patch.presses_of(game).items() if first <= f < first + 20}
            while keys.frame < last:
                extra.debug_session(keys, [rng.pick([e for e in extra.ENTRIES if not game.changes_language or e != "battle"])
                                           for _ in range(rng.between(1, 3))])
                for _ in range(rng.between(2, 8)):
                    keys.press(rng.weighted([(6, "DECISION"), (2, "CANCEL"), (2, "DOWN"), (1, "DEBUG_ABORT_EVENT"), (1, "DEBUG_SAVE")]), pause=rng.between(3, 9))
            presses = keys.presses
        else:
            length, game.last = game.last, last
            presses = patch.presses_of(game)
            game.last = length
            if game.changes_language:  # the decision button alone would stay with one language
                extra_presses = [(8, ["DECISION"]), (6, ["DOWN", "DECISION"]), (4, ["UP", "DECISION"]), (1, ["CANCEL"]), (1, ["LEFT"]), (1, ["RIGHT"])]
                presses, frame = {}, 12
                while frame < last:
                    for button in rng.weighted(extra_presses):
                        presses[frame] = [button]
                        frame += rng.between(3, 7)
                    frame += rng.below(8)
        presses = {frame: buttons for frame, buttons in presses.items() if first <= frame < last}
        if game.settings_open:
            start = rng.between(first + 20, max(first + 21, last - 160))
            presses = {f: b for f, b in presses.items() if not start - 5 <= f < start + 110}
            for i, button in enumerate(["SETTINGS_MENU", "DOWN", "DOWN", "DOWN", "DECISION", *["DOWN"] * rng.below(len(self.languages) + 1),
                                        "DECISION", "CANCEL", "CANCEL"]):
                presses[start + 9 * i] = [button]
        self.presses(presses)

    def title(self, frame):
        """After a reset. A game was saved, so the cursor is on "Continue"."""
        kind = self.rng.weighted([(3, "continue"), (1, "new"), (3 if self.languages else 0, "language")])
        if kind == "new":
            self.press(frame, "UP", "DECISION", pause=8)
            return False
        if kind == "language":
            self.press(frame, "DOWN", "DECISION")
            self.choose_language(frame + 40)
            frame += 100
        self.press(frame, "DECISION", pause=8)
        self.press(frame + 50, "DECISION")
        return True

    def log(self):
        game, rng = self.game, self.rng
        if game.asks_language:
            self.choose_language(70)
        elif not game.starts_at_title:
            self.lines.append("F 5,DECISION\n")  # ends the logo
        if game.starts_at_title:
            self.press(130, "DECISION")
        start, last = 12, game.last
        for turn in range(game.resets + 1):
            self.play(start, last)
            if turn == game.resets:
                break
            self.press(last, "RESET")
            loaded = self.title(60) if game.starts_at_title else False
            # The counter of a loaded game is that of the saved one: at most the end of the last part
            start = last + 10 if loaded else 12
            last = start + rng.pick([120, 200])
        return "".join([scenarios.HEADER, *self.lines, f"F {last + 2}\n"]), last


# ---------------------------------------------------------------- files

def settings_of_player(root, game, fonts):
    """Options that the player can change: they stay whatever the game does"""
    rng, args = game.random("settings"), []
    if rng.percent(40):
        args += ["--game-resolution", rng.pick(["widescreen", "ultrawide"])]
    for name in ("font1", "font2"):
        if rng.percent(15):
            fonts.put(root, f"player-{name}", rng.pick(["sans", "liberation", "gulim"]))
            args += [f"--{name}", str(next(root.glob(f"player-{name}.*")).resolve()), f"--{name}-size", str(rng.pick([12, 12, 9, 16]))]
    for name, values in (("autobattle-algo", ["RPG_RT", "RPG_RT+", "ATTACK"]), ("enemyai-algo", ["RPG_RT", "RPG_RT+"])):
        if game.battles and rng.percent(30):
            args += [f"--{name}", rng.pick(values)]
    for name in ("music-volume", "sound-volume"):
        if game.sounds and rng.percent(25):
            args += [f"--{name}", str(rng.pick([0, 35, 80]))]
    return args


def make_game(number, games, lcf2xml, fonts):
    """Makes the game if it is not there and returns its case"""
    root = Path(games) / f"mixed{number:04}-{THEMES[number % len(THEMES)]}"
    stamp = root.parent / f"{root.name}.json"
    version = f"{generator()} {fonts}"
    if stamp.exists():
        kept = json.loads(stamp.read_text())
        if kept["generator"] == version:
            return kept["case"]
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    game, fonts = Game(number), extra.Fonts(Path(fonts))
    rng = game.random("files")
    maps = [patch.map_xml(game), second_map_xml(game)]
    database = patch.database_xml(game)
    files = {"Map0001.emu": maps[0], "Map0002.emu": maps[1], "RPG_RT.emt": patch.tree_xml(game), "RPG_RT.edb": database}
    with tempfile.TemporaryDirectory() as temporary:
        paths = []
        for name, text in files.items():
            paths.append(Path(temporary) / name)
            paths[-1].write_text(text, encoding="utf-8")
        done = subprocess.run([lcf2xml, "--2k3" if game.is_2k3 else "--2k", "--encoding", game.encoding, *map(str, paths)],
                              cwd=root, capture_output=True, text=True)
        if done.returncode or len(list(root.iterdir())) != len(files):
            raise SystemExit(f"{game.folder}: {done.stdout}{done.stderr}")
    data = {f"{path}.{ending}": content for path, (ending, content) in {**battle.pictures(game), **patch.pictures(game)}.items()}
    data.update({f"{path}.wav": content for path, content in {**battle.SOUNDS, **battle.MORE_SOUNDS}.items()})
    data.update({"System/sys0.png": extra.system_png(0), "System/sys1.png": extra.system_png(1)})
    data.update(game.files)
    if game.sounds:
        data.update({f"Music/module_{kind}.{kind}": extra.MODULES[kind](game.random(kind)) for kind in game.modules})
        data["Music/midi.mid"] = extra.midi_file(game.random("midi"))
        if rng.percent(60):
            data.update(extra.wildmidi_files(game.random("instruments")))
    if game.kind == "2003e":
        data["ultimate_rt_eb.dll"] = b""
    if game.key_names:
        data["keys.txt"] = patch.keyboard(game).encode()
    data["RPG_RT.ini"] = b"[RPG_RT]\r\nGameTitle=Mixed\r\nFullPackageFlag=1\r\n"
    if game.ini:
        data["EasyRPG.ini"] = patch.ini_text(game.ini)
    data["steps.txt"] = ("\n".join(game.steps) + "\n").encode()
    for path, content in data.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(content)
    for path, percent in (("Font/Font", 45), ("Font/Font2", 30), ("Font/Own", 60)):
        if rng.percent(percent):
            fonts.put(root, path, rng.pick(["sans", "serif", "liberation", "loma", "gulim", "vl", "vgafix", "bdf", "clean", "rmfnt", "ttc", "short"]))
    languages = write_languages(root, game, database, maps, fonts)

    args = [] if game.starts_at_title else ["--new-game"]
    args += settings_of_player(root, game, fonts)
    game.asks_language = bool(languages) and rng.percent(50)
    if languages and not game.asks_language:
        args += ["--language", rng.pick(languages)]
    log, last = Player(game, languages).log()
    if game.key_names:
        args += ["--keys", str(root.resolve() / "keys.txt")]
    result = {"name": game.folder, "game": game.folder, "folder": game.folder, "encoding": game.encoding, "seed": str(1 + rng.below(1000)),
              "args": [*args, "--config-path", "config", "--max-frames", str(last * (1 + game.resets) + 900)], "timeout": 120, "log": log,
              "sound": game.sounds}
    stamp.write_text(json.dumps({"generator": version, "case": result}))
    return result


def generator():
    sources = (__file__, battle.__file__, base.__file__, draw.__file__, scenarios.__file__, patch.__file__, extra.__file__, sound_cases.__file__)
    return f"{zlib.crc32(b''.join(Path(source).read_bytes() for source in sources)):08x}"


def make(options, numbers):
    lcf2xml = options.lcf2xml or os.environ.get("LCF2XML")
    if not lcf2xml or not Path(lcf2xml).exists():
        raise SystemExit("where is lcf2xml? --lcf2xml PROGRAM tells it")
    fonts = str(extra.fonts_dir(options).resolve())
    games = Path(options.games).resolve()
    games.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ProcessPoolExecutor(options.jobs) as pool:
        return [job.result() for job in [pool.submit(make_game, number, str(games), os.path.abspath(lcf2xml), fonts) for number in numbers]]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("run", "make"):
        sub = commands.add_parser(name)
        sub.add_argument("--count", type=int, default=200)
        sub.add_argument("--first", type=int, default=0, help="number of the first game")
        sub.add_argument("--lcf2xml")
        sub.add_argument("--fonts", help="folder with the font files")
        sub.add_argument("--games", required=name == "make", help="folder of the games")
        if name == "run":
            sub.add_argument("--engine", required=True)
            sub.add_argument("--out", required=True)
            scenarios.run_options(sub)
        else:
            sub.add_argument("--jobs", type=int, default=2)
    sub = commands.add_parser("compare")
    sub.add_argument("a")
    sub.add_argument("b")
    sub.add_argument("--show", type=int, default=20)
    sub.add_argument("--common", action="store_true")
    options = parser.parse_args()
    if options.command == "compare":
        return max(scenarios.compare(options), patch.compare_logs(options))
    numbers = range(options.first, options.first + options.count)
    if options.command == "make":
        make(options, numbers)
        return 0
    options.games = options.games or str(Path(options.out).resolve()) + ".games"
    part, parts = options.part
    cases = make(options, [n for n in numbers if options.only in f"mixed{n:04}-{THEMES[n % len(THEMES)]}"][part::parts])
    options.only, options.part = "", (0, 1)
    Path(options.out).mkdir(parents=True, exist_ok=True)
    more, problems = list(options.extra), {}
    for sound, layers in ((False, ["--layers", "state,pixels"]), (True, ["--layers", "state,pixels,sound", "--audio"])):
        chosen = [case for case in cases if case["sound"] == sound]
        if chosen:
            options.extra = [*layers, "--state-every", "1", *more]
            scenarios.run_all(chosen, options)
            problems.update(json.loads((Path(options.out) / "problems.json").read_text()))
    (Path(options.out) / "problems.json").write_text(json.dumps(problems, indent=1, sort_keys=True))
    # The player's own log has the time of day in it
    for log in Path(options.out).glob("*/config/EasyRPG-Player.log"):
        log.unlink()
    return 0


if __name__ == "__main__":
    sys.exit(main())
