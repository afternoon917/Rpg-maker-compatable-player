"""Compares what both engines find out about a RPG_RT.exe.

This script builds the programs itself: only headers, sections and resources, no code
that could run. Then it damages them. With --exe real ones are compared as well.
"""
import random
import re
import resource
import struct
import sys
import tempfile
import zlib
from pathlib import Path

from checklib import Check

X86, AMD64 = 0x14C, 0x8664
RVA = 0x1000
# Sizes of the section CODE of known programs and their neighbours
CODE_SIZES = [0, 0x9CC00, 0xB0000, 0xB0001, 0xC7400, 0xC73FF, 0xC8E00, 0xC9000, 0x1000, 0xFFFFFFFF]
VERSIONS = [(1, 6, 0, 0), (1, 6, 2, 5), (1, 0, 0, 0), (1, 0, 2, 0), (1, 0, 4, 9), (1, 0, 5, 0), (1, 0, 8, 0), (1, 0, 9, 1),
            (1, 1, 0, 0), (1, 1, 2, 0), (1, 1, 2, 1), (1, 2, 0, 0), (2, 0, 0, 0), (0, 0, 0, 0), (257, 6, 1, 1), (0xFFFF,) * 4]
PORT = Path(__file__).parent.parent / "rust/src/setup/exe_reader.rs"
# What a patch leaves in the code, for the sizes above
MARKS = [(0x9CC00, 0x07DAA6, b"XXX"), (0xC8E00, 0x08EBE0, b"NoTitolo"), (0xC8E00, 0x09D279, b"XXX"), (0xC9000, 0x09C5AD, b"XXX")]


def utf16(text):
    return text.encode("utf-16-le")


def tree(entries, at=0):
    """A table of resources. `entries` has pairs of a number or a name and a value: a list
    for another table or bytes. `at` is the place of the table in the section."""
    named = [entry for entry in entries if isinstance(entry[0], str)]
    entries = named + [entry for entry in entries if not isinstance(entry[0], str)]
    out = bytearray(struct.pack("<12xHH", len(named), len(entries) - len(named)) + bytes(8 * len(entries)))
    for index, (key, value) in enumerate(entries):
        if isinstance(key, str):
            name = at + len(out) | 1 << 31
            out += struct.pack("<H", len(key)) + utf16(key)
        else:
            name = key
        out += bytes(-len(out) % 4)
        offset = at + len(out)
        if isinstance(value, list):
            out += tree(value, offset)
            offset |= 1 << 31
        else:
            out += struct.pack("<IIII", RVA + offset + 16, len(value), 0, 0) + value
        struct.pack_into("<II", out, 16 + 8 * index, name, offset)
    return bytes(out)


def version_info(version, strings=()):
    a, b, c, d = version
    # The version of the file, which nobody reads, and that of the product
    fixed = struct.pack("<II4H4H", 0xFEEF04BD, 0x10000, 7, 7, 7, 7, b, a, d, c) + bytes(28)
    return struct.pack("<HHH", 0x200, 52, 0) + utf16("VS_VERSION_INFO\0") + bytes(2) + fixed + b"".join(map(utf16, strings))


def with_crc(data, wanted):
    """`data` and four bytes that lead to this CRC-32."""
    table = [0] * 256
    for index in range(256):
        value = index
        for _ in range(8):
            value = value >> 1 ^ (0xEDB88320 if value & 1 else 0)
        table[index] = value
    by_top = {value >> 24: index for index, value in enumerate(table)}
    state = wanted ^ 0xFFFFFFFF
    for _ in range(4):
        index = by_top[state >> 24]
        state = (state ^ table[index]) << 8 | index
    data += struct.pack("<I", state ^ zlib.crc32(data) ^ 0xFFFFFFFF)
    assert zlib.crc32(data) == wanted
    return data


