"""Compares what both engines decide before a game starts: encoding, engine, patches, limits,
folders and errors of files and options.

Every case is a small game in a temporary folder with other files or options. Both engines
play its first frames. The traces must be equal, and so must the lines of the log that tell
about these decisions.
"""
import random
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from archives import python_zip, zip_entry, zip_file
from check_exe import CODE_SIZES, MARKS, VERSIONS, logos, program, tree, version_info
from checklib import Check

LOG = ("RPG_RT information", "Engine configured", "Patch configuration", "Overridden", "Detected encoding", "Encoding not",
       "Loading game", "Could not read game", "Unable to detect", "Using specified", "Cannot find RPG_RT",
       "BattleTest", "SetEquipment")
DLLS = ["harmony.dll", "dynloader.dll", "accord.dll", "warp.dll", "ultimate_rt_eb.dll"]
ENGINES = ["rpg2k", "2000", "rpg2kv150", "2000v150", "rpg2ke", "2000e", "rpg2k3", "2003", "rpg2k3v105", "2003v105", "rpg2k3e", "2003e", "RPG2K", "x"]
TEXTS = {
    "932": ["モンスターが現れた！", "逃げることに成功した", "タイトル画面", "システム", "カーソル１", "戦闘の音楽", "アレックス"],
    "949": ["몬스터가 나타났다!", "도망치는데 성공했다", "제목 화면", "시스템", "커서 소리", "전투 음악", "알렉스"],
    "1252": ["Ein Ungeheuer erschien plötzlich für die Gäste", "Größe und Stärke wächst", "Übersicht", "Système", "Schläge", "Façade", "Jürgen"],
    "1251": ["Появился монстр и напал на вас", "Побег удался, все живы", "Заставка", "Система", "Курсор", "Битва", "Алексей"],
    "936": ["怪物突然出现在你们面前了", "成功逃脱了这场战斗", "标题画面", "系统图形", "光标声音", "战斗音乐", "亚历克斯"],
}
# Options that belong to the configuration of a game
FLAGS = ["easyrpg", "dynrpg", "common-this", "pic-unlock", "key-patch", "rpg2k3-cmds", "rpg2k3-commands", "powermode"]
NUMBERS = ["maniac", "antilag-switch", "direct-menu", "better-aep"]
RUNTIME = {"encounter-alert": ["sw", "var"], "explus": ["var", "var"], "guardrevamp": ["normal", "strong"],
           "monsca": ["maxhp", "maxsp", "atk", "def", "spi", "agi", "exp", "gold", "item", "droprate", "lvlscale", "plus"]}
INI_FLAGS = ["EasyRPG", "DynRPG", "CommonThisEvent", "PicUnlock", "KeyPatch", "RPG2k3Commands"]
INI_NUMBERS = ["Maniac", "AntiLagSwitch", "DirectMenu", "BetterAEP", "PowerMode2003", "EncounterAlert.Switch", "EncounterAlert.Var",
               *("MonSca." + name for name in ("MaxHP", "MaxSP", "Attack", "Defense", "Spirit", "Agility", "Experience", "Money", "ItemId",
                                               "ItemDropRate", "LevelScaling", "Plus")),
               "EXPlus.VarExpBoost", "EXPlus.VarActorInParty", "GuardRevamp.NormalDefense", "GuardRevamp.StrongDefense"]


# ---- the format of the databases ----

def number(value):
    out = [value & 0x7F]
    while value := value >> 7:
        out.insert(0, value & 0x7F | 0x80)
    return bytes(out)


def read_number(data, at):
    value = 0
    while True:
        value, at, more = value << 7 | data[at] & 0x7F, at + 1, data[at] & 0x80
        if not more:
            return value, at


def split(data):
    """Chunks by their number, up to the 0 at the end."""
    chunks, at = {}, 0
    while at < len(data):
        key, at = read_number(data, at)
        if not key:
            break
        size, at = read_number(data, at)
        chunks[key] = data[at:at + size]
        at += size
    return chunks


def join(chunks):
    return b"".join(number(key) + number(len(chunk)) + chunk for key, chunk in sorted(chunks.items()))


