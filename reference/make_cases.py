#!/usr/bin/env python3
"""Writes the case list of the comparison with rust-anything (rust/app-cases).

  make_cases.py CASES.jsonl [--stage DIR [--testgame DIR --save FILE2000 FILE2003]
                                          [--lcf2xml PROGRAM]]

The case list comes from fixed seeds and needs no game data: running the script twice
gives the same bytes.

--stage DIR makes the folder that the cases read, for `app record --fresh`. DIR must be
`sample` in the root of the repository, the cases use this name. With --testgame (a
clone of EasyRPG TestGame) and --save (saved games of its 2000 and its 2003 game,
written by the original) the game files are taken from there and the archives are built
from them. Without the two the files of the last recording are copied
(rust/app-cases/files).

The cases of the command play run small random games (random_maps.py) that are packed
into one ZIP archive each. Only they need --lcf2xml (part of liblcf) to be made again;
without it the archives of the last recording are copied too. The programs that the
command exe reads and the sounds are written by this script.

How to record and replay is described in rust/app-cases/README.md.
"""
import argparse
import json
import random
import shutil
import struct
import sys
import tempfile
import unicodedata
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import archives  # noqa: E402
import battle_games  # noqa: E402
import check_detect  # noqa: E402
import check_exe  # noqa: E402
import check_files  # noqa: E402
import check_ops  # noqa: E402
import check_text  # noqa: E402
import random_maps  # noqa: E402
import scenarios  # noqa: E402
import sound_cases  # noqa: E402

FOLDER = "sample"
RECORDED = HERE.parent / "rust/app-cases/files" / FOLDER
MAPS = ["Map0001.lmu", "Map0003.lmu", "Map0004.lmu"]
GAME = f"{FOLDER}/game"
DATA = [f"{GAME}/RPG_RT.ldb", f"{GAME}/RPG_RT.lmt", *(f"{GAME}/{m}" for m in MAPS), f"{GAME}/Save01.lsd"]
DATA_2003 = [f"{FOLDER}/2003/RPG_RT.ldb", f"{FOLDER}/2003/Save01.lsd"]
# The parts of the database for 2003 that go into the sample: heroes, system, and what
# only 2003 has (battle commands, classes, battle animations). The whole file has 400 KB.
PARTS_2003 = [0x0b, 0x16, 0x1d, 0x1e, 0x20]
# Files that the search for files can find. Only their names matter, the content is made here.
ASSETS = ["Picture/Cloud.png", "Picture/Title Screen.bmp", "CharSet/Hero1.xyz", "Music/Battle 01.mid",
          "Music/Town.ogg", "Sound/Cursor.wav", "Font/Small.ttf", "Text/Notes.txt"]
GAME_NAMES = ["RPG_RT.ldb", "RPG_RT.lmt", "RPG_RT.ini", "Save01.lsd", *MAPS, *ASSETS]
# How the engine searches for the files in a folder
ASSET_KINDS = {"Picture": "image", "CharSet": "image", "Music": "music", "Sound": "sound", "Font": "font"}
# Files and their sizes that decide what kind of project a folder is. The large ones are
# the reason that these are in an archive.
PROJECT = {"RPG_RT.LDB": 9, "rpg_rt.lmt": 5}
PROJECTS = {
    "xp": {"rgss102E.dll": 1}, "vx": {"RGSS202J.dll": 1}, "ace": {"system/RGSS301.dll": 1}, "mv": {"nw.dll": 1},
    "wolf": {"GuruGuruSMF4.dll": 1}, "encrypted": {"RPG_RT.rs1": 1}, "95": {"SWNAME.DAT": 1, "Game.rpg": 1},
    "sim95": {"SWNAME.DAT": 1, "GEOLOGY.DAT": 1, "Game.RPG": 1}, "95-not": {"SWNAME.DAT": 1},
    "half": {"RPG_RT.ldb": 1, "EASY_RT.emt": 1},
    "renamed": {"RPG_RT.xxx": 100, "RPG_RT.yyy": 9, "RPG_RT.exe": 7, "RPG_RT.ini": 7},
    "renamed-three": {"RPG_RT.xxx": 9, "RPG_RT.yyy": 90, "RPG_RT.zzz": 1},
    "maps": PROJECT | {f"Map000{i}.abc": 1 for i in range(4)} | {f"Map001{i}.def": 1 for i in range(5)},
    "maps-few": PROJECT | {f"Map000{i}.abc": 1 for i in range(4)} | {"Map0005.abc/x": 1},
    **{f"exe-{size}": PROJECT | {"RPG_RT.exe": size} for size in (735000, 735001, 927000, 927001)},
    "mp3": PROJECT | {"Music/a.MP3": 1, "RPG_RT.exe": 1},
    "mp3-official": PROJECT | {"Music/a.MP3": 1, "RPG_RT.exe": 1, "harmony.dll": 473600},
    "mp3-patch": PROJECT | {"Music/a.MP3": 1, "RPG_RT.exe": 1, "harmony.dll": 473601},
    "many": {f"{i}/Game/{name}": size for i in range(8) for name, size in PROJECT.items()},
    "deep": {f"{folder}/{name}": size for folder in ("1/2", "1/3/4") for name, size in PROJECT.items()},
}
# Folders of the same archive in which the games are archives themselves
PACKED = {"easyrpg-one": ["0.easyrpg"], "easyrpg-two": ["0.easyrpg", "1.easyrpg"],
          "nested": ["packed.zip", "1/packed.zip", "1/inner.zip"]}
# Parts of paths, some of them the same without case or width
NAMES = ["a", "A", "Ab", "aB", "AB.png", "ab.PNG", "c.bmp", "ｃ.bmp", "xyz", ".data", "é", "É"]
NUMBER_EDGES = [0, 1, -1, 2, 50, 99, 127, 128, 255, 2000, 2003, 16384, 99999, -99999, 2**31 - 1, -2**31]


