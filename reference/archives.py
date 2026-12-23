"""Writes ZIP, LZH and TAR archives byte by byte, also odd and wrong ones."""
import io
import zipfile
import zlib
from pathlib import Path


# ---- ZIP ----

def le(value, size):
    return (value & (1 << 8 * size) - 1).to_bytes(size, "little")


def deflate(data):
    pack = zlib.compressobj(9, zlib.DEFLATED, -15)
    return pack.compress(data) + pack.flush()


def zip_entry(name, data=b"", method=8, flags=0, packed=None, size=None, local=None, stored=None):
    """An entry for `zip_file`. `size` is a wrong size, `local` are other sizes in front
    of the file, `stored` is a wrong size of the packed data."""
    packed = packed if packed is not None else deflate(data) if method == 8 else data
    size = len(data) if size is None else size
    stored = len(packed) if stored is None else stored
    return name, method, flags, packed, stored, size, local or (stored, size)


def zip_file(entries, before=b"", comment=b"", extra=b"", offset=0):
    """Writes a ZIP archive byte by byte, also a wrong one."""
    body, directory = bytearray(before), bytearray()
    for name, method, flags, packed, stored, size, local in entries:
        start = len(body) + offset
        head = lambda sizes: le(flags, 2) + le(method, 2) + bytes(8) + le(sizes[0], 4) + le(sizes[1], 4)
        body += b"PK\3\4" + le(20, 2) + head(local) + le(len(name), 2) + le(len(extra), 2) + name + extra + packed
        directory += b"PK\1\2" + le(20, 2) * 2 + head((stored, size)) + le(len(name), 2) + le(len(extra), 2)
        directory += le(3, 2) + bytes(8) + le(start, 4) + name + extra + b"abc"
    end = b"PK\5\6" + bytes(4) + le(len(entries), 2) * 2 + le(len(directory), 4) + le(len(body) + offset, 4)
    return bytes(body + directory + end + le(len(comment), 2) + comment)


def python_zip(files, method=zipfile.ZIP_DEFLATED, folder="", folders=False, comment=b""):
    """What the usual programs write: names that are not ASCII are marked as UTF-8."""
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", method) as archive:
        if folders:
            for name in sorted({str(p) for n in files for p in Path(folder + n).parents} - {"."}):
                archive.writestr(name + "/", b"")
        for name, data in files.items():
            archive.writestr(folder + name, data)
        archive.comment = comment
    return out.getvalue()


# ---- LZH ----

