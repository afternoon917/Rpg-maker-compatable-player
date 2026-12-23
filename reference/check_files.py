"""Compares the search for files in folders and archives with the original.

Everything is packed into a temporary folder by this script. Damaged archives and
names for which the original crashes or never ends are counted, but not compared; the
port must handle them. With --lzh other archives are compared as well, for example the
ones in test/archives of the source of Lhasa. Only these have the methods -pm1- and
-pm2-.

The port reads the headers of LZH like Lhasa 0.6. If the driver of the original is
linked to an older version, random headers only show that the port handles them.
"""
import random
import resource
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

from archives import (LZH_METHODS, lzh_entry, lzh_file, python_zip, random_deflate_data, random_lzh_entry, random_lzh_file,
                      tar_entry, tar_file, zip_entry, zip_file)
from checklib import Check

GAMES = ["TestGame-2000", "TestGame-2003", "TestGame-EasyRPG", "TestGame-Maniac", "TestGame-PowerMode2003"]
KINDS = ["image", "music", "sound", "font", "file", "open-image", "open-music", "open-sound", "open-font", "open-text"]
ENDINGS = [".bmp", ".png", ".xyz", ".wav", ".ogg", ".mp3", ".mid", ".txt", ".ttf", ".csv", ".lmu", ""]
# The second byte of some of these characters is a back slash or a letter in code page 932.
JAPANESE = {
    "Picture/タイトル.png": b"title", "Picture/ソ表能.bmp": b"back slashes", "Music/戦闘１.mid": b"battle",
    "Sound/ｶｰｿﾙ.wav": b"half width", "主人公/アーク.txt": b"folder", "Panorama/ァソゼポ/ソ.png": b"both",
}
KOREAN = {
    "Picture/제목.png": b"title", "Music/전투１.mid": b"battle", "주인공/한글 이름.txt": b"folder", "Sound/똠방각하.wav": b"more",
}


# ---- queries ----

def change(rng, name):
    """Another way to write a path, sometimes a wrong one."""
    parts = name.split("/")
    for _ in range(rng.randrange(4)):
        at = rng.randrange(len(parts))
        parts[at] = rng.choice([
            str.upper, str.lower, str.title, str.swapcase,
            lambda s: "".join(chr(ord(c) + 0xfee0) if "!" <= c <= "~" else c for c in s),
            lambda s: s.rpartition(".")[0] or s,
            lambda s: (s.rpartition(".")[0] or s) + rng.choice(ENDINGS),
            lambda s: "./" + s, lambda s: "/" + s, lambda s: "x/../" + s, lambda s: s + rng.choice([" ", ".", "/", "\\", "~"]),
        ])(parts[at])
    return "".join(p + rng.choice(["/", "/", "\\"]) for p in parts[:-1]) + parts[-1]


def lookups(rng, names, count):
    """Queries for `files find`, most of them with an answer."""
    lines = []
    for _ in range(count):
        name = rng.choice(names)
        kind = rng.choice(KINDS)
        folder, _, base = name.rpartition("/")
        if kind != "file" and rng.random() < 0.8:
            base = base.rpartition(".")[0] or base
        if rng.random() < 0.7:
            base = change(rng, base)
        if folder and rng.random() < 0.4:
            folder = change(rng, folder)
        lines.append(f"{kind}\t{folder}\t{base}")
    return lines


def has_name(path):
    """The original reads outside of a list if a path has no name in it."""
    return any(p not in ("", ".") for p in path.rpartition("://")[2].replace("\\", "/").split("/"))


def enters(paths):
    """Queries for folders in an archive. The original reads outside of a list, too, if
    the folder exists but the path is written with empty parts or dots."""
    return [f"enter\t\t{path}" for path in paths if not {"", ".", ".."} & set(path.replace("\\", "/").split("/"))]


def encode(lines):
    return "".join(line + "\n" for line in lines).encode("utf-8", "surrogateescape")


def is_broken(output):
    """Whether names in it are no valid text. The port shows these in another way: ICU
    writes the byte 1A for some broken characters."""
    return b"\x1a" in output or output.decode("utf-8", "ignore").encode() != output