def program(resources, code_size=0xB0000, code=b"", machine=X86, others=(), resource_rva=RVA):
    """`others`: names and sizes of further sections. The code comes last and is shorter in
    the file than its header tells."""
    magic, directories = (0x10B, 0x60) if machine != AMD64 else (0x20B, 0x70)
    optional = struct.pack("<H", magic).ljust(directories, b"\0") + bytes(16) + struct.pack("<II", resource_rva, len(resources))
    optional = optional.ljust(directories + 16 * 8, b"\0")
    sections = [(b".rsrc", RVA, resources, len(resources))]
    rva = 0x1000000
    for name, size in others:
        sections.append((name, rva, b"", size))
        rva += 0x1000000
    sections.append((b"CODE", rva, code, code_size))
    head = b"MZ".ljust(0x3C, b"\0") + struct.pack("<I", 0x80)
    head = head.ljust(0x80, b"\0") + b"PE\0\0" + struct.pack("<HHIIIHH", machine, len(sections), 0, 0, 0, len(optional), 0) + optional
    offset = len(head) + 40 * len(sections)
    body = b""
    for name, rva, data, size in sections:
        head += struct.pack("<8sIIII16x", name, size, rva, len(data), offset + len(body))
        body += data
    return head + body


def logos(names, content=b"XYZ1 and the picture"):
    return ("XYZ", [(name, [(0, content + bytes([index]))]) for index, name in enumerate(names)])


def exfont(rng):
    """The extra font as the resources have it: a BMP without the header of the file."""
    header = rng.choice([40, 40, 40, 12, 108, 0, 41])
    depth = rng.choice([8, 8, 8, 4, 1, 24])
    colors = rng.choice([0, 1, 16, 256, 257, 0xFFFFFFFF])
    if header == 12:
        data = struct.pack("<IHHHH", header, 156, 48, 1, depth)
    else:
        data = struct.pack("<IiiHHIIiiII", header, 156, 48, 1, depth, 0, 0, 0, 0, colors, 0)
    data += bytes(rng.randrange(256) for _ in range(rng.choice([0, 3, 40, 2000])))
    data = data[:rng.choice([len(data)] * 8 + [0, 3, 14, 33])]
    name = rng.choice(["EXFONT"] * 8 + ["EXFONT2", "exfont", "OTHER"])
    value = rng.choice([[(1033, data)], [(1033, data)], data])
    others = rng.choice([[], [(1, b"first")], [("A", b"first")]])
    return 2, [*others, (name, value)]


def random_program(rng):
    names = rng.choice([[], ["LOGO"], ["LOGO1"], ["LOGO2"], ["LOGO1", "LOGO2", "LOGO3"], ["LOGO1", "LOGO3"], ["LOGO", "LOGO2", "LOGO3"],
                        [f"LOGO{number}" for number in range(1, 13)], ["logo1"], ["LOGO1", "OTHER"]])
    resources = [logos(names, rng.choice([b"XYZ1 and the picture", b"XYZ1 and the picture", b"BM", b"XYZ", b"XYZ2 and the picture"]))] if names else []
    if rng.random() < 0.1:
        resources.append(("MORE", [(1, b"something")]))
    if rng.random() < 0.8:
        strings = rng.choice([(), ("StringFileInfo", "RPG_RT"), ("StringFileInfo", "xx", "EasyRPGPlayer"), ("EasyRPGPlayer", "StringFileInfo"),
                              ("StringFileInfo", "Maniacs, v220618"), ("StringFileInfo", "Maniacs, v5"), ("StringFileInfo", "Maniacs, v-12ab"),
                              ("StringFileInfo", "Maniacs, v")])
        version = version_info(rng.choice(VERSIONS), strings)
        if rng.random() < 0.05:
            version = version.replace(b"\xBD\x04", b"\0\0")
        resources += [(3, [(1, b"icon")]), (16, [(rng.choice([1, 1, 1, 1, 2]), rng.choice([version, [(1033, version)], [(1033, version)]]))])]
    if rng.random() < 0.4:
        resources.append(exfont(rng))
    code_size, code = rng.choice(CODE_SIZES), b""
    marks = [(offset, mark) for size, offset, mark in MARKS if size == code_size and rng.random() < 0.7]
    if marks:
        code = bytearray(code_size)
        for offset, mark in marks:
            code[offset:offset + len(mark)] = mark if rng.random() < 0.8 else mark[:-1] + b"-"
    others = rng.sample([(b"CHERRY", 0x10000), (b"CHERRY", 0x10001), (b"CHERRY", 0), (b"GEEP", 0x200), (b"GEEP", 0), (b"UPX0", 0x1000),
                         (b".text", 0x1000), (b"CODE", 0x500)], rng.randrange(4))
    others += [(b".data", 0x10)] * rng.choice([0, 0, 0, 8, 12])
    machine = rng.choice([X86, X86, X86, AMD64, 0x1C0])
    return program(tree(resources), code_size, bytes(code), machine, others, rng.choice([RVA] * 9 + [0]))