class Bits:
    def __init__(self):
        self.text = []

    def add(self, value, count):
        if count:
            self.text.append(format(value, f"0{count}b"))

    def bytes(self):
        text = "".join(self.text)
        text += "0" * (-len(text) % 8)
        return int("1" + text, 2).to_bytes(len(text) // 8 + 1, "big")[1:]


def codes(lengths):
    """Canonical Huffman codes: value -> (code, length)."""
    result, code, last = {}, 0, 0
    for length, value in sorted((length, value) for value, length in enumerate(lengths) if length):
        code <<= length - last
        result[value], last = (code, length), length
        code += 1
    return result


def lzh_pack(data, method):
    """Packs with -lh5-, -lh6- or -lh7-, always with the same codes."""
    field, window, distances = {
        b"-lh5-": (4, 13, [3, 3] + [4] * 12), b"-lh6-": (5, 15, [4] * 16), b"-lh7-": (5, 16, [4] * 15 + [5] * 2),
    }[method]
    commands, distance_codes = codes([8, 8] + [9] * 508), codes(distances)
    steps, seen, at = [], {}, 0
    while at < len(data):
        key = data[at:at + 3]
        found, length = seen.get(key), 0
        seen[key] = at
        if len(key) == 3 and found is not None and at - found <= 1 << window:
            while length < 256 and at + length < len(data) and data[found + length] == data[at + length]:
                length += 1
        steps.append((data[at],) if length < 3 else (253 + length, at - found - 1))
        at += max(length, 1)
    bits = Bits()
    for first in range(0, len(steps), 60000):
        block = steps[first:first + 60000]
        bits.add(len(block), 16)
        # Lengths of the codes for the lengths: 1 for the lengths 8 and 9.
        for value, count in [(12, 5), (0, 9), (3, 2), (0, 12), (1, 3), (1, 3), (510, 9), (0, 2), ((1 << 508) - 1, 508)]:
            bits.add(value, count)
        bits.add(len(distances), field)
        for length in distances:
            bits.add(length, 3)
        for step in block:
            bits.add(*commands[step[0]])
            if len(step) == 2:
                size = step[1].bit_length()
                bits.add(*distance_codes[size])
                if size > 1:
                    bits.add(step[1] - (1 << size - 1), size - 1)
    return bits.bytes()


def crc16(data):
    crc = 0
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = crc >> 1 ^ (0xa001 if crc & 1 else 0)
    return crc


def lzh_entry(name, data, method=b"-lh0-", level=2, system=b"U", more=(), checksum=False, size=None, tail=b""):
    """A header of LZH with the packed data. `more` are extensions (kind, bytes)."""
    packed = data if method in (b"-lh0-", b"-lz4-", b"-lhd-", b"-pm0-") else lzh_pack(data, method)
    size = len(data) if size is None else size
    folder, _, base = name.rpartition(b"/")
    extensions = [(1, base)] if base else []
    extensions += [(2, folder.replace(b"/", b"\xff") + b"\xff")] if folder else []
    if level == 0:
        body = method + le(len(packed), 4) + le(size, 4) + bytes(4) + b" \0" + le(len(name), 1) + name + le(0, 2) + tail
        return le(len(body), 1) + le(sum(body), 1) + body + packed
    if level == 1:
        extensions = [e for e in extensions if e[0] == 2] + list(more)
        body = le(0, 1) + base + le(0, 2) + system
    else:
        extensions += list(more)
    if checksum:
        extensions.append((0, bytes(2)))
    width = 4 if level == 3 else 2
    chain = b"".join(le(len(d) + 1 + width, width) + bytes([kind]) + d for kind, d in extensions) + bytes(width)
    if level == 1:
        body = le(len(base), 1) + base + le(0, 2) + system + chain[:2]
        body = method + le(len(packed) + len(chain) - 2, 4) + le(size, 4) + bytes(4) + b" \1" + body
        head = le(len(body), 1) + le(sum(body), 1) + body + chain[2:]
    else:
        body = method + le(len(packed), 4) + le(size, 4) + bytes(4) + b" " + le(level, 1) + le(0, 2) + system
        total = 2 + len(body) + len(chain) + (4 if level == 3 else 0)
        if level == 2 and total % 256 == 0:
            # The first byte must not be zero, that would be the end of the archive.
            chain, total = chain + b"\0", total + 1
        head = le(4, 2) + body + le(total, 4) + chain if level == 3 else le(total, 2) + body + chain
    if checksum:
        # The checksum is the last extension, in front of the final size.
        at = len(head) - width - 2
        at -= 1 if level == 2 and head.endswith(b"\0\0\0") and le(len(head) - 1, 2)[0] == 0 else 0
        head = head[:at] + le(crc16(head), 2) + head[at + 2:]
    return head + packed


def lzh_file(files, encoding="ascii", **options):
    return b"".join(lzh_entry(n.encode(encoding), data, **options) for n, data in files.items()) + b"\0"


# ---- TAR ----

def tar_entry(name, data=b"", kind=b"0", folder=b"", size=None, magic=b"ustar\0"):
    """An entry for `tar_file`. `size` are other bytes for the field with the size."""
    size = b"%011o" % len(data) if size is None else size
    head = name.ljust(100, b"\0") + bytes(24) + size.ljust(12, b"\0") + bytes(20) + kind + bytes(100)
    head += magic.ljust(88, b"\0") + folder.ljust(155, b"\0")
    return head.ljust(512, b"\0") + data + bytes(-len(data) % 512)


def tar_file(entries, end=bytes(1024)):
    return b"".join(entries) + end


# ---- random archives ----

# What the parts of names in random headers of LZH are made of.
NAME_PARTS = [b"A", b"b", b"C", b"x", b"/", b"\\", b"|", b".", b"..", b"../", b"./", b"\0", b"dir", b"DIR", b" "]
NAME_WEIGHTS = [6, 6, 6, 3, 5, 3, 3, 2, 1, 2, 1, 0.4, 4, 4, 1]
# The methods with Huffman codes: bits for the number of distance codes, and how many
# there are for the window that is usual for the method.
LZH_METHODS = {b"-lh4-": (4, 13), b"-lh5-": (4, 14), b"-lh6-": (5, 16), b"-lh7-": (5, 17), b"-lhx-": (5, 20)}
# First value and extra bits of the codes of deflate.
COPY_LENGTHS = [(3 + i, 0) for i in range(8)] + [
    ((4 + i % 4 << i // 4 - 1) + 3, i // 4 - 1) for i in range(8, 28)] + [(258, 0)]
COPY_DISTANCES = [(1 + i, 0) for i in range(4)] + [((2 + i % 2 << i // 2 - 1) + 1, i // 2 - 1) for i in range(4, 30)]


def random_code(rng, values, total, longest):
    """The lengths of a complete Huffman code for some of the values below `total`,
    without zeros at the end."""
    leaves = [0]
    while len(leaves) < len(values):
        # The last one is often one of the longest.
        at = len(leaves) - 1 if rng.random() < 0.2 else rng.randrange(len(leaves))
        if leaves[at] < longest:
            leaves[at] += 1
            leaves.append(leaves[at])
    result = [0] * total
    for value, length in zip(values, leaves):
        result[value] = length
    return result[:max(values) + 1]


def length_steps(rng, lengths, ways):
    """How the lengths of a code are written: (kind, value, bits). `ways` returns the
    possible steps for a length: (kind, fewest, most, bits)."""
    steps, at = [], 0
    while at < len(lengths):
        end = at
        while end < len(lengths) and lengths[end] == lengths[at]:
            end += 1
        repeated = at > 0 and lengths[at - 1] == lengths[at]
        kind, fewest, most, bits = rng.choice([w for w in ways(lengths[at], repeated) if w[1] <= end - at])
        count = min(end - at, most)
        steps.append((kind, count - fewest, bits))
        at += count
    return steps


def lzh_steps(length, _repeated):
    return [(length + 2, 1, 1, 0)] if length else [(0, 1, 1, 0), (1, 3, 18, 4), (2, 20, 531, 9)]


def deflate_steps(length, repeated):
    return [(length, 1, 1, 0)] + [(17, 3, 10, 3), (18, 11, 138, 7)] * (length == 0) + [(16, 3, 6, 2)] * repeated


def random_lzh_data(rng, method):
    """Data with random codes for one of `LZH_METHODS`, and its size when unpacked."""
    field, distance_count = LZH_METHODS[method]
    bits, size = Bits(), 0

    def small_length(value):
        bits.add(min(value, 7), 3)
        if value >= 7:
            bits.add((1 << value - 6) - 2, value - 6)

    for _ in range(rng.choice([1, 1, 2, 4])):
        commands = rng.choice([range(256), range(256, 510), range(510), range(60, 70)])
        commands = rng.sample(commands, min(len(commands), rng.choice([1, 2, 5, 60, 300])))
        distances = rng.sample(range(distance_count), rng.choice([1, 2, 5, distance_count]))
        count = rng.choice([1, 3, 50, 1000])
        bits.add(count, 16)
        # A code with a single value has no lengths.
        command_codes = distance_codes = None
        if len(commands) == 1:
            for value, width in [(0, 5), (rng.randrange(31), 5), (0, 9), (commands[0], 9)]:
                bits.add(value, width)
        else:
            lengths = random_code(rng, commands, 510, 16)
            steps = length_steps(rng, lengths, lzh_steps)
            kinds = sorted({step[0] for step in steps})
            kind_codes = None
            if len(kinds) == 1:
                bits.add(0, 5)
                bits.add(kinds[0], 5)
            else:
                table = random_code(rng, kinds, 19, 16)
                kind_codes = codes(table)
                bits.add(len(table), 5)
                # After three lengths follows how many zeros are left out.
                skipped = 0
                while skipped < 3 and table[3 + skipped:4 + skipped] == [0]:
                    skipped += 1
                for at, length in enumerate(table):
                    if not 3 <= at < 3 + skipped:
                        small_length(length)
                    if at == 2:
                        bits.add(skipped, 2)
            bits.add(len(lengths), 9)
            for kind, value, width in steps:
                if kind_codes:
                    bits.add(*kind_codes[kind])
                bits.add(value, width)
            command_codes = codes(lengths)
        if len(distances) == 1:
            bits.add(0, field)
            bits.add(distances[0], field)
        else:
            lengths = random_code(rng, distances, distance_count, 16)
            bits.add(len(lengths), field)
            for length in lengths:
                small_length(length)
            distance_codes = codes(lengths)
        for _ in range(count):
            command, distance = rng.choice(commands), rng.choice(distances)
            if command_codes:
                bits.add(*command_codes[command])
            size += command - 253 if command > 255 else 1
            if command > 255:
                if distance_codes:
                    bits.add(*distance_codes[distance])
                if distance > 1:
                    bits.add(rng.getrandbits(distance - 1), distance - 1)
    return bits.bytes(), size


def random_lzh_file(rng, methods, files):
    """An archive with files "0", "1" and so on, packed with random codes."""
    out = []
    for number in range(files):
        method = rng.choice(methods)
        if method in LZH_METHODS:
            data, size = random_lzh_data(rng, method)
            size -= rng.choice([0, 0, 0, rng.randrange(size)])
        else:
            # Any bytes are valid for these.
            data = rng.randbytes(rng.choice([1, 5, 100, 3000]))
            size = rng.randrange(1, len(data) * rng.choice([1, 2, 6]) + 1)
            if method == b"-lz5-":
                # Lhasa makes something up if the archive ends inside of a code.
                size = min(size, len(data) * 8 // 9)
        out.append(lzh_entry(b"%d" % number, data, size=size).replace(b"-lh0-", method, 1))
    return b"".join(out) + rng.choice([b"", b"\0"])


def random_lzh_name(rng, japanese):
    parts = rng.choices(NAME_PARTS, NAME_WEIGHTS, k=rng.randrange(8))
    if japanese:
        parts.insert(rng.randrange(len(parts) + 1), rng.choice([b"\x83A", b"\xb1"]))
    name = b"".join(parts)
    # The original never ends if a path starts with a slash.
    return name if rng.random() < 0.02 else name.lstrip(b"/\\")


def random_lzh_extension(rng, japanese):
    kind = rng.choice([0, 1, 1, 1, 2, 2, 2, 2, 0x39, 0x3f, 0x41, 0x42, 0x50, 0x50, 0x50, 0x51, 0x52, 0x54, 0x7f, 0xcc])
    if kind == 0:
        return kind, rng.choice([b"\0\0", b"\0\0", bytes(rng.randrange(1, 5))])
    if kind == 1:
        return kind, random_lzh_name(rng, japanese)
    if kind == 2:
        return kind, random_lzh_name(rng, japanese).replace(b"/", b"\xff") + rng.choice([b"\xff", b"\xff", b""])
    if kind == 0x42:
        return kind, le(rng.randrange(20), 8) + le(rng.randrange(20), 8)
    if kind == 0x50:
        return kind, le(rng.choice([0o120777, 0o120777, 0o100644, 0o040755]), 2) + bytes(rng.randrange(2))
    return kind, rng.randbytes(rng.randrange(26))


def random_lzh_entry(rng, level, japanese):
    """An entry with random fields, but right checksums."""
    data = rng.randbytes(rng.choice([0, 1, 5, 12]))
    methods = [b"-lh0-"] * 6 + [b"-lhd-"] * 4 + [b"-lz4-", b"-pm0-", b"-lh2-", b"-lh3-", b"-lh9-"]
    fields = rng.choice(methods) + le(len(data), 4) + le(rng.choice([len(data)] * 4 + [rng.randrange(20)]), 4) + bytes(4)
    name = random_lzh_name(rng, japanese)
    if level == 0:
        # What some programs write after the checksum, `os9` with one byte that is
        # right or wrong.
        unix = b"U\0" + bytes(4) + le(rng.choice([0o120777, 0o100644]), 2) + bytes(4)
        os9 = b"9\x13" + bytes(7) + b"\xcc" + bytes(7) + bytes([rng.choice([0x13, 0x14])]) + bytes(4)
        tail = rng.choice([b"", b"", unix, b"U\1" + bytes(10), b"K" + unix[1:], os9, rng.randbytes(rng.randrange(24)), b"M" + bytes(20)])
        body = fields + b" \0" + le(len(name) + (rng.random() < 0.02), 1) + name + b"cr" + tail
        return le(len(body), 1) + le(sum(body), 1) + body + data

    system = bytes([rng.choice(b"\0MwWU2mAaJCFRT9K3H  XxA2Ma")])
    extensions = [random_lzh_extension(rng, japanese) for _ in range(rng.choice([0, 1, 2, 2, 3, 5]))]
    if level > 1 and rng.random() < 0.8:
        extensions.insert(rng.randrange(len(extensions) + 1), (1, name))
    width = 4 if level == 3 else 2
    chain = b"".join(le(len(d) + 1 + width, width) + bytes([kind]) + d for kind, d in extensions) + bytes(width)
    if level == 1:
        fields = fields[:5] + le(len(data) + len(chain) - 2, 4) + fields[9:]
        body = fields + b" \1" + le(len(name), 1) + name + b"cr" + system + chain[:2]
        head = le(len(body), 1) + le(sum(body), 1) + body + chain[2:]
    else:
        body = fields + b" " + le(level, 1) + b"cr" + system
        total = 2 + len(body) + len(chain) + (4 if level == 3 else 0)
        # Programs for OS-9 (68k) do not count the size itself.
        total -= 2 if system == b"K" and level == 2 and rng.random() < 0.8 else 0
        head = le(4, 2) + body + le(total, 4) + chain if level == 3 else le(total, 2) + body + chain
    checksums, at = [], len(head) - len(chain)
    for kind, value in extensions:
        if kind == 0 and len(value) > 1:
            checksums.append(at + width + 1)
        at += width + 1 + len(value)
    if checksums and rng.random() < 0.9:
        # Only the last one is compared.
        head = head[:checksums[-1]] + le(crc16(head), 2) + head[checksums[-1] + 2:]
    return head + data


class LowBits:
    """The bits of deflate start with the lowest one."""

    def __init__(self):
        self.value = self.size = 0

    def add(self, value, count):
        self.value |= (value & (1 << count) - 1) << self.size
        self.size += count

    def code(self, code, count):
        self.add(int(format(code, f"0{count}b")[::-1], 2), count)

    def bytes(self):
        return self.value.to_bytes((self.size + 7) // 8, "little")


def random_deflate_data(rng):
    """Data with random blocks and codes, sometimes slightly wrong, and its size when
    unpacked if it is right."""
    bits, size, wrong = LowBits(), 0, rng.random() < 0.3
    blocks = rng.choice([1, 1, 2, 3])
    for number in range(blocks):
        kind = rng.choice([0, 1, 2, 2, 2])
        bits.add(number == blocks - 1, 1)
        bits.add(kind, 2)
        if kind == 0:
            data = rng.randbytes(rng.choice([0, 1, 100]))
            bits.add(0, -bits.size % 8)
            for value, count in [(len(data), 16), (len(data) ^ 0xffff, 16), (int.from_bytes(data, "little"), 8 * len(data))]:
                bits.add(value, count)
            size += len(data)
            continue
        if kind == 1:
            commands, distances = range(286), range(30)
            lengths, distance_lengths = [8] * 144 + [9] * 112 + [7] * 24 + [8] * 8, [5] * 32
        else:
            commands = sorted({256, *rng.sample(range(286), rng.choice([1, 2, 20, 200]))})
            distances = rng.sample(range(30), rng.choice([1, 1, 2, 5, 30]))
            lengths = random_code(rng, commands, 286, 15) if len(commands) > 1 else [0] * 256 + [1]
            distance_lengths = random_code(rng, distances, 30, 15) if len(distances) > 1 else [0] * distances[0] + [1]
            if wrong:
                # Codes that are not complete, or too many.
                broken = rng.choice([lengths, distance_lengths, []])
                if broken:
                    broken[-1] = rng.randrange(1, 5)
                if rng.random() < 0.3:
                    distances, distance_lengths = [], [0]
            steps = length_steps(rng, lengths + distance_lengths, deflate_steps)
            kinds = sorted({step[0] for step in steps})
            kinds += [18 if kinds[0] != 18 else 0] if len(kinds) == 1 else []
            table = random_code(rng, kinds, 19, 7)
            table += [0] * (19 - len(table))
            order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]
            count = max(4, *(at + 1 for at, kind in enumerate(order) if table[kind]))
            bits.add(len(lengths) - 257, 5)
            bits.add(len(distance_lengths) - 1, 5)
            bits.add(count - 4, 4)
            for kind in order[:count]:
                bits.add(table[kind], 3)
            kind_codes = codes(table)
            for kind, value, width in steps:
                bits.code(*kind_codes[kind])
                bits.add(value, width)
        command_codes, distance_codes = codes(lengths), codes(distance_lengths)
        for _ in range(rng.choice([0, 3, 40, 400])):
            command = rng.choice(commands)
            if command < 256:
                bits.code(*command_codes[command])
                size += 1
            elif command > 256:
                length, width = COPY_LENGTHS[command - 257]
                near = [d for d in distances if COPY_DISTANCES[d][0] <= size or wrong and rng.random() < 0.01]
                if near:
                    distance = rng.choice(near)
                    first, distance_width = COPY_DISTANCES[distance]
                    more, further = rng.getrandbits(width), 0
                    if distance_width and first + (1 << distance_width) <= size:
                        further = rng.getrandbits(distance_width)
                    bits.code(*command_codes[command])
                    bits.add(more, width)
                    bits.code(*distance_codes[distance])
                    bits.add(further, distance_width)
                    size += length + more
        bits.code(*command_codes[256])
    data = bytearray(bits.bytes())
    if wrong and rng.random() < 0.3:
        data[rng.randrange(len(data))] ^= 1 << rng.randrange(8)
    if wrong and rng.random() < 0.2:
        del data[rng.randrange(len(data)):]
    return bytes(data), size