class Files:
    """The commands of `headless files` for both programs. Without `encoding` they
    detect it."""

    def __init__(self, check, temp):
        self.check, self.temp = check, temp
        self.rng = random.Random(check.options.seed)
        self.count = 0
        self.ended = {"same": 0, "original crashed": 0, "different": 0}
        self.old_lhasa = False

    def shuffled(self, lines):
        return self.rng.sample(lines, len(lines))

    def write(self, data, ending=".zip"):
        self.count += 1
        path = self.temp / f"a{self.count}{ending}"
        path.write_bytes(data)
        return path

    def ask(self, name, command, path, lines=(), encoding=None):
        args = ["files", command, path] + (["--encoding", encoding] if encoding else [])
        return self.check.same(f"{name}: {command}", args, encode(lines))

    def all(self, name, path, names, encoding=None):
        """Lists, reads and searches everything."""
        names = list(names)
        self.ask(name, "list", path, encoding=encoding)
        self.ask(name, "read", path, names + ["missing", "", "Picture"], encoding)
        self.ask(name, "find", path, lookups(self.rng, names, 300), encoding)

    def careful(self, name, command, path, lines=(), encoding=None, allowed="nothing"):
        """Like `ask` for cases that can end the original. The port must always give a
        result. Allowed differences: "nothing"; "refuse", the port refuses files that the
        original reads; "all". Names that are no valid text are always allowed."""
        def limit():
            resource.setrlimit(resource.RLIMIT_AS, (1 << 30, 1 << 30))
            resource.setrlimit(resource.RLIMIT_CPU, (1, 1))
            resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        args = ["files", command, str(path)] + (["--encoding", encoding] if encoding else [])
        done = [subprocess.run([program, *args], input=encode(lines), capture_output=True, preexec_fn=limit)
                for program in (self.check.cpp, self.check.rust)]
        a, b = [(d.returncode, d.stdout) for d in done]
        if b[0] not in (0, 1):
            self.check.record(f"{name}: {command} ends the port", (0, b""), b, b"", done[1].stderr)
        elif a[0] not in (0, 1):
            self.ended["original crashed"] += 1
            if self.check.options.show:
                print(f"crash {name}: {command} {path}: exit {a[0]}, {done[0].stderr[-200:]}")
        elif a == b:
            self.ended["same"] += 1
            self.check.cases += 1
        elif not (allowed == "all" or command == "list" and is_broken(a[1]) or command == "read" and allowed == "refuse" and all(
                x == y or y == b"-" for x, y in zip(a[1].splitlines(), b[1].splitlines()))):
            self.check.record(f"{name}: {command}", a, b, done[0].stderr, done[1].stderr)
        else:
            self.ended["different"] += 1
            if self.check.options.show:
                pairs = zip(a[1].splitlines(), b[1].splitlines())
                first = next(((x, y) for x, y in pairs if x != y), "one is longer")
                print(f"damaged {name} {command} {path}: exit {a[0]} / {b[0]}, {first}")


def read_game(folder):
    return {str(p.relative_to(folder)): p.read_bytes() for p in sorted(folder.rglob("*")) if p.is_file()}


# ---- the cases ----

def check_games(run, data):
    for game in GAMES:
        folder = data / game
        files = read_game(folder)
        run.all(game, folder, files)
        run.ask(game, "project", folder)
        path = run.write(python_zip(files, zipfile.ZIP_STORED))
        run.all(game + " stored", path, files)
        path = run.write(python_zip(files, folder=game + "/", folders=True, comment=b"PK\5\6 comment"), ".ZIP")
        run.all(game + " deflated in a folder", path, files)
        run.ask(game + " deflated in a folder", "project", path)
        for level, method in enumerate([b"-lh0-", b"-lh5-", b"-lh6-", b"-lh7-"]):
            some = {n: d for n, d in files.items() if len(d) < 60000 or method == b"-lh0-"}
            path = run.write(lzh_file(some, level=level, method=method), ".lzh")
            run.all(f"{game} {method.decode()} level {level}", path, some)
        run.ask(game + " LZH", "project", path)
        path = run.write(tar_file(tar_entry(n.encode(), d) for n, d in files.items()), ".tar")
        run.all(game + " TAR", path, files)
        run.ask(game + " TAR", "project", path)


def check_names(run):
    """Names that are not ASCII, and the encodings of archives."""
    for page, files in [("932", JAPANESE), ("949", KOREAN)]:
        folder = run.temp / f"names{page}"
        for name, data in files.items():
            (folder / name).parent.mkdir(parents=True, exist_ok=True)
            (folder / name).write_bytes(data)
        run.all(f"names {page} folder", folder, files)
        path = run.write(python_zip(files))
        run.all(f"names {page} marked as UTF-8", path, files)
        run.all(f"names {page} marked as UTF-8, with an encoding", path, files, page)
        codec = "cp" + page
        path = run.write(zip_file([zip_entry(n.encode(codec), d) for n, d in files.items()], comment=b"x" * 65535))
        # 7-Zip writes names with the code page 437, so these are found, too.
        western = [n.encode(codec).replace(b"\\", b"/").decode("cp437") for n in files]
        run.all(f"names {page} ZIP", path, list(files) + western, page)
        run.all(f"names {page} ZIP, detected", path, list(files) + western)
        for level in range(4):
            # Lhasa takes the second byte of some characters for a back slash in the
            # headers of level 0 and 1. The rest of the character is damaged text, which
            # is a matter of the part for encodings.
            some = {n: d for n, d in files.items() if level > 1 or b"\\" not in n.encode(codec)}
            path = run.write(lzh_file(some, codec, level=level, system=b"M"), ".lzh")
            run.all(f"names {page} LZH level {level}", path, some, page)
            run.all(f"names {page} LZH level {level}, detected", path, some)


def check_detection(run):
    """Encodings of names, also with few of them, in several folders and only partly marked."""
    words = {"932": "タイトル 画面 戦闘 音楽 主人公 町 森 海 城 魔王 剣 盾", "949": "제목 화면 전투 음악 주인공 마을 숲 바다 성 마왕 칼",
             "1252": "Übersicht Größe Schläge Façade Straße Tür Mädchen Wälder Höhle König", "1251": "Заставка Битва Город Лес Море Замок Герой Меч",
             "936": "标题 画面 战斗 音乐 主角 村庄 森林 大海 城堡 魔王"}
    for page, text in words.items():
        codec, text = "cp" + page, text.split()
        for number in range(40):
            count = run.rng.choice([1, 2, 4, 9, 10, 11, 25])
            names = {run.rng.choice(["", "Music/", "Pic/" + run.rng.choice(text) + "/"]) + "".join(run.rng.sample(text, run.rng.choice([1, 1, 2, 3])))
                     + run.rng.choice(["", "1", ".png", ".wav"]) for _ in range(count)} | {"RPG_RT.ldb"}
            names = [name for name in sorted(names) if b"\\" not in name.encode(codec)]
            run.rng.shuffle(names)
            entries = [zip_entry(name.encode(codec), b"x") if run.rng.random() < 0.8 else zip_entry(name.encode(), b"x", flags=0x800) for name in names]
            run.ask(f"detection {page} {number} ZIP", "list", run.write(zip_file(entries)))
            level = run.rng.randrange(4)
            run.ask(f"detection {page} {number} LZH", "list", run.write(lzh_file({name: b"x" for name in names}, codec, level=level, system=b"M"), ".lzh"))


