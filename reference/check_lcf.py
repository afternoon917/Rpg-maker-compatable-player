#!/usr/bin/env python3
"""Compares reading and writing of data files (.lmu, .ldb, .lmt, .lsd) with the original.

  check_lcf.py --cpp HEADLESS --rust HEADLESS --data TESTGAME_DIR [--saves DIR] [--tables CSV_DIR]

- the default values of all structures and the helper functions
- all data files below --data and --saves: as XML and written again for both engines
- --tables (generator/csv of liblcf, found by itself next to --data as reference/build.sh
  puts it): random files with every field of every structure, and every type of field with
  wrong sizes, cut off and repeated; with the generated headers next to it also which texts of
  a database a translation can replace
- randomly damaged copies of the files. The original can crash, take very long or need all
  memory with these. Such cases are counted and the port only has to end in time.

--rounds: number of damaged files (default 600), half of it is the number of random files.
"""
import collections
import concurrent.futures
import random
import re
import resource
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [str(Path(__file__).parent), str(Path(__file__).resolve().parents[1] / "rust/tools")]
from checklib import Check
from generate_lcf import Tables, rust_type

KINDS = {"lmu": "Map", "ldb": "Database", "lmt": "TreeMap", "lsd": "Save"}
HEADERS = {"lmu": b"\x0aLcfMapUnit", "ldb": b"\x0bLcfDataBase", "lmt": b"\x0aLcfMapTree", "lsd": b"\x0bLcfSaveData"}
MEMORY = 1 << 30
# How long a program may take with a small file. The original often never ends.
SECONDS_ORIGINAL = 0.5
SECONDS_PORT = 5
WORDS = {
    "1252": ["\u00e4\u00f6\u00fc", "\u00df", "\u00bfQu\u00e9?", "\u00ff"],
    "1251": ["\u041f\u0440\u0438\u0432\u0435\u0442"],
    "932": ["\u65e5\u672c\u8a9e", "\u30bd\u30d5\u30c8", "\u8868\u793a", "\uff76\uff85", "\u3000"],
    "949": ["\ud55c\uad6d\uc5b4", "\uc8fc\uc778\uacf5", "\ub620"],
    "65001": ["\u65e5\u672c\u8a9e", "\ud55c\uad6d\uc5b4", "\u00e4", "\U0001f600"],
}
NUMBERS = [0, 1, -1, 2, 5, 50, 63, 99, 127, 128, 200, 2000, 2003, 16383, 16384, 99999, -99999, 2**31 - 1, -2**31]
DOUBLES = [0.0, 1.0, -1.0, 100.0, 0.1, 1 / 3, -123.456, 36836.125, 1e6, 999999.5, 123456789.0, 1e-5, -2.5e-7, 1e300,
           float("inf"), float("-inf"), float("nan")]


def varint(value):
    groups = [value & 0x7F]
    while value := value >> 7:
        groups.append(value & 0x7F | 0x80)
    return bytes(reversed(groups))


def number(value):
    return varint(value & 0xFFFFFFFF)


def sized(data):
    return varint(len(data)) + data


def chunk(code, data, size=None):
    """A field. `size` is given when it is wrong."""
    return varint(code) + varint(len(data) if size is None else size & 0xFFFFFFFF) + data


def read_varint(data, position):
    value = 0
    while True:
        value = value << 7 | data[position] & 0x7F
        position += 1
        if data[position - 1] < 0x80:
            return value, position