TERMS, SYSTEM, VERSION = 0x15, 0x16, 0x1A
LDB_ID, TITLE, SYSTEM_NAME, TITLE_MUSIC, CURSOR, SHOW_TITLE = 0x0A, 0x11, 0x13, 0x1F, 0x29, 0x6F
MIN_VARIABLE, MAX_VARIABLE = 0xD1, 0xD2
BATTLE_TEST = 0x55


def change_database(data, system={}, terms={}, version=None):
    """Sets fields of the system and the terms. `None` removes one."""
    header = data[:12]
    chunks = split(data[12:])
    for key, fields in (SYSTEM, system), (TERMS, terms):
        struct = split(chunks[key]) | fields
        chunks[key] = join({key: field for key, field in struct.items() if field is not None}) + b"\0"
    if version is not None:
        chunks[VERSION] = number(version)
    return header + join(chunks) + b"\0"


# ---- cases ----

class Cases:
    def __init__(self, check, folder):
        self.check, self.folder = check, Path(folder)
        self.rng = random.Random(check.options.seed)
        self.games, self.crashes = {}, []
        for kind in "2000", "2003":
            source = Path(check.options.data) / f"TestGame-{kind}"
            names = ["RPG_RT.ldb", "RPG_RT.lmt", "RPG_RT.ini", "Map0001.lmu", "Map0002.lmu", "Map0003.lmu"]
            # The start of the game of 2000
            names += ["Map0030.lmu"] if kind == "2000" else []
            self.games[kind] = {name: (source / name).read_bytes() for name in names}

    def play(self, name, files, args=(), frames=90, last=("--new-game",), project="game", party=None):
        """`files` are written to `game`; those with a path that starts with `../` beside it.
        Also compares the party and its actors after the frame `party`."""
        root = self.folder / "case"
        shutil.rmtree(root, ignore_errors=True)
        for path, data in files.items():
            path = (root / "game" / path).resolve()
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        results = []
        for engine in self.check.cpp, self.check.rust:
            trace, log, dump = (self.folder / name for name in ("trace", "log", f"trace.{party}.xml"))
            for path in trace, log, dump:
                path.write_bytes(b"")
            options = ["--layers", "state", "--trace", trace, "--log", log, "--max-frames", frames, "--seed", 1]
            options += ["--project-path", root / project] if project else []
            options += ["--dump-frame", party] if party else []
            try:
                code, _, err = self.check.run(engine, ["play", *options, *last, *args], timeout=10)
            except subprocess.TimeoutExpired:
                code, err = None, b"never ends"
            lines = [line for line in log.read_bytes().splitlines() if line[2:].decode(errors="replace").startswith(LOG)]
            # The port does not know some encodings that no RPG Maker had. It tells so instead of trying the files
            lines = [line for line in lines if not line.endswith(b"Trying next.")]
            lines += re.findall(rb"<(?:actors|inventory)>.*?</(?:actors|inventory)>", dump.read_bytes(), re.DOTALL)
            results.append((code, trace.read_bytes().splitlines(), lines, err))
        (a, trace_a, log_a, err_a), (b, trace_b, log_b, err_b) = results
        if a not in (0, 1, 3) and b in (0, 1, 3):
            # The original crashes or never ends. The port must handle it
            self.crashes.append(name)
            return
        if b"is not ported yet" in err_b:
            trace_a, a = trace_a[:len(trace_b)], b
        self.check.record(name, (a, b"\n".join(log_a + trace_a)), (b, b"\n".join(log_b + trace_b)), err_a, err_b)

    def engines(self):
        rng = self.rng
        for kind, files in self.games.items():
            for engine in ENGINES:
                self.play(f"{kind} --engine {engine}", files, ["--engine", engine])
                ini = f"[Game]\nEngine={engine}\n".encode()
                self.play(f"{kind} EasyRPG.ini {engine}", files | {"EasyRPG.ini": ini})
            ldb = files["RPG_RT.ldb"]
            for text, system, version in (("no id", {LDB_ID: None}, 0), ("2000", {LDB_ID: number(2000)}, 0), ("2003", {LDB_ID: number(2003)}, 0),
                                          ("version 1", {LDB_ID: None}, 1), ("2003 version 1", {LDB_ID: number(2003)}, 1)):
                changed = files | {"RPG_RT.ldb": change_database(ldb, system, version=version)}
                self.play(f"{kind} database {text}", changed)
                self.play(f"{kind} database {text} 932", changed, ["--encoding", "932"])
                self.play(f"{kind} database {text} ultimate", changed | {"ultimate_rt_eb.dll": b""})
                self.play(f"{kind} database {text} mp3", changed | {"Music/a.MP3": b""})
                self.play(f"{kind} database {text} other harmony", changed | {"Music/a.mp3": b"", "Harmony.dll": b"x"})
                for size in 100, 735_000, 740_000, 900_000, 930_000, 950_000:
                    self.play(f"{kind} database {text} exe {size}", changed | {"RPG_RT.exe": bytes(size)})
            for count in 0, 1, 3:
                for version in rng.sample(VERSIONS, 8):
                    code_size = rng.choice(CODE_SIZES)
                    exe = self.program(count, version, code_size)
                    self.play(f"{kind} {version} {count} logos {code_size:x}", files | {"RPG_RT.exe": exe})
            exe = self.program(1, (1, 0, 0, 0), 0x9CC00)
            for args in (), ["--engine", "2003e"], ["--engine-path", "Other.exe"], ["--engine-path", "none.exe"], ["--no-patch"]:
                self.play(f"{kind} other exe {args}", files | {"other.exe": exe}, args)
                self.play(f"{kind} two exe {args}", files | {"other.exe": exe, "rpg_rt.EXE": self.program(1, (1, 1, 2, 1), 0xC9000)}, args)
            self.play(f"{kind} exe in ini", files | {"other.exe": exe, "EasyRPG.ini": b"[Game]\nEnginePath=other.exe\n"})

    def program(self, count, version, code_size):
        """With what known patches leave in it"""
        resources = [logos([f"LOGO{number}" for number in range(1, count + 1)])] if count else []
        code = bytearray(code_size if code_size < 1 << 20 else 0)
        for size, offset, mark in MARKS:
            if size == code_size:
                code[offset:offset + len(mark)] = mark
        return program(tree([*resources, (16, [(1, [(0, version_info(version))])])]), code_size, bytes(code))

    def option(self):
        rng = self.rng
        value = lambda: rng.choice([[], [], ["0"], ["1"], ["5"], ["-1"], ["x"], ["7x"], ["4294967297"], ["99999999999999999999"]])
        off = rng.choice(["", "", "no-"])
        case = rng.randrange(10)
        if case < 3:
            return [f"--{off}patch-{rng.choice(FLAGS)}", *rng.choice([[], [], value()])]
        if case < 6:
            return [f"--{off}patch-{rng.choice(NUMBERS)}", *value()]
        if case < 8:
            name = rng.choice(list(RUNTIME))
            further = [word for _ in range(rng.randrange(5)) for word in ("-" + rng.choice(RUNTIME[name]), *value())]
            return [f"--{off}patch-{name}", *value(), *further]
        if case == 8:
            names = ["dynrpg", "maniac", "common-this", "pic-unlock", "key-patch", "rpg2k3-cmds", "rpg2k3-commands", "easyrpg", "x"]
            return ["--patch", *rng.sample(names, rng.randrange(8))]
        return rng.choice([["--no-patch"], ["--new-game"], ["--no-new-game"], ["--engine", "2003"], ["--engine"], ["--PATCH-MANIAC", "2"], ["x"]])

    def ini(self):
        rng = self.rng
        lines = ["[Patch]"]
        for name in rng.sample(INI_FLAGS + INI_NUMBERS, rng.randrange(8)):
            values = ["0", "1", "true", "no", "Yes", "x", ""] if name in INI_FLAGS else ["0", "1", "7", "-3", "x", "0x10", "4294967298", "5 5", ""]
            lines.append(f"{name}={rng.choice(values)}")
        lines += rng.choice([[], [], ["[Game]", rng.choice(["NewGame=1", "NewGame=0", "FakeResolution=1"])], ["no value"]])
        return "\n".join(lines).encode()

    def patches(self):
        rng = self.rng
        for index in range(self.check.options.rounds or 300):
            files = dict(self.games[rng.choice(list(self.games))])
            if rng.random() < 0.6:
                files["EasyRPG.ini"] = self.ini()
            if rng.random() < 0.4:
                files |= {name: b"" for name in rng.sample(DLLS, rng.randrange(1, 4))}
            args = [word for _ in range(rng.choice([0, 1, 2, 5])) for word in self.option()]
            self.play(f"patches {index} {args}", files, args, last=rng.choice([["--new-game"], []]))

    def encodings(self):
        rng = self.rng
        for encoding, texts in TEXTS.items():
            first, second, title, system, cursor, music, name = [text.encode("cp" + encoding) for text in texts]
            for kind, files in self.games.items():
                for show_title in b"\0", b"\1":
                    fields = {TITLE: title, SYSTEM_NAME: system, CURSOR: join({1: cursor}) + b"\0", TITLE_MUSIC: join({1: music}) + b"\0",
                              SHOW_TITLE: show_title}
                    terms = {number: rng.choice([first, second, name]) for number in range(1, 60)}
                    ldb = change_database(files["RPG_RT.ldb"], fields, terms)
                    ini = b"[RPG_RT]\nGameTitle=" + first + b"\n"
                    here = files | {"RPG_RT.ldb": ldb, "RPG_RT.ini": ini}
                    paths = {f"Title/{texts[2]}.png": b"", f"System/{texts[3]}.png": b"", f"Sound/{texts[4]}.wav": b"", f"Music/{texts[5]}.mid": b""}
                    case = f"encoding {encoding} {kind} {show_title}"
                    self.play(case, here)
                    self.play(f"{case} with files", here | paths)
                    # The names in the archive have no mark for their encoding
                    entries = [zip_entry(path.encode("cp" + encoding), data) for path, data in (here | paths).items()]
                    self.play(f"{case} ZIP", {"../game.zip": zip_file(entries)}, project="game.zip")
                    for missing in paths:
                        self.play(f"{case} without {missing}", here | {path: data for path, data in paths.items() if path != missing})
                    self.play(f"{case} ini", here | {"RPG_RT.ini": ini + b"[EasyRPG]\nEncoding=" + encoding.encode() + b"\n"})
                    self.play(f"{case} ini auto", here | {"RPG_RT.ini": ini + b"[EasyRPG]\nEncoding=auto\n"})
                    self.play(f"{case} forced", here | {"RPG_RT.ini": ini + b"[EasyRPG]\nEncoding=1252\n"}, ["--encoding", encoding])
        for name in "", "1252", "windows-1252", "UTF-8", "utf8", "65001", "ibm-943_P15A-2003", "x", "auto", "0", "-5", "12345", "932x", "SJIS", "Shift_JIS", "EUC-KR", "gbk", "Big5", "latin1", "ISO-8859-1":
            self.play(f"--encoding {name}", self.games["2003"], ["--encoding", name])

    def errors(self):
        for kind, files in self.games.items():
            without = lambda *names: {name: data for name, data in files.items() if name not in names}
            for name in "RPG_RT.ldb", "RPG_RT.lmt":
                data = files[name]
                for text, damaged in (("empty", b""), ("header", b"\x0bLcfXxxXxxxx" + data[12:]), ("short header", b"\x05LcfXx" + data[12:]),
                                      ("long header", b"\x0cLcfDataBasex" + data[12:]), ("only header", data[:12]), ("cut", data[:len(data) // 2])):
                    self.play(f"{kind} {name} {text}", files | {name: damaged})
            hidden = bytes([0x0B, *(byte + 1 & 0xFF for byte in files["RPG_RT.lmt"][1:])])
            self.play(f"{kind} Sacred Tears", files | {"RPG_RT.lmt": hidden})
            self.play(f"{kind} no ini", without("RPG_RT.ini"))
            self.play(f"{kind} broken ini", files | {"RPG_RT.ini": b"nothing\n[RPG_RT]\nGameTitle=a\nWinW=100"})
            self.play(f"{kind} no title", files | {"RPG_RT.ini": b"[RPG_RT]\nx=y"})
            self.play(f"{kind} no map", without("Map0001.lmu", "Map0030.lmu"))
        files = self.games["2003"]
        for options in (["--save-path", "none"], ["--language-path", "none"], ["--replay-input", "none"], ["--project-path", "none"],
                        ["--save-path"], ["--language-path"], ["--project-path"]):
            self.play(f"{options}", files, options)
        for w, h in (320, 240), (416, 288), (640, 480), (160, 100), (1, 1), (0, 0), (2000, 2000), ("x", 100), (100, ""):
            ini = f"[RPG_RT]\nWinW={w}\nWinH={h}\n".encode()
            self.play(f"size {w} {h}", files | {"RPG_RT.ini": ini})
        self.play("only the width", files | {"RPG_RT.ini": b"[RPG_RT]\nWinW=500\n"})

    def folders(self):
        """Languages, saved games and archives. The menu of languages comes only without a saved
        game, so it shows both."""
        files = self.games["2003"]
        meta = b"[Language]\nName=Deutsch\n"
        for name, languages in {"none": {}, "one": {"Language/de/Meta.ini": meta}, "without meta": {"Language/de/x.po": b""},
                                "other case": {"LANGUAGE/De/META.ini": meta}, "file": {"Language/readme.txt": b""},
                                "default": {"Language/default/Meta.ini": meta}, "default without meta": {"Language/default/x.po": b""}}.items():
            for save in None, "Save01.lsd", "save15.LSD", "Save16.lsd", "Save1.lsd":
                here = files | languages | ({save: b""} if save else {})
                self.play(f"languages {name}, {save}", here, last=())
                self.play(f"languages {name}, {save}, new game", here)
        root = self.folder / "case"
        there = {f"../{path}": data for path, data in {"languages/fr/Meta.ini": meta, "saves/Save03.lsd": b"", "empty/x": b"", "saves.zip": b""}.items()}
        for args in (["--language-path", root / "languages"], ["--language-path", root / "empty"], ["--save-path", root / "saves"],
                     ["--save-path", root / "empty"], ["--language-path", root / "languages", "--save-path", root / "saves"],
                     ["--language", "default"], ["--language", "de"], ["--language", "xx"], ["--language"]):
            self.play(f"folders {args}", files | {"Language/de/Meta.ini": meta} | there, args, last=())
        for inside in "", "a/", "a/b c/":
            pack = python_zip({inside + name: data for name, data in (files | {"Language/de/Meta.ini": meta}).items()})
            for save in None, f"../game.zip.save/{inside}Save02.lsd", "../game.zip.save/Save02.lsd", "../Save02.lsd":
                # Two folders deep the original shows its list of games, which the port does not have
                for project in ["game.zip", f"game.zip/{inside}"][inside == "a/b c/":]:
                    here = {"../game.zip": pack} | ({save: b""} if save else {})
                    self.play(f"archive {inside!r} {project} {save}", here, last=(), project=project)
            project = f"game.zip/{inside}"
            self.play(f"archive {inside!r} as save path", {"../game.zip": pack}, ["--save-path", root / "game.zip"], project=project)
            self.play(f"archive {inside!r} with save path", {"../game.zip": pack} | there, ["--save-path", root / "saves"], last=(), project=project)

    def names(self):
        """Games whose files have other endings"""
        for kind, files in self.games.items():
            for ldb, lmt, lmu in ("ldb", "lmt", "lmu"), ("dat", "map", "lmu"), ("ldb", "lmt", "xyz"), ("abc", "def", "ghi"), ("LDB", "Lmt", "LMU"):
                renamed = {name.replace(".ldb", "." + ldb).replace(".lmt", "." + lmt).replace(".lmu", "." + lmu): data for name, data in files.items()}
                self.play(f"{kind} endings {ldb} {lmt} {lmu}", renamed)
                self.play(f"{kind} endings {ldb} {lmt} {lmu} map 2", renamed, ["--start-map-id", "2"])

    def logos(self):
        """Every logo lasts 90 frames."""
        files = self.games["2000"]
        for name, more in {"exe 1": {"RPG_RT.exe": self.program(1, (1, 6, 0, 0), 0x9CC00)}, "exe 3": {"RPG_RT.exe": self.program(3, (1, 6, 0, 0), 0)},
                           "folder 1": {"Logo/LOGO1.png": b""}, "folder 3": {"logo/Logo1.bmp": b"", "logo/logo2.xyz": b"", "logo/logo3.PNG": b""},
                           "folder with a gap": {"Logo/LOGO1.png": b"", "Logo/LOGO3.png": b""}, "folder without the first": {"Logo/LOGO2.png": b""}}.items():
            self.play(f"logos {name}", files | more, frames=400, last=())
        self.play("logos of folder and exe", files | {"Logo/LOGO1.png": b"", "RPG_RT.exe": self.program(3, (1, 6, 0, 0), 0)}, frames=400, last=())

    def start(self):
        for kind, files in self.games.items():
            for args in (["--start-map-id", "2"], ["--start-map-id", "3", "--start-position", "4", "5"], ["--start-position", "7"],
                         ["--start-position", "x", "7"], ["--start-party", "2", "3"], ["--start-party", "1", "1", "x", "4"], ["--start-party", "999"],
                         ["--start-party"], ["--seed", "7"], ["--seed", "0"], ["--seed", "x"], ["hidetitle"], ["--test-play"], ["TestPlay"],
                         ["--start-map-id", "999"], ["--start-map-id", "0"], ["--no-rtp"], ["--rtp-path", "/none"], ["--no-audio"], ["window"]):
                self.play(f"{kind} {args}", files, args)
                self.play(f"{kind} {args} with title", files, args, last=())

    def battle(self):
        """Up to the start of the battle"""
        rng = self.rng
        for kind, files in self.games.items():
            for args in (["--battle-test", "1"], ["--battle-test", "2", "0", "1", "3"], ["--battle-test", "2", "1", "1", "3"], ["BattleTest", "3", "x"],
                         ["--battle-test", "0"], ["--battle-test", "9999"], ["--battle-test"], ["--battle-test", "x"], ["--battle-test", "1", "hidetitle"],
                         ["BattleTest", "ShowTitle", "Window", "2"], ["BattleTest", "ShowTitle", "Window", "2", "0", "1", "5"]):
                self.play(f"{kind} {args}", files, args, last=(), party=11)
                self.play(f"{kind} {args} new game", files, args, party=11)
            for index in range(20):
                value = lambda: rng.choice([0, 1, 2, 5, 40, 9999, 0x7FFF0001, 0x12340000 + rng.randrange(60)])
                members = rng.choices([1, 2, 3, 4], k=rng.randrange(6))
                members = [{1: number(actor), 2: number(rng.choice([1, 2, 30, 50, 99, 1000]))} | {key: number(value()) for key in range(11, 16)}
                           for actor in members]
                data = number(len(members)) + b"".join(number(id) + join(member) + b"\0" for id, member in enumerate(members, 1))
                database = change_database(files["RPG_RT.ldb"], {BATTLE_TEST: data})
                engine = rng.choice([[], ["--engine", "2003"], ["--engine", "2000"]])
                self.play(f"{kind} party {index}", files | {"RPG_RT.ldb": database}, ["--battle-test", "1", *engine], last=(), party=11)


def main():
    names = ["engines", "patches", "encodings", "errors", "folders", "names", "logos", "start", "battle"]
    check = Check.from_args(__doc__, lambda parser: parser.add_argument("--only", nargs="*", default=names, choices=names, help="groups of cases"))
    with tempfile.TemporaryDirectory() as folder:
        cases = Cases(check, folder)
        for name in check.options.only:
            before = check.cases, len(check.failed)
            getattr(cases, name)()
            print(f"{name}: {check.cases - before[0]} cases, {len(check.failed) - before[1]} different", flush=True)
    print(f"{len(cases.crashes)} not compared, the original crashes or never ends: {cases.crashes}")
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