def check_usage(run):
    (run.temp / "empty").mkdir()
    for args in [[], ["list"], ["bad", run.temp], ["list", run.temp, "--encoding"], ["list", run.temp, "--encoding", "none"],
                 ["list", run.temp / "missing"], ["list", ""], ["list", run.temp / "empty"], ["project", run.temp / "empty"]]:
        run.check.same(f"usage {args}", ["files", *args])


def check_paths(run, rounds):
    """Functions for paths, with the parts that have a meaning somewhere."""
    parts = ["a", "Bc", ".", "..", "", "...", "C:", ":", "ns://", "x.png", "é", "タ", "a b", "*", "?"]
    lines = []
    for _ in range(rounds):
        make = lambda: run.rng.choice(["", "/", "\\", ""]) + "".join(
            run.rng.choice(parts) + run.rng.choice(["/", "/", "\\", ""]) for _ in range(run.rng.randrange(6)))
        path = make()
        if has_name(path):
            lines.append(f"prefixes\t\t{path}")
        lines += [f"canonical\t\t{make()}", f"split\t\t{make()}", f"join\t{make()}\t{make()}"]
    run.ask("paths", "find", run.temp, lines)


def check_trees(run, rounds):
    """Random folders: names that are the same without case, patterns, nested folders."""
    # With over 16 names in a folder the order of equal ones is not defined.
    pool = ["a", "A", "Ab", "aB", "AB.png", "ab.PNG", "c.bmp", "ｃ.bmp", "x?z", "xyz", "*", ".data", "data", "é", "É", "e\u0301"]
    for number in range(rounds):
        names, top = set(), run.temp / f"tree{number}" / "Game"
        for _ in range(run.rng.randrange(1, 40)):
            names.add("/".join(run.rng.choice(pool) for _ in range(run.rng.randrange(1, 4))))
        names = sorted(n for n in names if not any(o.startswith(n + "/") for o in names))
        for name in names:
            (top / name).parent.mkdir(parents=True, exist_ok=True)
            (top / name).write_bytes(name.encode())
        lines = lookups(run.rng, names, 100)
        for _ in range(100):
            name = change(run.rng, run.rng.choice(names))
            at = run.rng.randrange(len(name))
            name = run.rng.choice([name[:at] + "?" + name[at + 1:], name[:at] + "*", "*" + name[at:], name])
            lines.append(f"pattern\t\t{name}")
        folders = [change(run.rng, run.rng.choice(names).rpartition("/")[0]) for _ in range(20)]
        run.ask(f"tree {number}", "list", top)
        run.ask(f"tree {number}", "find", top, run.shuffled(lines + [f"enter\t\t{f}" for f in folders if has_name(f)]))
        lines = run.shuffled(lines + enters(folders))
        if len({n.lower() for n in names}) == len(names):
            for data, ending, encoding in [(python_zip({n: n.encode() for n in names}), ".zip", None),
                                           (lzh_file({n: n.encode() for n in names}, "utf-8"), ".lzh", "UTF-8")]:
                path = run.write(data, ending)
                run.ask(f"tree {number} {ending}", "list", path, encoding=encoding)
                run.ask(f"tree {number} {ending}", "find", path, lines, encoding)


def check_cache(run, rounds):
    """Files and folders that appear and vanish are only seen after the cache was
    cleared. Each program gets its own folder."""
    names = ["Save01.lsd", "Sub/a.png", "Sub/b.png", "Sub/Deep/c.txt", "New/d.txt", "Late/e.txt", "Late/Deep/f.txt"]
    old = names[:5:2]
    for number in range(rounds):
        plan, late = [], ["Late", "Late/Deep"]
        for _ in range(60):
            name = run.rng.choice(names)
            folder = name.rpartition("/")[0]
            plan.append(run.rng.choice([
                ("create", "", name), ("remove", "", name), ("file", "", name.upper()), ("file", "", name),
                ("clear", folder, ""), ("clear", folder.upper(), ""), ("clear", "", ""), ("file", folder, "none")]))
            if late and run.rng.random() < 0.1:
                plan.append(("mkdir", "", late.pop(0)))
        # A part of the cache is only cleared if the path has no capitals.
        game = run.rng.choice(["Game", "game"])
        results = []
        for side, program in enumerate([run.check.cpp, run.check.rust]):
            top = run.temp / f"cache{number}" / str(side) / game
            for folder in ["Sub/Deep", "New"]:
                (top / folder).mkdir(parents=True)
            for name in old:
                (top / name).write_text("old")
            present, lines = {"", "Sub", "Sub/Deep", "New", *old}, []
            for kind, folder, name in plan:
                if kind in ("create", "remove", "mkdir"):
                    if (name in present) == (kind != "remove") or name.rpartition("/")[0] not in present:
                        continue
                    present ^= {name}
                    name = top / name
                lines.append(f"{kind}\t{folder}\t{name}")
            results.append(run.check.run(program, ["files", "find", top], encode(lines)))
        a, b = results
        run.check.record(f"cache {number}", a[:2], b[:2], a[2], b[2])