# The walks of the command play: number of the random game, place where the walk starts
# (0: the start of the game), last frame of the game's frame counter, keys ("game": those of
# random_maps.py, "other": another walk). A run takes more frames than that, for the logo,
# title, transitions and waits: 150 to 400 lines of trace. Together they have all six kinds of engines and western, Japanese and
# Korean text. The engine has to find the encoding of games 40, 67 and 94 itself.
WALKS = [
    (2, 0, 125, "game"),   # 2k3e
    (32, 2, 100, "game"),  # 2k3, Korean
    (40, 0, 228, "game"),  # 2000 before 1.50, Japanese
    (67, 1, 228, "game"),  # 2000 English, Japanese
    (74, 2, 274, "game"),  # 2k3e, Korean, three maps
    (75, 1, 202, "game"),  # 2k3
    (94, 1, 400, "game"),  # 2003 before 1.05, Korean: ends with an error, a map is missing
    (95, 1, 132, "game"),  # 2000 1.50, Korean
    (2, 2, 106, "other"),
    (40, 1, 250, "other"),
    (75, 0, 150, "other"),
    (95, 0, 190, "other"),
]
# The other walks of the command play: numbers of battle tests in battle_games.py that are over
# after 380 to 450 lines. All layers are compared: state, pixels and sound.
BATTLES = [435, 450, 756, 846]  # 2003e, 2000, 2003, 2000


def walk_folder(number):
    return f"r{number:04}-{random_maps.KINDS[number % len(random_maps.KINDS)]}"


def programs():
    """Programs for the command exe: headers, sections and resources, no code."""
    tree, info, logos, program = check_exe.tree, check_exe.version_info, check_exe.logos, check_exe.program

    def version(numbers, *strings):
        return (16, [(1, [(0, info(numbers, strings))])])

    three = logos(["LOGO1", "LOGO2", "LOGO3"])
    # A logo with a checksum that the engine knows
    known = check_exe.with_crc(b"XYZ1 and the picture", 0x29EFAF6A)
    return {
        "2003": program(tree([three, version((1, 1, 2, 1))]), 0xC8E00),
        "2000": program(tree([logos(["LOGO"]), version((1, 6, 2, 5))]), 0x9CC00),
        "old-without-version": program(tree([logos(["LOGO1"])]), 0xB0000),
        "maniac": program(tree([three, version((1, 1, 2, 0), "StringFileInfo", "Maniacs, v220618")]),
                          0xC9000, others=[(b"CHERRY", 0x10000), (b"GEEP", 0x200)]),
        "easyrpg": program(tree([version((1, 0, 0, 0), "StringFileInfo", "xx", "EasyRPGPlayer")]), machine=check_exe.AMD64),
        "known-logo": program(tree([("XYZ", [("LOGO1", [(0, known)])])])),
        "cut": program(tree([three, version((1, 0, 8, 0))]), 0xC7400)[:0x180],
    }


# ---- the folder ----

def projects():
    entry = archives.zip_entry
    game = archives.zip_file([entry(name.encode(), bytes(size)) for name, size in PROJECT.items()])
    return archives.zip_file(
        [entry(f"{label}/{name}".encode(), bytes(size)) for label, files in PROJECTS.items() for name, size in files.items()]
        + [entry(f"{label}/{name}".encode(), game, 0) for label, names in PACKED.items() for name in names]
        + [entry(b"easyrpg-broken/0.easyrpg", b"no archive")])


def odd_trees():
    """Lists of files with names that are the same without case and names with '?'. They
    are in an archive: Windows cannot store them, and on a disk the order of equal names,
    which decides about the results, depends on the file system."""
    rng = random.Random(5)
    return [tree(rng, [*NAMES, "x?z"]) for _ in range(8)]


def tree(rng, pool):
    names = {"/".join(rng.choice(pool) for _ in range(rng.randrange(1, 4))) for _ in range(rng.randrange(1, 14))}
    return sorted(n for n in names if not any(o.startswith(n + "/") for o in names))


def without_equal_names(names):
    """Leaves out files so that no two names in a folder are the same for the engine."""
    known = {}
    result = []
    for name in names:
        parts = name.split("/")
        paths = ["/".join(parts[:i + 1]) for i in range(len(parts))]
        keys = [unicodedata.normalize("NFKC", path.lower()) for path in paths]
        if all(known.get(key, path) == path for key, path in zip(keys, paths)):
            known.update(zip(keys, paths))
            result.append(name)
    return result


def cut_database(data, kept):
    """A database with only some of its parts."""
    def number(at):
        value = 0
        while True:
            value = value << 7 | data[at] & 127
            at += 1
            if data[at - 1] < 128:
                return value, at
    at = 1 + data[0]
    result = data[:at]
    while at < len(data):
        start = at
        code, at = number(at)
        if code == 0:
            break
        size, at = number(at)
        at += size
        if code in kept:
            result += data[start:at]
    return result + b"\0"


# The games of WALKS that have sound files. Their walks are also taken with sound.
SOUND_GAMES = [2, 32, 75]