class Maker:
    """Makes random files from the tables. All texts are valid in `encoding`: what becomes of
    other texts is a matter of the text module."""

    def __init__(self, tables, rng):
        self.structs = {struct.name: struct for struct in tables.structs}
        self.tables, self.rng = tables, rng
        self.encoding = "1252"

    def text(self):
        rng = self.rng
        length = rng.choice([0, 0, 1, 3, 8, 20, 130])
        text = "".join(rng.choice("\0\1\t\n\r\x1f&<>") if rng.random() < 0.1 else rng.choice("abcxyz ABC$09.!")
                       for _ in range(length))
        if length and rng.random() < 0.5:
            text += rng.choice(WORDS[self.encoding]) * rng.randrange(1, 20)
        return text.encode("utf-8" if self.encoding == "65001" else "cp" + self.encoding)

    def int(self):
        return self.rng.choice(NUMBERS) if self.rng.random() < 0.5 else self.rng.randrange(-5, 300)

    def commands(self, count):
        result = b""
        for _ in range(count):
            result += number(self.rng.randrange(1, 24000)) + number(self.rng.randrange(8)) + sized(self.text())
            parameters = [self.int() for _ in range(self.rng.randrange(8))]
            result += varint(len(parameters)) + b"".join(map(number, parameters))
        return result + bytes(4)

    def moves(self, count):
        result = b""
        for _ in range(count):
            code = self.rng.choice([32, 33, 34, 35, self.rng.randrange(1, 50)])
            result += varint(code) + (sized(self.text()) if code in (34, 35) else b"")
            result += b"".join(number(self.int()) for _ in range({32: 1, 33: 1, 34: 1, 35: 3}.get(code, 0)))
        return result

    def strings(self, count):
        gap = lambda: varint(0x800000000 - self.rng.randrange(1, 200)) if self.rng.random() < 0.3 else b""
        return b"".join(gap() + sized(self.text()) for _ in range(count))

    def value(self, kind, depth):
        rng = self.rng
        few = rng.choice([0, 1, 2, 3, 9])
        if kind == "Boolean":
            return rng.choice([b"\0", b"\1", b"\1", b"\2", number(self.int())])
        if kind in ("UInt8", "Int8", "Int16", "UInt32"):
            return rng.randbytes({"UInt8": 1, "Int8": 1, "Int16": 2, "UInt32": 4}[kind])
        if kind == "Double":
            return struct.pack("<d", rng.choice(DOUBLES) if rng.random() < 0.7 else rng.uniform(-1000, 1000))
        if kind in ("String", "DBString"):
            return self.text()
        if kind == "Vector<EventCommand>":
            return self.commands(few)
        if kind == "Vector<MoveCommand>":
            return self.moves(few)
        if kind == "Vector<DBString>":
            return self.strings(few)
        if kind == "Parameters":
            return rng.randbytes(12 * rng.choice([0, 1, 50, 99, 120]))
        if kind == "Equipment":
            return rng.randbytes(10)
        if kind == "Rect":
            return rng.randbytes(16)
        if kind == "EmptyBlock":
            return b""
        if kind.startswith(("Enum<", "Int32", "DatabaseVersion")) or kind.startswith("Ref<") and ":" not in kind:
            return number(self.int())
        if kind == "DBBitArray" or kind.startswith(("Vector<", "Ref<")):
            wide = 4 if "Int32" in kind else 2 if "Int16" in kind else 1
            return rng.randbytes(wide * (1 if kind.startswith("Ref<") else rng.choice([0, 1, 2, 7, 162])))
        if kind.endswith("_Flags"):
            return rng.randbytes(rng.choice([1, 1, 2, 3]))
        if kind.startswith("Array<"):
            return self.array(kind[6:-1].split(":")[0], few, depth)
        return self.struct(kind, depth)

    def array(self, name, count, depth):
        count = count if depth < 5 else 0
        has_id = self.structs[name].has_id
        return varint(count) + b"".join(
            (number(self.int()) if has_id and self.rng.random() < 0.2 else varint(i + 1) if has_id else b"")
            + self.struct(name, depth + 1) for i in range(count))

    def struct(self, name, depth=0, chance=None):
        rng = self.rng
        if chance is None:
            chance = rng.choice([0.1, 0.4, 0.9]) if depth < 3 else 0.2
        result = b""
        for field in self.rows(name):
            if rng.random() > chance:
                continue
            if field.size:
                data = number(self.int())
            elif self.encoding == "1252" and rng.random() < 0.02:  # a wrong size
                data = rng.randbytes(rng.randrange(40))
            else:
                data = self.value(field.type, depth)
            result += chunk(field.code, data)
            if rng.random() < 0.01:  # not known
                result += chunk(rng.randrange(0xE0, 0x400), rng.randbytes(rng.randrange(50)))
            if rng.random() < 0.01:  # once more, with another value
                result += chunk(field.code, number(self.int()) if field.size else self.value(field.type, depth))
        return result + b"\0"

    def file(self, kind, encoding):
        """A file and the encoding to read it with."""
        self.encoding = encoding
        if kind == "lmt":
            order = [self.int() for _ in range(self.rng.randrange(5))]
            return HEADERS[kind] + (self.array("MapInfo", self.rng.randrange(20), 1) + varint(len(order))
                                    + b"".join(map(number, order)) + number(self.int()) + self.struct("Start")), encoding
        data = self.struct(KINDS[kind], chance=0.7)
        if kind == "lsd" and self.rng.random() < 0.5:
            # The code page in the file (easyrpg_data.codepage) counts and not the option.
            page = self.rng.choice([int(encoding), int(encoding), int(encoding), 0, 4, 99999])
            data = data[:-1] + chunk(0xC8, chunk(0x02, varint(page)) + b"\0")
            encoding = "1252"
        return HEADERS[kind] + data, encoding

    def places(self):
        """How to put the content of a structure into a file: the kind and a function for each."""
        tree = {
            "MapInfo": ("lmt", lambda data: b"\1\1" + data + bytes(4)),
            "Start": ("lmt", lambda data: bytes(3) + data + b"\0"),
        }
        result = tree | {name: (kind, lambda data: data) for kind, name in KINDS.items() if kind != "lmt"}
        open_names = list(result)
        for outer in open_names:
            kind, wrap = result[outer]
            for field in self.rows(outer):
                name = field.type.removeprefix("Array<").removesuffix(">").split(":")[0]
                if field.size or name in result or self.structs.get(name, (0, 0, None))[2] is None:
                    continue
                start = b"" if name == field.type else b"\1\1" if self.structs[name].has_id else b"\1"
                result[name] = (kind, lambda data, wrap=wrap, code=field.code, start=start:
                                wrap(chunk(code, start + data + b"\0")))
                open_names.append(name)
        return result

    def edge_cases(self):
        """Every type of field with sizes that are too small or too large, repeated and cut off."""
        self.encoding = "1252"
        rng = self.rng
        places = self.places()
        by_type = collections.OrderedDict()
        for name in places:
            for field in self.rows(name):
                kind = rust_type(field.type)
                if field.size or field.type == "String":  # not the same as DBString
                    kind = "size" if field.size else field.type
                elif kind in places or kind[4:-1] in places:
                    kind = "list" if kind[4:-1] in places else "structure"
                elif kind.endswith("Flags"):
                    kind = "flags" if len(self.tables.flags[field.type[:-6]]) <= 8 else "more flags"
                by_type.setdefault(kind, []).append((name, field))
        for kind, fields in by_type.items():
            # Behind the end of the file only fields without an outer structure say something: the
            # original goes through 4 billion bytes that do not exist when it returns to one.
            outside = [(name, field) for name, field in fields if name in ("Map", "Database", "Save", "MapInfo", "Start")]
            chosen = [(*rng.choice(fields), False)] + ([(*rng.choice(outside), True)] if outside else [])
            for name, field, is_outside in chosen:
                value = lambda: number(self.int()) if field.size else self.value(field.type, 3)
                data = b"\x81\0" if kind == "bool" else max((value() for _ in range(5)), key=len)
                length = len(data)
                sizes = {0, 1, 2, 3, 6, 9, 40, length - 1, length + 1, length + 5, -1, -3}
                sizes |= {1 << 29, 1 << 31, -length - 6} if is_outside else set()
                if is_outside and kind == "bool":  # a flag can end before its start
                    sizes |= set(range(-12, 0))
                contents = {f"size{size}": chunk(field.code, data, size) for size in sorted(sizes)}
                contents["twice"] = chunk(field.code, data) + chunk(field.code, value())
                if is_outside and kind != "Parameters":  # all six curves would be undefined
                    contents["cut"] = chunk(field.code, data) + chunk(field.code, data[:length // 2], length)
                suffix, wrap = places[name]
                label = "".join(c if c.isalnum() else "_" for c in f"{kind}-{name}-{field.name}-{is_outside}")
                for title, content in contents.items():
                    after = b"" if title == "cut" else rng.choice([b"", self.struct(name)[:-1]])
                    file = HEADERS[suffix] + wrap(self.struct(name)[:-1] + content + after)
                    file = file[:file.rindex(content) + len(content)] if title == "cut" else file + bytes(200)
                    yield f"edge-{label}-{title}.{suffix}", file, "1252"

        # Numbers with too many groups.
        long = [bytes([first] + [0x80] * count + [5]) for count in range(11) for first in (0x80, 0x81, 0x8F, 0xFF)]
        yield "edge-numbers.lmt", HEADERS["lmt"] + b"\0" + varint(len(long)) + b"".join(long) + b"\5\0", "1252"
        suffix, wrap = places["SaveSystem"]
        strings = next(field.code for field in self.rows("SaveSystem") if field.type == "Vector<DBString>")
        for count in range(12):
            for title, size in ("text", b"\5"), ("gap", varint(0x800000000 - 3)):
                data = sized(b"first") + b"\x80" * count + size + b"abcde" + sized(b"last")
                yield f"edge-{title}-{count}.{suffix}", HEADERS[suffix] + wrap(chunk(strings, data)) + bytes(200), "1252"
        data = b"".join(varint(0x800000000 - rng.randrange(1, 4)) + sized(b"text %d" % i) for i in range(3000))
        yield f"edge-many-gaps.{suffix}", HEADERS[suffix] + wrap(chunk(strings, data)), "1252"

        # Only the length of the header counts, after its text was converted.
        for i, header in enumerate([b"\x0bLcfDataBas\xe4", b"\x0aLcfDataBas", b"\x0bLcfDataBasX",
                                    b"\x0bLcfMapUnit\0", b"\x0aLcfMapUnit\0", b"\x0bLcfSaveDat\0", b"\0LcfMapTree"]):
            yield f"edge-header-{i}.bin", header, "1252"

    def rows(self, name):
        return self.tables.fields.get(self.structs[name].base, []) + self.tables.fields[name]


def texts_of_database(headers):
    """The lines of `lcf texts` for a database with one item in each list: the texts that
    `ForEachString` visits, without those deeper than one level below the database."""
    def visits(name):
        text = (headers / f"{name.lower()}.h").read_text()
        return text[text.index("void ForEachString("):]
    kinds = re.findall(r"^\t\t(?:std::vector<)?(\w+)>? (\w+);", (headers / "database.h").read_text(), re.M)
    kinds = {member: kind for kind, member in kinds}
    lines = []
    for title, member in re.findall(r'"(\w+)", (?:i|-1), &obj, parent_ctx \};\s*ForEachString\(obj\.(\w+)', visits("database")):
        fields = re.findall(r'"(\w+)", -1, &obj, parent_ctx \};\s*f\(obj\.\w+, ', visits(kinds[member]))
        lines += [f"{title}.{field}\n" for field in fields]
    return "".join(lines)


def damage(rng, data):
    data = bytearray(data)
    for _ in range(rng.choice([1, 1, 2, 5])):
        if not data:
            break
        at = rng.randrange(len(data))
        kind = rng.randrange(5)
        if kind == 0:
            data[at] = rng.randrange(256)
        elif kind == 1:
            del data[max(at, 12):]
        elif kind == 2:  # another size
            data[at:at + 1] = rng.choice([b"\0", b"\1", b"\x7F", varint(rng.randrange(1 << 14)),
                                          varint(rng.randrange(1 << 24)), varint(rng.randrange(1 << 32))])
        elif kind == 3:
            del data[at:at + rng.randrange(1, 20)]
        else:
            data[at:at] = rng.randbytes(rng.randrange(1, 20))
    return bytes(data)


def without_large_chunks(data):
    """A database without its large parts, so that more of the damage is elsewhere."""
    position = 12
    result = data[:12]
    while position < len(data):
        start = position
        _, position = read_varint(data, position)
        length, position = read_varint(data, position)
        position += length
        if length < 100_000:
            result += data[start:position]
    return result


def limited(program, args, seconds):
    """Exit code and output, or None as code when the program was stopped."""
    limits = lambda: resource.setrlimit(resource.RLIMIT_AS, (MEMORY, MEMORY))
    try:
        done = subprocess.run([program, *map(str, args)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                              timeout=seconds, preexec_fn=limits)
        return done.returncode, done.stdout
    except subprocess.TimeoutExpired:
        return None, b""


class Damaged:
    """Compares files that can be damaged, one process for each."""

    def __init__(self, check, folder):
        self.check, self.folder = check, folder
        self.results = collections.Counter()

    def compare(self, name, data, encoding):
        path = self.folder / name
        path.write_bytes(data)
        args = ["lcf", "digest", "--encoding", encoding, path]
        result = limited(self.check.cpp, args, SECONDS_ORIGINAL), limited(self.check.rust, args, SECONDS_PORT)
        same = result[0] == result[1]
        port_ended = result[1][0] in (0, 1)
        if same or result[0][0] not in (0, 1) and port_ended:
            path.unlink()
        return name, *result

    def run(self, title, cases):
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            for name, original, port in pool.map(lambda case: self.compare(*case), cases):
                if original[0] is None:
                    kind = "the original took too long"
                elif original[0] not in (0, 1):
                    kind = "the original crashed"
                else:
                    kind = "read" if original[0] == 0 else "refused"
                    self.check.record(name, original, port)
                if original[0] not in (0, 1):
                    self.check.record(name, (True, b""), (port[0] in (0, 1), port[1] if port[0] is None else b""))
                self.results[title, kind] += 1

    def report(self):
        for (title, kind), count in sorted(self.results.items()):
            print(f"{title}, {kind}: {count}")
        for title in sorted({title for title, _ in self.results}):
            # Otherwise the comparison would say little.
            read, total = self.results[title, "read"], sum(n for (t, _), n in self.results.items() if t == title)
            self.check.record(f"enough of the {title} can be read", (True, b""), (read * 2 > total, b""))


def main():
    def options(parser):
        parser.add_argument("--saves", help="folder with saved games")
        parser.add_argument("--tables", help="folder generator/csv of liblcf")
        parser.add_argument("--keep", help="folder for the damaged files, those with differences stay there")

    check = Check.from_args(__doc__, options)
    options = check.options
    rng = random.Random(options.seed)

    check.same("names of the structures", ["lcf", "new-struct"])
    for name in check.run(check.rust, ["lcf", "new-struct"])[1].decode().split():
        for engine in ("2k", "2k3"):
            check.same(f"new-struct {name} {engine}", ["lcf", "new-struct", name, "--engine", engine])
    for kind in KINDS:
        check.same(f"new {kind}", ["lcf", "new", kind])
        for engine in ("2k", "2k3"):
            check.same(f"new {kind} {engine}", ["lcf", "new", kind, "--engine", engine])
    numbers = NUMBERS + [rng.randrange(-2**31, 2**31) for _ in range(500)]
    check.same("helpers", ["lcf", "helpers", *numbers])
    for args in (["dump"], ["dump", "/does-not-exist"], ["dump", __file__], ["new", "x"], ["new-struct", "X"], ["x"], []):
        check.same(f"wrong usage {args[:1]}", ["lcf", *args])

    files = [path for folder in (options.data, options.saves) if folder
             for path in sorted(Path(folder).rglob("*")) if path.suffix.lower()[1:] in KINDS]
    counts = collections.Counter(path.suffix.lower() for path in files)
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(options.keep or folder)
        folder.mkdir(exist_ok=True)
        for path in files:
            name = "/".join(path.parts[-3:])
            check.same(f"dump {name}", ["lcf", "dump", path])
            check.same(f"dump {name} 2k", ["lcf", "dump", "--engine", "2k", path])
            check.same(f"digest {name} 1251", ["lcf", "digest", "--encoding", "1251", path])
            for engine in ("2k", "2k3"):
                written = []
                for program in (check.cpp, check.rust):
                    out = folder / "rewritten"
                    result = check.run(program, ["lcf", "rewrite", "--engine", engine, path, out])
                    written.append((result[0], out.read_bytes()))
                    out.unlink()
                check.record(f"rewrite {name} {engine}", *written)
        check.same("unknown encoding", ["lcf", "digest", "--encoding", "no-such-encoding", *files[:2]])
        print("files:", ", ".join(f"{count} {suffix}" for suffix, count in sorted(counts.items())))

        damaged = Damaged(check, folder)
        rounds = options.rounds or 600
        kinds = list(KINDS)
        small = []
        tables = Path(options.tables or Path(options.data).resolve().parent / "liblcf/generator/csv")
        if not options.tables and not tables.is_dir():
            print("without --tables: no random files, no cases for the types of fields")
        else:
            maker = Maker(Tables(tables), rng)
            damaged.run("edge cases", maker.edge_cases())
            made = []
            for i in range(rounds // 2):
                kind, encoding = kinds[i % 4], rng.choice(["1252", *WORDS])
                made.append((f"random-{i}-{encoding}.{kind}", *maker.file(kind, encoding)))
            damaged.run("random files", made)
            headers = tables.parents[1] / "src/generated/lcf/rpg"
            if headers.is_dir():
                one = [chunk(field.code, b"\1\1\0") for field in maker.rows("Database")
                       if field.type.startswith("Array<") and not field.size]
                path = folder / "one-of-each.ldb"
                path.write_bytes(HEADERS["ldb"] + b"".join(one) + b"\0")
                expected = texts_of_database(headers).encode()
                print(expected.count(b"\n"), "texts of a database for translations")
                check.record("texts for translations", (0, expected), check.run(check.rust, ["lcf", "texts", path])[:2])
            else:
                print("without the headers of liblcf: no check of the texts for translations")
            # Damage makes texts invalid, which is a matter of the text module. In 1252 all are valid.
            small += [case for case in made if len(case[1]) < 5000 and "-1252." in case[0]]
        if rounds:
            real = [(path.name, path.read_bytes()) for path in files if path.stat().st_size < 30_000]
            real += [(path.name, without_large_chunks(path.read_bytes())) for path in files if path.suffix == ".ldb"]
            by_kind = [[case for case in group if case[0].endswith(kind)] for group in (real, small) for kind in kinds]
            by_kind = [group for group in by_kind if group]
            cases = []
            for i in range(rounds):
                name, data = rng.choice(by_kind[i % len(by_kind)])[:2]
                cases.append((f"damaged-{i}-{name}", damage(rng, data), "1252"))
            damaged.run("damaged files", cases)
        damaged.report()
    sys.exit(check.report())


if __name__ == "__main__":
    main()