def check_projects(run):
    """Every kind of project, and the files that decide about it."""
    def folder(name, files):
        for file, size in files.items():
            path = run.temp / "projects" / name / file
            path.parent.mkdir(parents=True, exist_ok=True)
            with open(path, "wb") as out:
                out.truncate(size)
    known = {"RPG_RT.LDB": 9, "rpg_rt.lmt": 5}
    folder("2k", known)
    folder("easyrpg", {"EASY_RT.edb": 1, "easy_rt.EMT": 1})
    folder("half", {"RPG_RT.ldb": 1, "EASY_RT.emt": 1})
    folder("renamed", {"RPG_RT.xxx": 100, "RPG_RT.yyy": 9, "RPG_RT.exe": 7, "RPG_RT.ini": 7})
    folder("renamed2", {"RPG_RT.xxx": 9, "RPG_RT.yyy": 9})
    folder("renamed3", {"RPG_RT.xxx": 9, "RPG_RT.yyy": 90, "RPG_RT.zzz": 1})
    folder("renamed4", {"RPG_RT.xxx": 9, "RPG_RT.yyyy": 90, "RPG_RT.zzz/a": 1})
    folder("xp", {"rgss102E.dll": 1})
    folder("xp-not", {"RGSS10E.dll": 1})
    folder("vx", {"RGSS202J.dll": 1})
    folder("ace", {"system/RGSS301.dll": 1})
    folder("mv", {"nw.dll": 1})
    folder("wolf", {"GuruGuruSMF4.dll": 1})
    folder("encrypted", {"RPG_RT.rs1": 1})
    folder("95", {"SWNAME.DAT": 1, "Game.rpg": 1})
    folder("sim95", {"SWNAME.DAT": 1, "GEOLOGY.DAT": 1, "Game.RPG": 1})
    folder("95-not", {"SWNAME.DAT": 1})
    folder("maps", known | {f"Map000{i}.abc": 1 for i in range(4)} | {f"Map001{i}.def": 1 for i in range(5)})
    folder("maps2", known | {f"Map000{i}.lmu": 1 for i in range(4)} | {"Map0005.lmu/x": 1, "Map00.lmu": 1})
    for size in [735000, 735001, 927000, 927001]:
        folder(f"exe{size}", known | {"RPG_RT.exe": size})
    folder("mp3", known | {"Music/a.MP3": 1, "RPG_RT.exe": 1})
    folder("mp3-official", known | {"Music/a.MP3": 1, "RPG_RT.exe": 1, "harmony.dll": 473600})
    folder("mp3-patch", known | {"Music/a.MP3": 1, "RPG_RT.exe": 1, "harmony.dll": 473601})
    folder("mp3-folder", known | {"Music/a.mp3/x": 1, "RPG_RT.exe": 1})
    for number in range(8):
        folder(f"many/{number}/Game", known)
    folder("many/1/2/3/4/5", known)
    folder("deep/1/2", known)
    folder("deep/1/3/4", known)
    folder("deep/xp", {"RGSS102E.dll": 1})
    projects = run.temp / "projects"
    game = {n: bytes(s) for n, s in known.items()}
    (projects / "deep" / "packed.zip").write_bytes(python_zip(game, folder="Game/"))
    # The original looks for this one in the folder above.
    (projects / "deep" / "1" / "inner.zip").write_bytes(python_zip(game))
    (projects / "deep" / "1" / "packed.zip").write_bytes(python_zip(game))
    for name, count in [("one", 1), ("two", 2)]:
        for number in range(count):
            path = projects / name / f"{number}.easyrpg"
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(python_zip(game))
    folder("unpacked/Game.easyrpg", known)
    folder("broken", {"x.easyrpg": 1000})
    folder("empty archive", {"x.easyrpg": 10})
    folder("empty archive with a game", known | {"x.easyrpg": 10})
    (projects / "wrong").mkdir()
    (projects / "wrong" / "x.easyrpg").write_bytes(python_zip({"a": b""}))
    for path in [projects, *sorted(p for p in projects.iterdir())]:
        run.ask(f"project {path.name}", "project", path)