def damage(rng, data):
    """Changes a few numbers, most of them in the headers, or cuts the file."""
    data = bytearray(data)
    if rng.random() < 0.2:
        return bytes(data[:rng.randrange(len(data))])
    for _ in range(rng.randrange(1, 4)):
        at = rng.randrange(min(len(data), rng.choice([0x90, 0x300, 0x800, len(data)])))
        value = rng.choice([0, 1, 0xFF, 0x7F, rng.randrange(256)])
        data[at:at + rng.choice([1, 1, 2, 4])] = bytes([value]) * rng.choice([1, 1, 2, 4])
    return bytes(data)


def main():
    check = Check.from_args(__doc__, lambda parser: parser.add_argument("--exe", nargs="*", default=[], help="real programs"))
    # Damaged sizes make the original ask for gigabytes
    _, most = resource.getrlimit(resource.RLIMIT_AS)
    resource.setrlimit(resource.RLIMIT_AS, (4 << 30, most))
    rng = random.Random(check.options.seed)
    crashes = 0
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "RPG_RT.exe"

        def compare(name, data):
            nonlocal crashes
            path.write_bytes(data)
            original, port = (check.run(program, ["exe", path]) for program in (check.cpp, check.rust))
            if original[0] < 0:
                # The port must handle it
                crashes += 1
                original = port if port[0] in (0, 1) else original
            check.record(name, original[:2], port[:2], original[2], port[2])

        known = re.search(r"KNOWN_LOGOS.*?;.*?;", PORT.read_text(), re.DOTALL)[0]
        known = [int(crc, 16) for crc in re.findall(r"0x(\w{8})", known)]
        for crc in [*known, 0x12345678]:
            logo = with_crc(b"XYZ1 and the picture", crc)
            compare(f"logo {crc:08x}", program(tree([("XYZ", [("LOGO1", [(0, logo)])])])))
        for version in VERSIONS:
            for names in [], ["LOGO1"], ["LOGO1", "LOGO2", "LOGO3"]:
                for code_size in CODE_SIZES:
                    resources = [logos(names)] if names else []
                    compare(f"{version} {len(names)} logos {code_size:x}",
                            program(tree([*resources, (16, [(1, [(0, version_info(version))])])]), code_size))
        for names in [], ["LOGO1"], ["LOGO1", "LOGO2"], ["LOGO1", "LOGO2", "LOGO3"]:
            for code_size in CODE_SIZES:
                compare(f"no version, {len(names)} logos {code_size:x}", program(tree([logos(names)] if names else []), code_size))
        for number in range(check.options.rounds or 1500):
            data = random_program(rng)
            compare(f"random {number}", data)
            compare(f"damaged {number}", damage(rng, data))
        compare("empty", b"")
    for name in check.options.exe:
        check.same(name, ["exe", name])
    print(f"the original crashed for {crashes} files")
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