def soundfont(rng):
    """One instrument for everything: a short wave that repeats"""
    chunk, name = sound_cases.chunk, lambda text: text.encode().ljust(20, b"\0")
    numbers = lambda *values: struct.pack(f"<{len(values)}H", *values)
    period = [rng.randint(-20000, 20000) for _ in range(20)]
    wave = [period[i // 5 % 20] for i in range(500)]
    preset = lambda title, zone: name(title) + numbers(0, 0, zone, 0, 0, 0, 0, 0, 0)
    sample = name("wave") + struct.pack("<5I", 0, 500, 100, 400, 44100) + bytes([69, 0, 0, 0, 1, 0])
    lists = [("phdr", preset("all", 0) + preset("EOP", 1)), ("pbag", numbers(0, 0, 1, 0)), ("pmod", bytes(10)),
             ("pgen", numbers(41, 0, 0, 0)), ("inst", name("all") + numbers(0) + name("EOI") + numbers(1)),
             ("ibag", numbers(0, 0, 3, 0)), ("imod", bytes(10)),
             # Release of a second, loop, sample
             ("igen", numbers(38, 0, 54, 1, 53, 0, 0, 0)), ("shdr", sample + name("EOS") + bytes(26))]
    info = chunk(b"ifil", numbers(2, 1)) + chunk(b"INAM", b"test")
    data = chunk(b"smpl", struct.pack("<500h", *wave) + bytes(92))
    return chunk(b"RIFF", b"sfbk" + chunk(b"LIST", b"INFO" + info) + chunk(b"LIST", b"sdta" + data)
                 + chunk(b"LIST", b"pdta" + b"".join(chunk(k.encode(), v) for k, v in lists)))


def sound_files():
    """Name, content, group (see sound_cases.Sound) and whether it surely opens. Only what both
    programs decode to the same samples: no OGG and no MP3"""
    rng = random.Random(7)
    kinds = ["sine", "square", "noise", "full"]
    for i in range(10):
        rate, channels, bits = rng.choice(sound_cases.COMMON_RATES), rng.choice([1, 2]), rng.choice([8, 16])
        frames = rng.randint(200, 16000) // channels // (bits // 8)
        name = f"loud {i}.wav" if i % 4 == 3 else f"tone {i}.wav"
        yield name, sound_cases.wav_bytes(rng, kinds[i % 4], frames, channels, rate, bits), "wav", True
    for name, data, opens in sound_cases.odd_wavs(rng):
        if len(data) < 25000:
            yield f"odd {name}.wav", data, "wav" if opens else "bad", opens
    for i in range(6):
        yield f"song {i}.mid", sound_cases.midi_bytes(rng, rng.randint(2, 6), i % 2 == 1), "midi", True
    for name, data, opens in sound_cases.odd_midis(rng):
        group = "midi-tiny" if name in ("very short", "no notes") else "midi"
        yield f"odd {name}.mid", data, group if opens else "bad", opens
    for name, data in sound_cases.bad_files(rng):
        if len(data) < 1000:
            yield f"bad {name}", data, "bad", False


def game_sounds():
    """The files for the names that random_maps.py uses"""
    rng = random.Random(8)
    for i in range(4):
        yield f"Sound/sound{i}.wav", sound_cases.wav_bytes(rng, "square", 3000 * i + 500, 1, 22050, 8)
    yield "Music/music0.wav", sound_cases.wav_bytes(rng, "sine", 9000, 1, 11025, 16)
    for i in range(1, 4):
        yield f"Music/music{i}.mid", sound_cases.midi_bytes(rng, 2 * i, i == 2)


def stage_sounds(folder):
    (folder / "sound").mkdir(exist_ok=True)
    for name, data, _, _ in sound_files():
        (folder / "sound" / name).write_bytes(data)
    (folder / "sound/font.sf2").write_bytes(soundfont(random.Random(9)))


def play_games(folder, lcf2xml):
    """One archive for each game of WALKS and BATTLES."""
    lcf2xml = str(Path(lcf2xml).resolve())
    (folder / "play").mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temporary:
        for number in sorted({walk[0] for walk in WALKS}):
            random_maps.make_game(number, temporary, lcf2xml)
            sounds = game_sounds() if number in SOUND_GAMES else []
            pack(Path(temporary) / walk_folder(number), folder, sounds)
        for number in BATTLES:
            battle_games.make_game(number, False, temporary, lcf2xml)
            pack(Path(temporary) / battle_games.case_of(number)["game"], folder)


def pack(game, folder, more=()):
    files = {p.relative_to(game).as_posix(): p for p in game.rglob("*") if p.is_file() and p.name != "generator.txt"}
    entries = [archives.zip_entry(name.encode(), files[name].read_bytes()) for name in sorted(files)]
    entries += [archives.zip_entry(n.encode(), data) for n, data in more]
    (folder / "play" / f"{game.name}.zip").write_bytes(archives.zip_file(entries))


def stage(folder, testgame, saves, lcf2xml):
    folder = Path(folder)
    if folder.exists():
        sys.exit(f"{folder} exists already")
    if testgame:
        stage_testgame(folder, testgame, saves)
        if not lcf2xml:
            shutil.copytree(RECORDED / "play", folder / "play")
    else:
        shutil.copytree(RECORDED, folder, ignore=shutil.ignore_patterns("play") if lcf2xml else None)
    (folder / "exe").mkdir(exist_ok=True)
    for name, data in programs().items():
        (folder / "exe" / f"{name}.exe").write_bytes(data)
    if lcf2xml:
        play_games(folder, lcf2xml)
    stage_sounds(folder)


def stage_testgame(folder, testgame, saves):
    source = Path(testgame) / "TestGame-2000"
    game = {name: (source / name).read_bytes() for name in ["RPG_RT.ldb", "RPG_RT.lmt", "RPG_RT.ini", *MAPS]}
    game["Save01.lsd"] = Path(saves[0]).read_bytes()
    assets = {name: f"placeholder for {name}\n".encode() for name in ASSETS}
    files = {f"game/{name}": data for name, data in (game | assets).items()}
    files["2003/RPG_RT.ldb"] = cut_database((Path(testgame) / "TestGame-2003/RPG_RT.ldb").read_bytes(), PARTS_2003)
    files["2003/Save01.lsd"] = Path(saves[1]).read_bytes()
    files |= {f"ini/{i}.ini": data for i, data in enumerate(check_text.INI_FILES)}
    # The database is too large to be in every archive
    packed = game | assets | {"RPG_RT.ldb": b"not a database"}
    files["game.zip"] = archives.zip_file([archives.zip_entry(n.encode(), d) for n, d in packed.items()])
    files["game.lzh"] = archives.lzh_file(packed, method=b"-lh5-")
    files["game.tar"] = archives.tar_file(archives.tar_entry(n.encode(), d) for n, d in packed.items())
    # Folders of their own, and the folder of a file in the field for long paths
    files["folders.tar"] = archives.tar_file([
        archives.tar_entry(b"Empty", kind=b"5"), archives.tar_entry(b"Music", kind=b"5"),
        archives.tar_entry(b"Town.ogg", b"town", folder=b"Music/"), archives.tar_entry(b"Notes.txt", b"notes")])
    files["projects.zip"] = projects()
    # Marked as UTF-8
    files["names.zip"] = archives.zip_file([archives.zip_entry(f"{i}/{n}".encode(), n.encode(), flags=0x800)
                                            for i, names in enumerate(odd_trees()) for n in names])
    files["japanese.zip"] = archives.zip_file(
        [archives.zip_entry(n.encode("cp932"), d) for n, d in check_files.JAPANESE.items()])
    files["japanese.lzh"] = archives.lzh_file(
        {n: d for n, d in check_files.JAPANESE.items() if b"\\" not in n.encode("cp932")}, "cp932", system=b"M")
    for name, data in files.items():
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_bytes(data)


# ---- the cases ----

class Cases:
    def __init__(self):
        self.all = []
        self.names = set()

    def add(self, name, args, stdin=None, files=None, remove=None):
        if name in self.names:
            raise ValueError(f"two cases with the name {name}")
        self.names.add(name)
        case = {"name": name, "args": [str(a) for a in args]}
        if stdin is not None:
            case["stdin"] = stdin if isinstance(stdin, str) else stdin.decode()
        if files:
            case["files"] = files
        if remove:
            case["remove"] = remove
        self.all.append(case)


def script(lines):
    return "".join(" ".join(map(str, line)) + "\n" for line in lines)


def joined(lines):
    return "".join(line + "\n" for line in lines)


def lcf_cases(cases):
    rng = random.Random(1)
    for kind in ("lmu", "ldb", "lmt", "lsd"):
        for engine in ("2k", "2k3"):
            cases.add(f"lcf-new-{kind}-{engine}", ["lcf", "new", kind, "--engine", engine])
    cases.add("lcf-new-struct-names", ["lcf", "new-struct"])
    structs = """Actor Animation AnimationCellData AnimationFrame AnimationTiming Attribute BattleCommand
        BattleCommands BattlerAnimation BattlerAnimationItemSkill BattlerAnimationPose BattlerAnimationWeapon
        Chipset Class CommonEvent Database Encounter Enemy EnemyAction Equipment Event EventCommand EventPage
        EventPageCondition Item Learning Map MapInfo MoveCommand MoveRoute Music Parameters Rect Save SaveActor
        SaveCommonEvent SaveEasyRpgData SaveEasyRpgText SaveEasyRpgWindow SaveEventExecFrame SaveEventExecState
        SaveInventory SaveMapEvent SaveMapEventBase SaveMapInfo SavePanorama SavePartyLocation SavePicture
        SaveScreen SaveSystem SaveTarget SaveTitle SaveVehicleLocation Skill Sound Start State StringVariable
        Switch System Terms Terrain TestBattler TreeMap Troop TroopMember TroopPage TroopPageCondition
        Variable""".split()
    for i, name in enumerate(structs):
        engine = "2k" if i % 2 else "2k3"
        cases.add(f"lcf-struct-{name}-{engine}", ["lcf", "new-struct", name, "--engine", engine])
    numbers = NUMBER_EDGES + [rng.randrange(-2**31, 2**31) for _ in range(24)]
    for i in range(0, len(numbers), 8):
        cases.add(f"lcf-helpers-{i // 8}", ["lcf", "helpers", *numbers[i:i + 8]])

    cases.add("lcf-digest-all", ["lcf", "digest", *DATA])
    for path in DATA:
        label = Path(path).name.replace(".", "-")
        for encoding in ("932", "1251"):
            cases.add(f"lcf-digest-{label}-{encoding}", ["lcf", "digest", "--encoding", encoding, path])
    for encoding in ("1252", "932"):
        cases.add(f"lcf-digest-2003-{encoding}", ["lcf", "digest", "--encoding", encoding, *DATA_2003])
    cases.add("lcf-dump-map", ["lcf", "dump", f"{GAME}/{MAPS[1]}"])
    cases.add("lcf-dump-tree-2k", ["lcf", "dump", "--engine", "2k", f"{GAME}/RPG_RT.lmt"])
    for path in DATA[2:]:
        label = Path(path).name.replace(".", "-")
        for engine in ("2k", "2k3"):
            cases.add(f"lcf-rewrite-{label}-{engine}", ["lcf", "rewrite", "--engine", engine, path, "out.bin"])

    # Files made of text only: all lengths and numbers below 128
    empty = {"lmu": "\x0aLcfMapUnit\0", "ldb": "\x0bLcfDataBase\0", "lsd": "\x0bLcfSaveData\0",
             "lmt": "\x0aLcfMapTree" + "\0" * 8}
    for kind, data in empty.items():
        cases.add(f"lcf-text-empty-{kind}", ["lcf", "dump", f"empty.{kind}"], files={f"empty.{kind}": data})
    # Unknown field, a field twice, fields with a wrong size and one after them, the end missing
    for label, fields in [("unknown", "\x60\x03abc\x03\x01\x07"), ("twice", "\x02\x01\x05\x02\x01\x07"),
                          ("size", "\x02\x04\x05abc\x03\x01\x07"), ("size-0", "\x02\x00\x03\x01\x07"), ("cut", "\x02\x09\x05")]:
        data = "\x0aLcfMapUnit" + fields + ("" if label == "cut" else "\0")
        cases.add(f"lcf-text-{label}", ["lcf", "dump", "a.lmu"], files={"a.lmu": data})

    refused = {
        "missing": (["dump", "no-such-file"], None),
        "not-data": (["dump", "a.txt"], {"a.txt": "only some text\n"}),
        "empty-file": (["digest", "a.lmu"], {"a.lmu": ""}),
        "wrong-header": (["rewrite", "a.lmu", "out.bin"], {"a.lmu": "\x0aLcfMapUnix\0"}),
        "one-of-two": (["digest", f"{GAME}/{MAPS[0]}", "no-such-file"], None),
    }
    for label, (args, files) in refused.items():
        cases.add(f"lcf-refused-{label}", ["lcf", *args], files=files)
    for i, args in enumerate([[], ["x"], ["dump"], ["dump", "a", "b"], ["new", "x"], ["new-struct", "X"],
                              ["dump", "--engine", "3", "a"], ["digest"], ["helpers"], ["rewrite", "a"],
                              ["dump", "--unknown", "a"]]):
        cases.add(f"lcf-usage-{i}", ["lcf", *args])


def text_cases(cases):
    rng = random.Random(2)
    for page in [437, 874, 932, 936, 949, 950, *range(1250, 1259)]:
        codec = f"cp{page}"
        data = [bytes([a]) for a in range(128, 256, 9)]
        borders = b"\x00\x41\x7f\x80\x81\x9f\xa0\xa1\xdf\xe0\xfc\xfd\xfe\xff"
        data += [check_text.random_bytes(rng, borders if i % 2 else range(256), 12) for i in range(40)]
        cases.add(f"text-decode-{page}", ["text", "decode", page], check_text.hex_lines(data))
        known = [t for t in (b.decode(codec, "ignore") for b in data) if t] + ["abc", "é", "日本", "한", "\U0001f600"]
        texts = [check_text.random_text(rng, known, 8) for _ in range(30)]
        cases.add(f"text-encode-{page}", ["text", "encode", page], check_text.utf8_lines(texts))
    # For the names 65001 and UTF-8 the original keeps invalid bytes and the port leaves
    # them out (see check_text.py), so these get valid text only
    for name in ["65001", "UTF-8"]:
        pool = "abc 09éßΑσァｱ한日\U0001f600\ufeff"
        texts = [check_text.random_text(rng, pool, 10) for _ in range(30)]
        cases.add(f"text-decode-name-{name}", ["text", "decode", name], check_text.utf8_lines(texts))
    for name in ["windows-65001", "windows-949", "ibm-943_P15A-2003", "Big5"]:
        data = [check_text.random_bytes(rng, b"\x41\x80\xa1\xbf\xc2\xe0\xed\xf0\xf4\xff", 10) for _ in range(30)]
        cases.add(f"text-decode-name-{name}", ["text", "decode", name], check_text.hex_lines(data))

    pools = ["ABCxyz 0123", "ÀÉÎÖÜßŸİ", "ΑΒΓΣσς.", "ァイウエオｱｲｳﾞ", "ＡＢＣａｂｃ１２", "ᄀ하ᅡᆨㄱ", "a\u0301\u0316\u0334\u0323",
             "½ﷺ㍿ﬁǅ\u200b"]
    for i, pool in enumerate(pools):
        texts = [check_text.random_text(rng, pool, 12) for _ in range(60)]
        cases.add(f"text-normalize-{i}", ["text", "normalize"], check_text.utf8_lines(texts))
    # Mostly whole characters: a wrong byte hides up to three after it
    parts = [c.encode() for c in "aé\u07ff\u0800한\uffee\U00010000\U0001f600\U0010ffff"] * 2
    parts += [b"\0", b"\x80", b"\xc0", b"\xc2", b"\xe0\x80", b"\xed\xa0\x80", b"\xf0", b"\xf4\x90", b"\xf5", b"\xff"]
    for i in range(3):
        data = [b"".join(rng.choices(parts, k=rng.randrange(1, 10))) for _ in range(60)]
        cases.add(f"text-characters-{i}", ["text", "characters"], check_text.hex_lines(data))
    for i in range(3):
        data = [check_text.random_bytes(rng, b"\r\n\0ab\xff", 12) for _ in range(40)]
        cases.add(f"text-lines-{i}", ["text", "lines"], check_text.hex_lines([b"", *data]))
    templates = ["%S", "%%S", "%S%S", " %S%O", "%", "%s의 %V", "%é%S", "%x%S"]
    values = ["", "%", "5%", "슬라임", "a%S", "é"]
    for i in range(4):
        lines = []
        for _ in range(40):
            letters = "".join(rng.choices("SOVUSOVUso%", k=rng.randrange(5)))
            # Also letters and percent signs that meet the end of a value
            template = rng.choice(templates) if rng.random() < 0.3 else check_text.random_text(rng, "%%%sSoOvVuUé가 ", 12)
            texts = [template] + [rng.choice(values) for _ in range(rng.randrange(6))]
            first, *rest = (t.encode().hex() for t in texts)
            lines.append("\t".join([first, letters, *rest]))
        cases.add(f"text-placeholders-{i}", ["text", "placeholders"], joined(lines))

    # A value that ends in a percent sign or is empty, with a letter right after it
    lines = ["\t".join([t.encode().hex(), "SO", a.encode().hex(), b.encode().hex()])
             for t in ["%SO", "%SS", "%%SO", "%S%O", "a%So%s"] for a in values for b in values]
    cases.add("text-placeholders-borders", ["text", "placeholders"], joined(lines))

    def queries(data):
        words = check_text.ini_words(data)
        result = ["error\t\t\t", "string\teasyrpg\tencoding\tnone"]
        for section in words:
            result.append(f"section\t{section}\t\t")
            for name in words:
                result += [f"get\t{section}\t{name}\tnone", f"{rng.choice(['string', 'has'])}\t{section.upper()}\t{name}\tnone"]
        return joined(result)

    for i, data in enumerate(check_text.INI_FILES):
        cases.add(f"text-ini-{i}", ["text", "ini", f"{FOLDER}/ini/{i}.ini"], queries(data))
        if b"RPG" in data:
            cases.add(f"text-encoding-{i}", ["text", "encoding", f"{FOLDER}/ini/{i}.ini"])
    numbers = check_text.NUMBERS
    content = "".join(f"v{i}={n}\n" for i, n in enumerate(numbers))
    lines = [f"{kind}\t\tv{i}\t{d}" for i in range(len(numbers)) for kind, d in [("integer", "-5"), ("boolean", "1"), ("boolean", "0")]]
    cases.add("text-ini-numbers", ["text", "ini", "n.ini"], joined(lines), files={"n.ini": content})
    cases.add("text-encoding-game", ["text", "encoding", f"{GAME}/RPG_RT.ini"])
    cases.add("text-encoding-set", ["text", "encoding", "a.ini"],
              files={"a.ini": "[EasyRPG]\nEncoding=932\n[RPG_RT]\nGameTitle=テスト\n"})

    cases.add("text-refused-encoding", ["text", "decode", "no-such-encoding"], "61\n")
    cases.add("text-refused-line", ["text", "normalize"], "61\nzz\n")
    cases.add("text-refused-odd", ["text", "lines"], "6\n")
    cases.add("text-refused-ini", ["text", "ini", "no-such-file"], "error\t\t\t\n")
    cases.add("text-refused-query", ["text", "ini", "a.ini"], "nothing\t\t\t\n", files={"a.ini": "a=1\n"})
    for i, args in enumerate([[], ["decode"], ["x"], ["normalize", "x"], ["ini"]]):
        cases.add(f"text-usage-{i}", ["text", *args])


def files_cases(cases):
    rng = random.Random(3)
    japanese = list(check_files.JAPANESE)

    def lines(names, count):
        return joined(check_files.lookups(rng, names, count))

    places = {"folder": GAME, "zip": f"{FOLDER}/game.zip", "lzh": f"{FOLDER}/game.lzh", "tar": f"{FOLDER}/game.tar"}
    for label, path in places.items():
        cases.add(f"files-list-{label}", ["files", "list", path])
        cases.add(f"files-project-{label}", ["files", "project", path])
        cases.add(f"files-read-{label}", ["files", "read", path], joined(GAME_NAMES + ["missing", "", "Picture"]))
        for i in range(4):
            cases.add(f"files-find-{label}-{i}", ["files", "find", path], lines(GAME_NAMES, 40))
    cases.add("files-list-tar-folders", ["files", "list", f"{FOLDER}/folders.tar"])
    cases.add("files-read-tar-folders", ["files", "read", f"{FOLDER}/folders.tar"], "Music/Town.ogg\nNotes.txt\nEmpty\n")
    cases.add("files-project-all", ["files", "project", FOLDER])
    for label in ("zip", "lzh"):
        path = f"{FOLDER}/japanese.{label}"
        names = japanese if label == "zip" else [n for n in japanese if b"\\" not in n.encode("cp932")]
        cases.add(f"files-japanese-list-{label}", ["files", "list", path, "--encoding", "932"])
        cases.add(f"files-japanese-read-{label}", ["files", "read", path, "--encoding", "932"], joined(names))
        cases.add(f"files-japanese-find-{label}", ["files", "find", path, "--encoding", "932"], lines(names, 60))

    parts = ["a", "Bc", ".", "..", "", "...", "C:", ":", "ns://", "x.png", "é", "タ", "a b", "*", "?"]

    def path():
        return rng.choice(["", "/", "\\", ""]) + "".join(
            rng.choice(parts) + rng.choice(["/", "/", "\\", ""]) for _ in range(rng.randrange(6)))

    for i in range(4):
        queries = []
        for _ in range(30):
            name = path()
            if check_files.has_name(name):
                queries.append(f"prefixes\t\t{name}")
            queries += [f"canonical\t\t{path()}", f"split\t\t{path()}", f"join\t{path()}\t{path()}"]
        cases.add(f"files-paths-{i}", ["files", "find", GAME], joined(queries))

    # Every file with the right kind of query, and folders to enter
    known = []
    for name in ASSETS:
        folder, _, base = name.rpartition("/")
        stem = base.rpartition(".")[0]
        kinds = ["open-text"] if folder == "Text" else [ASSET_KINDS[folder], "open-" + ASSET_KINDS[folder]]
        known += [f"{kind}\t{folder}\t{text}" for kind in kinds for text in (stem, stem.upper(), base, stem + "x")]
        known += [f"pattern\t{folder}\t{text}" for text in (stem[:2] + "*", "*" + base[-3:], "?" + base[1:])]
    for label, path in places.items():
        cases.add(f"files-known-{label}", ["files", "find", path], joined(known))
    enters = ["game", "GAME/picture", "game.zip", "GAME.ZIP", "game.zip/Picture", "game.lzh/music", "game.tar/Sound",
              "game.zip/none", "game.zip/RPG_RT.ini", "none.zip", "projects.zip/easyrpg-one/0.easyrpg",
              "projects.zip/nested/1/inner.zip", "japanese.zip", "names.zip/0"]
    for label, more in [("", []), ("-932", ["--encoding", "932"])]:
        cases.add(f"files-enter{label}", ["files", "find", FOLDER, *more], joined(f"enter\t\t{p}" for p in enters))

    # Folders with odd names: on the disk only what every file system can hold
    def patterns(names):
        for _ in range(20):
            name = check_files.change(rng, rng.choice(names))
            at = rng.randrange(len(name))
            name = rng.choice([name[:at] + "?" + name[at + 1:], name[:at] + "*", "*" + name[at:], name])
            yield f"pattern\t\t{name}"

    for number in range(10):
        names = without_equal_names(tree(rng, NAMES))
        files = {f"t/{name}": name for name in names}
        cases.add(f"files-tree-list-{number}", ["files", "list", "t"], files=files)
        cases.add(f"files-tree-find-{number}", ["files", "find", "t"],
                  joined([*check_files.lookups(rng, names, 30), *patterns(names)]), files=files)
    for number, names in enumerate(odd_trees()):
        path = f"{FOLDER}/names.zip/{number}"
        cases.add(f"files-names-list-{number}", ["files", "list", path])
        cases.add(f"files-names-find-{number}", ["files", "find", path],
                  joined([*check_files.lookups(rng, names, 30), *patterns(names)]))
    # The mark for UTF-8 counts more than the encoding
    cases.add("files-names-list-932", ["files", "list", f"{FOLDER}/names.zip/0", "--encoding", "932"])

    # The cache of the file names
    cases.add("files-cache", ["files", "find", GAME], joined([
        "file\tPicture\tnew.png", f"create\t\t{GAME}/Picture/new.png", "file\tPicture\tnew.png", "clear\tPicture\t",
        "file\tPicture\tnew.png", f"remove\t\t{GAME}/Picture/new.png", "open-image\tPicture\tnew", "clear\t\t",
        "open-image\tPicture\tnew", "file\tPicture/More\tnew.png", f"mkdir\t\t{GAME}/Picture/more", "enter\t\tPicture/more",
        f"create\t\t{GAME}/Picture/more/new.png", "file\tPicture/More\tnew.png", "clear\tPicture\t",
        "file\tPicture/More\tnew.png", "clear\tpicture\t", "file\tPicture/More\tnew.png",
        f"remove\t\t{GAME}/Picture/more/new.png"]))

    some = {"g/RPG_RT.ldb": "x", "g/RPG_RT.lmt": "x", "g/Map0001.lmu": "x"}
    projects = {
        "2k": some,
        "easyrpg": {"g/EASY_RT.edb": "x", "g/EASY_RT.emt": "x"},
        "renamed": {"g/RPG_RT.abc": "x", "g/RPG_RT.def": "x", "g/Map0001.ghi": "x"},
        "nested": {f"g/one/{n[2:]}": d for n, d in some.items()} | {f"g/two/deeper/{n[2:]}": d for n, d in some.items()},
        "none": {"g/readme.txt": "x"},
    }
    for label, files in projects.items():
        cases.add(f"files-project-{label}-made", ["files", "project", "g"], files=files)
    cases.add("files-project-archive", ["files", "project", f"{FOLDER}/projects.zip"])
    for label in [*PROJECTS, *PACKED, "easyrpg-broken"]:
        cases.add(f"files-project-{label}", ["files", "project", f"{FOLDER}/projects.zip/{label}"])
    for label, name in [("tree", "RPG_RT.lmt"), ("database", "RPG_RT.ldb")]:
        cases.add(f"files-project-without-{label}", ["files", "project", GAME], remove=[f"{GAME}/{name}"])

    cases.add("files-refused-missing", ["files", "list", "no-such-folder"])
    cases.add("files-refused-empty-archive", ["files", "list", "a.zip"], files={"a.zip": ""})
    cases.add("files-refused-inside", ["files", "list", f"{FOLDER}/game.zip/no-such-folder"])
    for i, args in enumerate([[], ["list"], ["x", GAME], ["list", GAME, "--encoding"],
                              ["list", GAME, "--encoding", "none"]]):
        cases.add(f"files-usage-{i}", ["files", *args])


def ops_cases(cases):
    rng = random.Random(4)
    for i in range(16):
        variables = check_ops.Variables(rng)
        lines = [*variables.setup(), *(variables.step() for _ in range(80)), ("dump",)]
        cases.add(f"ops-variables-{i}", ["ops", "variables"], script(lines))
    for i in range(6):
        cases.add(f"ops-switches-{i}", ["ops", "switches"], script([check_ops.switch_step(rng) for _ in range(80)]))
    # The hook changes some of the values again
    flips = [("limit", 12), ("hook", 1), *(("flip", i) for i in range(-1, 14)), *(("set", i, 1) for i in range(1, 12)),
             ("setrange", 2, 11, 1), ("fliprange", 0, 12), ("get", 1)]
    cases.add("ops-switches-hook", ["ops", "switches"], script(flips))
    writes = [("new", -999999, 999999), ("data", *range(10, 130, 10)), ("hook", 1)]
    writes += [step for i in range(1, 13) for step in (("one", "+", i, 5), ("one", "=", i, 6), ("get", i))]
    for op in check_ops.OPS:
        writes += [("array", op, 3, 8, other) for other in (2, 3, 4)]
        writes += [("range", op, 1, 6, 3), ("variable", op, 1, 6, 5), ("indirect", op, 1, 6, 5), ("dump",)]
    cases.add("ops-variables-hook", ["ops", "variables"], script(writes))
    cases.add("ops-switches-new", ["ops", "switches"], "limit 9\ndata 1 0 1\nget 3\nnew\nget 3\nvalid 9\nset 2 1\nflip 2\n")
    for i in range(5):
        cases.add(f"ops-random-{i}", ["ops", "random"], script(check_ops.number_script(rng, 80)))
    cases.add("ops-random-edges", ["ops", "random"], script(check_ops.number_edges()))
    for i in range(16):
        blit = check_ops.Blit(rng)
        cases.add(f"ops-blit-{i}", ["ops", "blit"], script([*blit.setup(), *(blit.step() for _ in range(60))]))
    for i in range(3):
        cases.add(f"ops-rect-{i}", ["ops", "blit"], script(check_ops.rect_script(rng, 80)))
    edges = dict(check_ops.blit_edges())
    for label in ("blit negative size", "blit colors", "blit split 240", "blit split 300", "blit split of a pixel",
                  "blit large rectangles", "blit limits of pixman"):
        cases.add("ops-" + label.replace(" ", "-"), ["ops", "blit"], script(edges[label]))
    # Patterns of a single pixel and of a few, for images with and without transparency
    tiles = []
    for alpha in (0, 1, 2, 3):
        tiles += [("new", 0, 20, 6, alpha & 1), ("new", 1, 5, 4, alpha >> 1)]
        for kind in ("any", "mixed", "opaque"):
            tiles += [("random", 1, kind, 3)]
            for size in ((1, 1), (2, 1), (1, 3), (5, 4)):
                for opacity in ((255, 255, 0), (128, 128, 0), (255, 60, 2)):
                    tiles += [("random", 0, "any", 4), ("tiled", 0, 1, 2, 1, 0, 0, *size, 1, 1, 18, 5, *opacity)]
    cases.add("ops-blit-tiles", ["ops", "blit"], script(tiles))
    edges = dict(check_ops.variable_edges())
    for label in ("variables digits", "variables large id"):
        cases.add("ops-" + label.replace(" ", "-"), ["ops", "variables"], script(edges[label]))

    cases.add("ops-refused-limits", ["ops", "variables"], "new 5 5\n")
    for i, (command, text) in enumerate([("variables", "get\n"), ("variables", "one ? 1 1\n"), ("switches", "x\n"),
                                         ("random", "number 1\n"), ("blit", "new 16 1 1 0\n"), ("blit", "clear 0\n"),
                                         ("variables", "get 1 2\n")]):
        cases.add(f"ops-usage-line-{i}", ["ops", command], text)
    for i, args in enumerate([[], ["x"], ["variables", "x"]]):
        cases.add(f"ops-usage-{i}", ["ops", *args])
    for i, args in enumerate([[], ["nothing"]]):
        cases.add(f"main-usage-{i}", args)


def sound_lists(cases):
    sounds = []
    for name, data, group, opens in sound_files():
        sound = sound_cases.Sound(Path(FOLDER, "sound", name), group, opens, 44100)
        sound.bgm = "any" if opens else "never"
        sound.lowest_pitch = sound_cases.lowest_pitch(data)
        sound.keeps_pitch = sound_cases.keeps_pitch(data)
        sounds.append(sound)

    def add(name, lines):
        cases.add(f"sound-{name}", ["sound", "list.txt"], files={"list.txt": joined(lines)})

    files = [sound for sound in sounds if sound.group == "wav"]
    add("wav", [line for sound in files for line in (f"open {sound.path}", "read 4096 6")])
    files = [sound for sound in sounds if sound.group.startswith("midi")]
    add("midi", [line for sound in files for line in ("stop", f"bgm 100 100 0 50 {sound.path}", "decode 1470 60")])
    add("not-readable", [f"open {sound.path}" for sound in sounds if not sound.opens])
    songs = [sound for sound in sounds if sound.path.name.startswith("song")]
    # One song in each list: the noise of a second one is not that of the original
    for i, song in enumerate(songs):
        lines = [f"soundfont {FOLDER}/sound/font.sf2", "stop", f"bgm 100 100 300 50 {song.path}", "decode 735 120",
                 "volume 60", "pitch 140", "balance 20", "decode 735 60", "fade 700", "decode 735 60"]
        add(f"soundfont-{i}", lines)
    for i in range(16):
        rng = random.Random(f"sound {i}")
        mixer = sound_cases.MixerList(rng, sounds)
        mixer.total = sound_cases.RATE * rng.randint(1, 5)
        add(f"mixer-{i}", mixer.make())
    for i in range(4):
        add(f"decoders-{i}", sound_cases.decoder_list(random.Random(f"decoders {i}"), sounds))


def play_cases(cases):
    ends = json.loads(scenarios.ENDS.read_text())["random"]
    for number, place, frames, keys in WALKS:
        game = random_maps.Game(number)
        name = walk_folder(number)
        walk = random_maps.cases_of(game, name)[place]
        presses = walk["presses"]
        if keys != "game":
            rng = random_maps.Random("app case", number, place)
            presses = random_maps.random_walk(rng, game.places[place][3], frames)
        else:
            # Where random_maps.py ends the walk before a battle or game over
            frames = min(frames, ends.get(walk["name"], {"last": frames})["last"])
        log = scenarios.input_log({f: b for f, b in presses.items() if f < frames}, frames, False)
        encoding = ["--encoding", walk["encoding"]] if walk["encoding"] else []
        cases.add(f"play-{name}-{place}-{keys}".lower(),
                  ["play", "--trace", "trace.txt", "--project-path", f"{FOLDER}/play/{name}.zip", "--save-path", ".",
                   *encoding, "--seed", walk["seed"], *walk["args"], "--replay-input", "input.log"],
                  files={"input.log": log})
        if number in SOUND_GAMES:
            sound = [*cases.all[-1]["args"], "--audio", "--layers", "state,sound"]
            cases.add(f"play-{name}-{place}-{keys}-sound", sound, files={"input.log": log})
    for number in BATTLES:
        walk = battle_games.case_of(number)
        encoding = ["--encoding", walk["encoding"]] if walk["encoding"] else []
        cases.add(f"play-battle-{walk['name']}",
                  ["play", "--trace", "trace.txt", "--project-path", f"{FOLDER}/play/{walk['game']}.zip", "--save-path", ".",
                   *encoding, "--seed", walk["seed"], *walk["args"], "--replay-input", "input.log",
                   "--audio", "--layers", "state,pixels,sound"],
                  files={"input.log": walk["log"]})


def exe_cases(cases):
    for name in programs():
        cases.add(f"exe-{name}", ["exe", f"{FOLDER}/exe/{name}.exe"])


def detect_cases(cases):
    rng = random.Random(6)
    samples = check_detect.samples()
    for i in range(3):
        cases.add(f"text-detect-{i}", ["text", "detect"], check_text.hex_lines(rng.sample(samples, 60)))
    pieces = [check_detect.damage(rng, text[:rng.randrange(1, 300)]) for text in rng.sample(samples, 60)]
    cases.add("text-detect-damaged", ["text", "detect"], check_text.hex_lines(pieces))
    # A check object with only what the generator of databases reads
    nothing = argparse.Namespace(options=argparse.Namespace(data=HERE / "no-test-games"))
    groups = dict(check_detect.databases(nothing, rng, 8))
    cases.add("text-detect-database", ["text", "detect-database"],
              check_text.hex_lines(groups["databases with random texts"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("output", help="the case list to write")
    parser.add_argument("--stage", metavar="DIR", help="folder to make for --fresh")
    parser.add_argument("--testgame", metavar="DIR")
    parser.add_argument("--save", metavar=("FILE2000", "FILE2003"), nargs=2)
    parser.add_argument("--lcf2xml", metavar="PROGRAM", help="make the games of the play cases again")
    options = parser.parse_args()
    if bool(options.testgame) != bool(options.save) or options.testgame and not options.stage:
        parser.error("--testgame and --save belong together and need --stage")

    cases = Cases()
    for make in (lcf_cases, text_cases, files_cases, ops_cases, detect_cases, exe_cases, play_cases, sound_lists):
        make(cases)
    text = "".join(json.dumps(case, ensure_ascii=True) + "\n" for case in cases.all)
    Path(options.output).write_bytes(text.encode("ascii"))
    print(f"{len(cases.all)} cases, {len(text)} bytes")
    if options.stage:
        stage(options.stage, options.testgame, options.save, options.lcf2xml)


if __name__ == "__main__":
    main()