def check_nested(run):
    """Archives in archives, and paths that go into them."""
    game = {"RPG_RT.ldb": b"ldb", "RPG_RT.lmt": b"lmt", "Picture/Title.png": b"title"}
    zipped, packed = python_zip(game), lzh_file(game, method=b"-lh5-")
    outer = {
        "Games/One/RPG_RT.ldb": b"1", "Games/One/RPG_RT.lmt": b"1", "two.zip": zipped, "Games/three.LZH": packed,
        "four.easyrpg": python_zip(game, folder="Game/"), "text.zip": b"nothing", "Games/five.tar": zipped, "Games/six.zip": packed,
        "Games/eight.tar": tar_file(tar_entry(b"Game/" + n.encode(), d) for n, d in game.items()), "long.zip": b"nothing" * 99,
        "seven.lzh": zipped, "Only/Folder/a": b"a",
    }
    paths = ["", "/", "/.", "/Games", "/games", "/Games/", "/Games/One", "/Games/One/x", "/two.zip", "/TWO.zip", "/two.zip/Picture",
             "/two.zip/Picture/Title.png", "/two.zip/none", "/two.zip/", "//two.zip//Picture/.", "/two.zip/../Games", "/Games/three.LZH",
             "/Games/three.LZH/Picture", "/four.easyrpg", "/four.easyrpg/Game", "/four.easyrpg/Game/Picture", "/text.zip", "/text.zip/a",
             "/Games/five.tar", "/Games/six.zip", "/Games/eight.tar", "/Games/eight.tar/Game/picture", "/seven.lzh", "/long.zip",
             "/none.zip", "/Only", "/Only/Folder", "/Only/Folder/a"]
    folder = run.temp / "nested"
    for name, data in outer.items():
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_bytes(data)
    (folder / "link.zip").symlink_to("two.zip")
    (folder / "folder-link").symlink_to("Games")
    (folder / "nowhere").symlink_to("none")
    again = python_zip({"deep/nested.zip": python_zip(outer), "deep/nested.lzh": lzh_file(outer)})
    tops = [folder, run.write(python_zip(outer)), run.write(lzh_file(outer, method=b"-lh5-", level=1), ".lzh")]
    top = run.write(again)
    tops += [top / "deep" / "nested.zip", top / "deep" / "nested.lzh"]
    lines = lookups(run.rng, [*game, *outer], 60) + enters(p.strip("/") for p in paths)
    reads = ["two.zip", "link.zip", "folder-link", "folder-link/One/RPG_RT.ldb", "nowhere", "Games", "", "a\0b", "\0", "\0a"]
    run.ask("nested, links", "read", folder, reads)
    lines_with_zero = [f"{kind}\t\t{name}" for name in reads for kind in ("file", "open-text", "enter", "clear")]
    run.ask("nested, zero bytes", "find", folder, lines_with_zero)
    for top in tops:
        for path in paths + ["/link.zip", "/folder-link", "/folder-link/One", "/nowhere"]:
            name = f"nested {top.relative_to(run.temp)}{path}"
            run.ask(name, "list", f"{top}{path}")
            run.ask(name, "find", f"{top}{path}", lines)


def check_odd_zips(run):
    text = b"text " * 50
    entry = zip_entry
    names = [b"a.txt", b"A.TXT", b"Dir/b.txt", b"Dir\\c.txt", b"Dir/", b"Dir", b"./d.txt", b".data/e.txt", b"data/f.txt", b"g//h.txt",
             b"i/../j.txt", b"Empty/Folder/", b"Dir/b.txt", b"", b"k\0l", b"m/n/o/p", b"m\\n", b"m/n", b" ", b"C:x"]
    odd = [entry(n, b"%d" % i) for i, n in enumerate(names)]
    archives = {
        "names": zip_file(odd),
        "names backwards": zip_file(odd[::-1]),
        "extra": zip_file(odd, extra=b"extra field"),
        "end twice": zip_file(odd, comment=b"PK\5\6"),
        "end cut off": zip_file(odd)[:-7],
        "long comment": zip_file(odd, comment=bytes(65535)),
        "comment of 65500": zip_file(odd, comment=b"y" * 65500),
        "something in front": b"program" + zip_file(odd),
        "something in front, right offsets": zip_file(odd, before=b"program"),
        "empty": zip_file([]),
        "no directory": b"PK\5\6",
        "sizes": zip_file([
            entry(b"later", text, local=(0, 0)), entry(b"wrong size", text, local=(0, 7)), entry(b"wrong packed", text, local=(7, 0)),
            entry(b"zip64", text, size=0xffffffff, local=(0, 0)), entry(b"zip64 packed", text, stored=0xffffffff, local=(0, 0)),
            entry(b"too short", text, size=100), entry(b"too long", text, size=1000), entry(b"empty", b""), entry(b"empty stored", b"", 0),
            entry(b"packed empty", text, stored=0), entry(b"packed short", text, stored=5), entry(b"packed long", text, stored=100),
            entry(b"stored long", text, 0, size=300), entry(b"stored short", text, 0, size=3), entry(b"no data", b"", size=9, packed=b""),
        ]),
        "methods": zip_file([entry(b"%d" % m, text, m) for m in [0, 1, 6, 8, 9, 12, 14, 93, 98, 99]]),
        "flags": zip_file([entry(b"%d" % f, text, 8, f) for f in [0, 1, 8, 0x800, 0x2000, 0xffff]]),
    }
    reads = [n.decode().replace("\\", "/") for n in names if b"\0" not in n]
    reads += [n[0].decode() for a in ("later wrong size zip64".split(),) for n in [entry(b"later")]]
    reads += ["wrong size", "wrong packed", "zip64", "zip64 packed", "too short", "too long", "empty", "empty stored", "packed empty",
              "packed short", "packed long", "stored long", "stored short", "no data", *"0 1 6 8 9 12 14 93 98 99 2048 8192 65535".split()]
    for name, data in archives.items():
        path = run.write(data)
        for command, lines in [("list", []), ("read", reads), ("find", lookups(run.rng, reads, 100))]:
            run.ask(f"zip {name}", command, path, lines)
    for name in [b"/a", b"//b/c", b"C:/x", b"\\"]:
        path = run.write(zip_file([entry(b"z"), entry(name)]))
        run.careful(f"zip name {name}", "list", path, allowed="all" if name == b"C:/x" else "nothing")


def check_odd_lzhs(run):
    entry, text = lzh_entry, b"text " * 50
    archives = {
        "capitals": entry(b"DIR\\FILE.TXT", b"1", level=0) + entry(b"DIR/OTHER.TXT", b"2", level=1, system=b"M")
        + entry(b"DIR/THIRD.TXT", b"3", level=2, system=b"U") + entry(b"DIR/Mixed.TXT", b"4", level=2, system=b"2"),
        "folders": entry(b"dir/", b"", b"-lhd-") + entry(b"dir/a", b"1") + entry(b"DIR/", b"", b"-lhd-", 1) + entry(b"dir/a/b", b"2"),
        "same names": entry(b"dir/a", b"1") + entry(b"dir/a", b"22") + entry(b"dir", b"3"),
        "dots": entry(b"dir/../a", b"1") + entry(b"x/./b", b"2") + entry(b"x/y/../../c", b"3") + entry(b"x//d", b"4") + entry(b".x/e", b"5"),
        "back slash": entry(b"", b"1", more=[(1, b"a\\b")]) + entry(b"", b"2", more=[(1, b"c/d"), (2, b"e\\f")]),
        "back slash in a folder": entry(b"", b"", b"-lhd-", more=[(2, b"a\\\xffb\xff")]) + entry(b"", b"1", more=[(1, b"c"), (2, b"d\\e\xff")]),
        "two slashes": entry(b"", b"1", more=[(1, b"a"), (2, b"b\xff\xffc\xff")]) + entry(b"", b"", b"-lhd-", more=[(2, b"d\xff\xff")]),
        "checksum": b"".join(entry(b"dir/%d" % i, b"x", level=i, checksum=True) for i in (1, 2, 3)),
        "wrong checksum": entry(b"a", b"1") + entry(b"b", b"2", more=[(0, b"xx")]) + entry(b"c", b"3"),
        "no name": entry(b"a", b"1") + entry(b"", b"2") + entry(b"c", b"3"),
        "unix": entry(b"a", b"1", level=0, tail=b"U\0" + bytes(4) + b"\0\0" + bytes(4)) + entry(b"B", b"2", more=[(0x50, b"\xa4\x81")])
        + entry(b"UP", b"3", level=0, tail=b"U\0" + bytes(10)) + entry(b"UP2", b"3", level=0, tail=b"U\1" + bytes(10)),
        "links": entry(b"dir/a|b", b"", b"-lhd-", more=[(0x50, b"\xff\xa1")]) + entry(b"c", b"1"),
        "unknown extension": entry(b"a", b"1", more=[(0x7f, b"abc"), (0x41, bytes(24)), (0x3f, b"comment")]) + entry(b"b", b"2"),
        "methods": b"".join(entry(m[1:4], text, b"-lh0-").replace(b"-lh0-", m) for m in [b"-lh2-", b"-lh3-", b"-lh9-", b"-lz4-", b"-pm0-"])
        + entry(b"empty", b"", b"-lh0-").replace(b"-lh0-", b"-lh9-"),
        "sizes": entry(b"short", text, size=9) + entry(b"long", text, size=900) + entry(b"empty", b"", b"-lh5-")
        + entry(b"short5", text, b"-lh5-", size=9) + entry(b"last", text, size=9000),
        "program in front": b"MZ" + bytes(5000) + entry(b"a", b"1") + entry(b"b", b"2"),
        "program of LHA in front": b"MZ LHA-SFX -lh5- " + bytes(5000) + entry(b"a", b"1"),
        "text only": b"-lh5- is a method" * 9,
        "nothing": b"",
        "end missing": entry(b"a", text) + entry(b"b", text)[:-30],
    }
    names = ["a", "b", "c", "dir/a", "dir/1", "dir/2", "dir/3", "dir/a/b", "x/b", "x/d", ".x/e", "x/e", "a/b", "e/f/c_d", "UP", "up", "up2", "B",
             "dir/file.txt", "dir/other.txt", "DIR/THIRD.TXT", "DIR/Mixed.TXT", "lh2", "lh3", "lh9", "lz4", "pm0", "short", "long", "empty",
             "short5", "last", "__unknown", "dir"]
    # Lhasa 0.6 gives such a file a name, older versions stop there.
    run.old_lhasa = b"__unknown" not in run.check.run(run.check.cpp, ["files", "list", run.write(archives["no name"], ".lzh")])[1]
    for name, data in archives.items():
        path = run.write(data + b"\0", ".lzh")
        allowed = "all" if run.old_lhasa and name in ("no name", "program of LHA in front") else "nothing"
        for command, lines in [("list", []), ("read", names), ("find", lookups(run.rng, names, 60))]:
            run.careful(f"lzh {name}", command, path, lines, allowed=allowed)
    absolute = entry(b"a", b"1") + entry(b"", b"2", more=[(1, b"b"), (2, b"\xff")])
    run.careful("lzh absolute name", "list", run.write(absolute, ".lzh"))


def check_odd_tars(run):
    text, entry = b"text " * 200, tar_entry
    archives = {
        "folders": [entry(b"a/"), entry(b"b", kind=b"5"), entry(b"c/", kind=b"5"), entry(b"c/d/e.txt", text), entry(b"/f", b"6")],
        "folder replaced": [entry(b"a/b/c", b"1"), entry(b"a/d", b"2"), entry(b"a/b", kind=b"5"), entry(b"ab/c", b"3"), entry(b"ab", b"4")],
        "same names": [entry(b"a", b"1"), entry(b"a", b"22"), entry(b"A", b"333"), entry(b"a/", b"4"), entry(b"b", b"5")],
        "file as a folder": [entry(b"a", b"1"), entry(b"a/b/c", b"2")],
        "file as the last folder": [entry(b"a", b"1"), entry(b"a/b", b"2")],
        "absolute": [entry(b"a", b"1"), entry(b"/b/c", b"2")],
        "two slashes": [entry(b"a//b", b"1"), entry(b"c", b"2")],
        "odd names": [entry(b"./a", b"1"), entry(b"b/../c", b"2"), entry(b".d/e", b"3"), entry(b"f\\g", b"4"), entry(b"", b"5"), entry(b"h", b"6")],
        "long names": [entry(b"a" * 100, text), entry(b"b", b"1", folder=b"f/" * 77), entry(b"c", b"2", folder=b"d" * 155), entry(b"e", b"3", folder=b"f/")],
        "no name": [entry(b"", b"1")],
        "sizes": [entry(b"%d" % i, b"1" * 8, size=size) for i, size in enumerate([b"10", b"  10", b"0010 ", b"10 9", b"\t10", b"000000000010"])],
        "no size": [entry(b"a", size=b""), entry(b"b", size=b"    "), entry(b"c", kind=b"\0"), entry(b"d", b"4")],
        "empty blocks": [entry(b"a", text), bytes(512), entry(b"b", text), bytes(512)],
        "nothing": [],
    }
    archives |= {f"size {size}": [entry(b"a", b"1"), entry(b"b", b"2", size=size)] for size in [b"9", b"1x", b"x", b"1\t", b"\x80\0\1"]}
    archives |= {f"type {kind}": [entry(b"a", b"1"), entry(b"b", b"", kind)] for kind in [b"1", b"2", b"7", b"L", b"x", b"g", b"\xff"]}
    archives["folder with a size"] = [entry(b"a", b"1", b"5")]
    archives |= {f"magic {magic}": [entry(b"a", b"1", magic=magic)] for magic in [b"ustar  \0", b"ustar", b"USTAR", b""]}
    data = {name: tar_file(entries) for name, entries in archives.items()}
    some = [entry(b"dir/a", text), entry(b"empty"), entry(b"b", b"1")]
    data |= {f"end {len(end)}": tar_file(some, end) for end in [b"", bytes(1), bytes(512), bytes(1023), bytes(1025), b"x" * 511, b"x" * 512]}
    data |= {f"cut off at {at}": tar_file(some)[:at] for at in [0, 1, 511, 512, 513, 1511, 1512, 2047, 2048, 2560, 2561]}
    data |= {f"text of {size}": b"x" * size for size in [0, 1, 511, 512, 513]}
    names = ["dir/a", "empty", "b", "a", "empty", "A", "c", "ab", "ab/c", "a/d", "c/d/e.txt", "f", "h", ".d/e", "d/e", "a/", "a//b", "a/b", "f\\g",
             "0", "1", "2", "3", "4", "5", "d", "a" * 100, "f/" * 77 + "b", "d" * 155 + "c", "f/e", "none"]
    for name, archive in data.items():
        path = run.write(archive, ".tar")
        for command, lines in [("list", []), ("read", names), ("find", lookups(run.rng, names, 60))]:
            run.careful(f"tar {name}", command, path, lines)
        # Inside another archive the data is in the memory.
        path = run.write(python_zip({"x/a.tar": archive, "b": b""})) / "x" / "a.tar"
        run.careful(f"tar {name} in a ZIP", "read", path, names)


def check_outside(run):
    """Paths that leave the folder of the game."""
    top = run.temp / "outside"
    for name in ["Game/a.txt", "Other/a.txt", "Other/long name of a file.txt", "b.txt"]:
        (top / name).parent.mkdir(parents=True, exist_ok=True)
        (top / name).write_text(name)
    for name in ["../b.txt", "../Other/a.txt", "../Other/long name of a file.txt", "../../outside/b.txt", "../game/A.txt", "../" * 50 + "none"]:
        run.careful("outside", "find", top / "Game", [f"file\t\t{name}"])
        run.ask("outside", "read", top / "Game", [name])


def check_random_zips(run, rounds):
    """Random names, some of them in a code page, and random compressed data."""
    parts = ["a", "A", "Dir", "dir", "..", ".", "", " ", "x.png", "X.PNG", "b.", ".c", "x:", "~", "*", "?", "*a"]
    pages = {"932": ["ソ", "表", "ア", "ｱ"], "949": ["한", "글", "똠"], "1252": ["é", "Ä", "ß"], None: ["é", "タ", "한", "e\u0301"]}
    for number in range(rounds):
        page = run.rng.choice(list(pages))
        entries, names = [], []
        for index in range(run.rng.randrange(1, 14)):
            some = run.rng.choices(parts + 2 * pages[page], k=run.rng.randrange(1, 5))
            name = "".join(p + run.rng.choice(["/", "/", "/", "\\"]) for p in some[:-1]) + some[-1] + run.rng.choice([""] * 6 + ["/"])
            name = name.lstrip("/\\")
            if name.replace("\\", "/").startswith("x:/"):
                continue
            marked = page is None or run.rng.random() < 0.3
            raw = name.encode("utf-8" if marked else "cp" + page)
            entries.append(zip_entry(raw, b"%d" % index, run.rng.choice([0, 8]), 0x800 if marked else 0))
            names += [name] if marked else [name, raw.decode("cp437").replace("\\", "/")]
        path = run.write(zip_file(entries, extra=run.rng.choice([b"", b"xx"])))
        run.ask(f"random ZIP {number}", "list", path, encoding=page)
        run.ask(f"random ZIP {number}", "read", path, names, page)
        if names:
            lines = lookups(run.rng, names, 40) + [f"pattern\t\t{name[:-1]}?" for name in names]
            lines += enters(change(run.rng, name) for name in names)
            run.ask(f"random ZIP {number}", "find", path, lines, page)

        entries = []
        for index in range(30):
            packed, size = random_deflate_data(run.rng)
            size = max(size + run.rng.choice([0] * 8 + [-1, 1, 5]), 0)
            entries.append(zip_entry(b"%d" % index, packed=packed, size=size))
        run.ask(f"random deflate {number}", "read", run.write(zip_file(entries)), map(str, range(30)))


def check_random_lzhs(run, rounds):
    """Random compressed data, and headers in which only the checksums are right."""
    methods = [*LZH_METHODS, b"-lz5-", b"-lzs-", b"-lh1-"]
    for number in range(rounds):
        path = run.write(random_lzh_file(run.rng, methods, 20), ".lzh")
        run.ask(f"random LZH {number}", "read", path, map(str, range(20)))
    # A good entry at the end shows whether the headers before it have the right size.
    last = lzh_entry(b"last", b"end", level=0)
    for number in range(2 * rounds):
        encoding = run.rng.choice(["UTF-8", "UTF-8", "932"])
        level = run.rng.choice([0, 1, 1, 2, 2, 3])
        entries = [random_lzh_entry(run.rng, level, encoding == "932") for _ in range(run.rng.choice([1, 1, 2, 3]))]
        path = run.write(b"".join(entries) + last, ".lzh")
        allowed = "all" if run.old_lhasa else "nothing"
        run.careful(f"random headers {number}", "list", path, encoding=encoding, allowed=allowed)
        listed = run.check.run(run.check.rust, ["files", "list", path, "--encoding", encoding])[1].decode().splitlines()
        names = [line.split("\t", 2)[2] for line in listed if line.startswith("f\t")]
        run.careful(f"random headers {number}", "read", path, names, encoding, allowed)


def check_damaged(run, rounds):
    """Archives with wrong bytes, or cut off."""
    game = {"RPG_RT.ldb": bytes(range(256)) * 20, "Picture/Title.png": b"title " * 300, "Music/a.mid": b"", "b/c/d/e.txt": b"text"}
    whole = [
        (".zip", python_zip(game)), (".zip", python_zip(game, zipfile.ZIP_STORED)), (".lzh", lzh_file(game, level=0)),
        (".lzh", lzh_file(game, method=b"-lh5-", level=1)), (".lzh", lzh_file(game, method=b"-lh7-", level=2)),
        (".lzh", lzh_file(game, method=b"-lh6-", level=3)), (".tar", tar_file(tar_entry(n.encode(), d) for n, d in game.items())),
    ]
    for number in range(rounds):
        ending, data = run.rng.choice(whole)
        data = bytearray(data)
        for _ in range(run.rng.choice([1, 1, 1, 2, 5, 20])):
            if not data:
                break
            at = run.rng.randrange(len(data))
            how = run.rng.randrange(5)
            if how == 0:
                data[at] = run.rng.randrange(256)
            elif how == 1:
                data[at] ^= 1 << run.rng.randrange(8)
            elif how == 2:
                del data[at:at + run.rng.choice([1, 2, 100])]
            elif how == 3:
                data[at:at] = run.rng.randbytes(run.rng.choice([1, 2, 100]))
            elif run.rng.random() < 0.3:
                del data[at + 1:]
        path = run.write(data, ending)
        allowed = "nothing"
        if ending == ".lzh":
            # Lhasa unpacks data with codes that make no sense, the port refuses them.
            allowed = "all" if run.old_lhasa else "refuse"
        run.careful(f"damaged {number}", "list", path, (), "UTF-8", allowed)
        run.careful(f"damaged {number}", "read", path, list(game), "UTF-8", allowed)
        if not run.check.options.show:
            path.unlink()


def check_other_lzhs(run, folder):
    """Archives of other programs."""
    for source in sorted(p for p in Path(folder).rglob("*") if p.is_file()):
        path = run.write(source.read_bytes(), ".lzh")
        name = str(source.relative_to(folder))
        for encoding in ["UTF-8", "932"]:
            run.careful(name, "list", path, encoding=encoding)
        listed = run.check.run(run.check.rust, ["files", "list", path])[1].decode().splitlines()
        lines = [line.split("\t")[2] for line in listed if line.startswith("f\t")]
        # The method -lk7- of LHARK is missing in the port.
        run.careful(name, "read", path, lines, "UTF-8", "refuse" if name.startswith("lhark") else "nothing")


def options(parser):
    parser.add_argument("--lzh", help="folder with more LZH archives")
    parser.add_argument("--show", action="store_true", help="print differences in damaged archives")


def main():
    check = Check.from_args(__doc__, options)
    rounds = check.options.rounds
    temp = Path(tempfile.mkdtemp(prefix="files-"))
    try:
        run = Files(check, temp)
        check_detection(run)
        check_usage(run)
        check_paths(run, rounds or 2000)
        check_games(run, Path(check.options.data))
        check_names(run)
        check_projects(run)
        check_nested(run)
        check_trees(run, rounds or 40)
        check_cache(run, rounds or 40)
        check_outside(run)
        check_odd_zips(run)
        check_odd_lzhs(run)
        check_odd_tars(run)
        if check.options.lzh:
            check_other_lzhs(run, check.options.lzh)
        check_random_zips(run, rounds or 60)
        check_random_lzhs(run, rounds or 60)
        if run.old_lhasa:
            print("the driver uses an old Lhasa, random headers were not compared")
        print("odd archives:", ", ".join(f"{count} {what}" for what, count in run.ended.items()))
        run.ended = dict.fromkeys(run.ended, 0)
        check_damaged(run, rounds or 300)
        print("damaged archives:", ", ".join(f"{count} {what}" for what, count in run.ended.items()))
    finally:
        if not check.options.show:
            shutil.rmtree(temp)
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
