"""Makes PNG, BMP and XYZ files of all kinds, also damaged ones, for check_ops.py."""
import struct
import zlib

PASSES = [(0, 8, 0, 8), (4, 8, 0, 8), (0, 4, 4, 8), (2, 4, 0, 4), (0, 2, 2, 4), (1, 2, 0, 2), (0, 1, 1, 2)]
CHANNELS = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
DEPTHS = {0: (1, 2, 4, 8, 16), 2: (8, 16), 3: (1, 2, 4, 8), 4: (8, 16), 6: (8, 16)}


def deflate(data, level=6, bits=15):
    data = bytes(data)
    compressor = zlib.compressobj(level, zlib.DEFLATED, bits)
    return compressor.compress(data) + compressor.flush()


def chunk(name, content=b"", crc=None):
    crc = zlib.crc32(name + content) if crc is None else crc
    return struct.pack(">I", len(content)) + name + content + struct.pack(">I", crc)


def png(*chunks):
    return b"\x89PNG\r\n\x1a\n" + b"".join(chunks)


def header(width, height, depth, color, compression=0, filters=0, interlace=0):
    return chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, depth, color, compression, filters, interlace))


def pixels(rng, count):
    """Bytes with many repetitions and special values, as in images."""
    data = bytearray()
    while len(data) < count:
        kind = rng.random()
        if kind < 0.3:
            data += bytes([rng.choice([0, 0, 255, rng.randrange(256)])]) * rng.randint(1, 40)
        elif kind < 0.5 and data:
            start = rng.randrange(len(data))
            data += data[start:start + rng.randint(3, 300)]
        else:
            data += rng.randbytes(rng.randint(1, 12))
    return data[:count]


def lines(rng, width, height, depth, color, interlace, filters=(0, 1, 2, 3, 4)):
    """The filter does not matter for random pixels, so it is only written before the line."""
    data = bytearray()
    for x, step_x, y, step_y in PASSES if interlace else [(0, 1, 0, 1)]:
        columns, rows = -((x - width) // step_x), -((y - height) // step_y)
        if columns > 0:
            for _ in range(rows):
                data.append(rng.choice(filters))
                data += pixels(rng, (columns * CHANNELS[color] * depth + 7) // 8)
    return data


def split(rng, name, content):
    """The same content in several chunks, also empty ones."""
    chunks = []
    while content or not chunks:
        size = rng.choice([0, 1, 5, len(content), rng.randint(0, len(content))])
        chunks.append(chunk(name, content[:size]))
        content = content[size:]
    return b"".join(chunks)


def palette(rng, count):
    return chunk(b"PLTE", bytes(pixels(rng, 3 * count)))


def transparency(rng, depth, color):
    if color == 3:
        return chunk(b"tRNS", rng.randbytes(rng.randint(1, 2)))
    largest = (1 << depth) - 1
    values = [rng.choice([0, largest, rng.randint(0, largest), rng.randint(0, 0xffff)]) for _ in range(3 if color == 2 else 1)]
    return chunk(b"tRNS", b"".join(struct.pack(">H", value) for value in values))


def good_png(rng, color, depth, interlace, size=None):
    width, height = size or (rng.choice([1, 2, 3, 5, 7, 8, 9, 16, 33, 60]), rng.choice([1, 2, 3, 5, 8, 9, 17, 40]))
    chunks = [header(width, height, depth, color, interlace=interlace)]
    if rng.random() < 0.3:
        chunks.append(chunk(rng.choice([b"tEXt", b"gAMA", b"abCd", b"sRGB", b"iCCP", b"pHYs"]), rng.randbytes(rng.randint(0, 9))))
    if color == 3:
        chunks.append(palette(rng, rng.choice([2, 4, 16, 16, min(256, 1 << depth), rng.randint(1, 256)])))
    elif rng.random() < 0.1:
        chunks.append(palette(rng, 3))
    if color not in (4, 6) and rng.random() < 0.5:
        chunks.append(transparency(rng, depth, color))
    data = deflate(lines(rng, width, height, depth, color, interlace), rng.choice([0, 1, 6, 9]))
    chunks.append(chunk(b"IDAT", data) if rng.random() < 0.6 else split(rng, b"IDAT", data))
    if rng.random() < 0.2:
        chunks.append(chunk(rng.choice([b"tEXt", b"tIME", b"zzZz"]), b"after"))
    return png(*chunks, chunk(b"IEND"))


def odd_pngs(rng):
    """Files with a mistake in one chunk, or an order that is not usual."""
    head, colors, end = header(9, 7, 8, 3), palette(rng, 9), chunk(b"IEND")
    raw = lines(rng, 9, 7, 8, 3, 0)
    data = deflate(raw)
    image = chunk(b"IDAT", data)
    text = chunk(b"tEXt", b"a\0b")
    gray = header(9, 7, 8, 0)
    gray_image = chunk(b"IDAT", deflate(lines(rng, 9, 7, 8, 0, 0)))
    rgb, rgb_image = header(9, 7, 8, 2), chunk(b"IDAT", deflate(lines(rng, 9, 7, 8, 2, 0)))
    good = png(head, colors, image, end)
    yield "signature", [bytes([0]) + good[1:], good[:5] + b"\n" + good[6:], good[:4] + b"\0\0\0\0" + good[8:]]
    yield "header", [png(header(*args), colors, image, end) for args in (
        (0, 7, 8, 3), (9, 0, 8, 3), (1_000_001, 7, 8, 3), (9, 1_000_001, 8, 3), (2**31, 7, 8, 3), (9, 2**32 - 1, 8, 3),
        (9, 7, 3, 3), (9, 7, 16, 3), (9, 7, 4, 2), (9, 7, 8, 1), (9, 7, 8, 5), (9, 7, 8, 7), (9, 7, 8, 3, 1), (9, 7, 8, 3, 0, 1),
        (9, 7, 8, 3, 0, 64), (9, 7, 8, 3, 0, 0, 2))]
    wrong = {name: chunk(name, content, 5) for name, content in (
        (b"IHDR", head[8:-4]), (b"PLTE", colors[8:-4]), (b"IDAT", data), (b"IEND", b""), (b"tEXt", b"x"), (b"tRNS", b"\0\0"), (b"qqqq", b""))}
    yield "crc", [png(wrong[b"IHDR"], colors, image, end), png(head, wrong[b"PLTE"], image, end), png(head, colors, wrong[b"IDAT"], end),
                  png(head, colors, image, wrong[b"IEND"]), png(head, colors, wrong[b"tEXt"], image, end),
                  png(gray, wrong[b"tRNS"], gray_image, end), png(gray, wrong[b"tRNS"], chunk(b"tRNS", b"\0\xff"), gray_image, end),
                  png(head, colors, image, wrong[b"qqqq"], end), png(gray, wrong[b"PLTE"], gray_image, end),
                  png(rgb, wrong[b"PLTE"], rgb_image, end)]
    critical = chunk(b"ABCD", b"x")
    yield "order", [png(*chunks) for chunks in (
        (colors, head, image, end), (image,), (text, head, colors, image, end), (critical, head), (chunk(b"zzzz"), head, colors, image, end),
        (head, head, colors, image, end), (head, image, end), (head, colors, colors, image, end), (head, colors, end), (end,),
        (head, colors, image, colors, end), (gray, gray_image, colors, end), (gray, gray_image, colors, colors, end),
        (gray, colors, gray_image, end), (gray, colors, colors, gray_image, end), (gray, colors, gray_image, colors, end),
        (head, colors, image, head, end), (head, colors, image, critical, end), (head, critical, colors, image, end),
        (head, colors, image, text, image, end), (head, colors, image, image, end), (head, colors, image, chunk(b"IDAT"), end),
        (head, colors, image, end, critical), (head, colors, image, chunk(b"IEND", b"abc")), (head, colors, image, chunk(b"a1cd"), end),
        (chunk(b"\0\xffAB"), head), (head, colors, image, b"\xff\xff\xff\xffIEND"), (head, chunk(b"IHDR", b"x")), (chunk(b"IHDR", b"x" * 12), colors),
        (gray, chunk(b"tRNS", b"\0\0"), chunk(b"tRNS", b"\0\xff"), gray_image, end), (gray, chunk(b"tRNS", b"\0"), gray_image, end),
        (gray, chunk(b"tRNS", b"\0\0\0"), chunk(b"tRNS", b"\0\xff"), gray_image, end))]
    yield "palette", [png(head, chunk(b"PLTE", bytes(size)), image, end) for size in (0, 1, 2, 3, 4, 765, 768, 769, 771)]
    yield "palette of colors", [png(rgb, chunk(b"PLTE", bytes(size)), rgb_image, end) for size in (0, 1, 3, 768, 771)]
    streams = [data[:-1], data[:-4], data[:-5], data + b"x", data + data, b"", b"\x78", data[:-1] + bytes([data[-1] ^ 1]), b"\x79" + data[1:],
               b"\x88\x1c" + data[2:], b"\x77\x85" + data[2:], b"\x78\xbb\0\0\0\0" + data[2:], b"\x08\x1d" + data[2:], b"\x18\x19" + data[2:]]
    streams += [deflate(raw + bytes(size)) for size in (1, 100, 2000, 100_000)]
    streams += [deflate(raw[:-size]) for size in (1, 10, 11, len(raw))]
    streams += [deflate(raw[:20] + bytes([value]) + raw[21:]) for value in (4, 5, 255)]
    streams += [deflate(raw, 0)[:-1] + b"x", deflate(raw + b"abc")[:-1] + b"x"]
    yield "data", [png(head, colors, content, end) for stream in streams for content in (
        chunk(b"IDAT", stream), split(rng, b"IDAT", stream), chunk(b"IDAT", stream) + chunk(b"IDAT", b"more"))]


def damaged_data(rng):
    """Right chunks with a mistake in the compressed data."""
    color = rng.choice([0, 2, 3, 6])
    width, height = rng.choice([(9, 7), (40, 30), (200, 20), (3, 300)])
    data = bytearray(deflate(lines(rng, width, height, 8, color, 0), rng.choice([0, 1, 6, 9]), rng.choice([9, 12, 15])))
    kind = rng.random()
    if kind < 0.2:
        # Any codes: most of them are not possible
        start = rng.choice([b"\x05", b"\x04", b"\x03", b"\x02", b"\x01", b"\x06"])
        data[2:] = start + rng.randbytes(rng.randint(0, 300))
    elif kind < 0.9:
        for _ in range(rng.choice([1, 1, 2, 5])):
            at = rng.choice([rng.randrange(len(data)), min(rng.randrange(2, 60), len(data) - 1)])
            data[at] = rng.choice([data[at] ^ 1 << rng.randrange(8), rng.randrange(256)])
    else:
        del data[rng.randrange(len(data)):]
    chunks = [header(width, height, 8, color)] + ([palette(rng, 256)] if color == 3 else [])
    pack = split if rng.random() < 0.3 else lambda _, name, content: chunk(name, content)
    return png(*chunks, pack(rng, b"IDAT", bytes(data)), chunk(b"IEND"))


def cut_pngs(rng):
    """Files that end in the content of a chunk. Without the next header the result is undefined."""
    for color, (width, height), level in ((2, (9, 7), 6), (3, (40, 30), 6), (2, (100, 100), 0), (0, (200, 200), 0), (3, (200, 200), 9)):
        chunks = [header(width, height, 8, color), *([palette(rng, 256)] if color == 3 else []),
                  chunk(b"IDAT", deflate(lines(rng, width, height, 8, color, 0), level))]
        start = 8
        for part in chunks:
            for _ in range(20 if part is chunks[-1] else 3):
                yield png(*chunks)[:start + rng.randrange(8, len(part))]
            start += len(part)
    # The original reads 8192 bytes at once, and what the last time left in its memory at the
    # end of the file. That has right lines here
    raw = b"".join(b"\0" + bytes(rng.randint(5, 255) for _ in range(255)) for _ in range(200))
    file = png(header(255, 200, 8, 0), chunk(b"IDAT", deflate(raw, 0)))
    for _ in range(20):
        yield file[:rng.randrange(8192, len(file) - 4)]


def small_window(rng, bits, declared):
    """Compressed with distances of `bits`, but another number in the file."""
    size = 1 << bits
    block = rng.randbytes(size - 300)
    if rng.random() < 0.5:
        width = 200
        raw = b"".join(b"\0" + block[i % 7 * 100:][:200] for i in range(40)) + b"".join(b"\0" + block[:200] for _ in range(size // 200 + 3))
    else:
        # Within a line more is possible than the window has
        width = rng.choice([700, 3000, 20000])
        length = rng.choice([250, 260, 500, 520, 1030, 2100, 4200, 9000])
        blocks = [rng.randbytes(length) for _ in range(rng.choice([1, 1, 4]))]
        raw = b"".join(b"\0" + (block * (width // length + 1))[:width] for block in blocks)
    data = bytearray(deflate(raw, 9, bits))
    data[0] = declared - 8 << 4 | 8
    data[1] = 31 - (data[0] << 8) % 31
    return png(header(width, len(raw) // (width + 1), 8, 0), chunk(b"IDAT", bytes(data)), chunk(b"IEND"))


def codes(lengths):
    """{symbol: (code, length)} of Huffman codes"""
    code, result = 0, {}
    for length in range(1, 16):
        for symbol, own in enumerate(lengths):
            if own == length:
                result[symbol] = code & (1 << length) - 1, length
                code += 1
        code <<= 1
    return result


def with_codes(literals, distances, symbols, code_lengths=None):
    """zlib data with codes that a compressor does not make. `literals` and `distances` are the lengths of the codes."""
    number = lambda value, count: "".join(str(value >> i & 1) for i in range(count))
    bits = number(1, 1) + number(2, 2)
    literals = literals + [0] * (257 - len(literals))
    lengths = literals + distances
    if code_lengths is None:
        # Every length from 0 to 15 with 4 bits
        code_lengths = [4] * 16 + [0] * 3
    own = codes(code_lengths)
    huffman = lambda table, symbol: "{:0{}b}".format(*table.get(symbol, (0, 1)))
    bits += number(len(literals) - 257, 5) + number(len(distances) - 1, 5) + number(15, 4)
    bits += "".join(number(code_lengths[i], 3) for i in (16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15))
    bits += "".join(huffman(own, length) for length in lengths)
    tables = codes(literals), codes(distances)
    bits += "".join(huffman(tables[kind], symbol) for kind, symbol in symbols)
    data = bytes(int(bits[i:i + 8][::-1], 2) for i in range(0, len(bits), 8))
    return b"\x78\x01" + data


def odd_codes():
    """Images with 69 empty pixels in a line. A match is 3 bytes long and copies the one before."""
    literal, match, end = [(0, 0)], [(0, 257), (1, 0)], [(0, 256)]
    literals = [1] + [0] * 255 + [2, 2]
    sum_of_empty = struct.pack(">I", zlib.adler32(bytes(70)))
    streams = [
        with_codes(literals, [1], literal + match * 23 + end),  # a single distance
        with_codes(literals, [2], literal + match * 23 + end),
        with_codes(literals, [1, 1], literal + match * 23 + end),
        with_codes(literals, [2, 2], literal + match * 23 + end),
        with_codes(literals, [1, 1, 1], literal + match * 23 + end),
        with_codes(literals, [0], literal * 70 + end),  # no distance
        with_codes(literals, [0], literal + match * 23 + end),
        with_codes(literals, [0, 1], literal + [(0, 257), (1, 1)] + literal * 66 + end),
        with_codes([1] + [0] * 255 + [1], [0], literal * 70 + end),
        with_codes([1] + [0] * 255 + [2], [0], literal * 70 + end),
        with_codes([0] * 256 + [1], [0], end),
        with_codes([1], [0], literal * 70),
        with_codes(literals, [1], literal + match * 23 + end, [0] * 19),  # no lengths of codes
        with_codes(literals, [1], literal + match * 23 + end, [1] + [0] * 18),
        with_codes(literals, [1], literal + match * 23 + end, [1, 2, 2] + [0] * 16),
        with_codes(literals, [1], literal + match * 23 + end, [1, 2, 3] + [0] * 16),
    ]
    return [png(header(69, 1, 8, 0), chunk(b"IDAT", stream + sum_of_empty), chunk(b"IEND")) for stream in streams]


def bmp(rng, width, height, depth, old=False, colors=0, planes=1, compression=0, size=40, offset=None, upwards=True):
    count = 1 << depth if old or colors == 0 else colors
    palette_data = bytes(pixels(rng, count * (3 if old else 4)))
    if rng.random() < 0.5:
        palette_data = bytes(rng.choice([0, 1, 255]) for _ in palette_data)
    size = 12 if old else size
    if old:
        info = struct.pack("<IHHHH", size, width, height, planes, depth)
    else:
        info = struct.pack("<IiiHHIIIIII", size, width, height if upwards else -height, planes, depth, compression, 0, 0, 0, colors, 0)
        info += bytes(max(size - 40, 0))
    offset = 14 + len(info) + len(palette_data) if offset is None else offset
    line = (width * depth + 31) // 32 * 4
    data = bytes(pixels(rng, line * height))
    file = b"BM" + struct.pack("<IHHI", 0, 0, 0, offset) + info + palette_data
    return file + bytes(max(offset - len(file), 0)) + data


def bmps(rng):
    yield "bmp", [bmp(rng, width, height, depth, upwards=upwards) for depth in (4, 8) for upwards in (True, False)
                  for width in (1, 2, 3, 4, 5, 7, 8, 9, 33) for height in (1, 2, 5)]
    yield "bmp header", [bmp(rng, 9, 5, depth, **options) for depth in (4, 8) for options in (
        dict(old=True), dict(size=108), dict(size=124), dict(colors=1), dict(colors=5), dict(colors=16), dict(colors=256), dict(colors=300),
        dict(offset=2000), dict(compression=1), dict(compression=2), dict(planes=0), dict(planes=2))]
    yield "bmp depth", [bmp(rng, 9, 5, 8)[:28] + struct.pack("<H", depth) + bmp(rng, 9, 5, 8)[30:] for depth in (0, 1, 2, 16, 24, 32, 65535)]
    good = bmp(rng, 9, 5, 8)
    yield "bmp size", [good[:63], good[:64][:40] + bytes(23), good[:18] + struct.pack("<ii", 0, 5) + good[26:], good[:18] + struct.pack("<ii", 5, 0) + good[26:],
                       good[:18] + struct.pack("<ii", -5, 5) + good[26:]]
    # The palette is in the pixels, whose colors are changed when they are the same as the first one
    yield "bmp overlap", [bmp(rng, 40, 20, depth, offset=54)[:54] + bytes(1024) + rng.randbytes(900) for depth in (4, 8)]


def xyz(width, height, data):
    return b"XYZ1" + struct.pack("<HH", width, height) + data


def xyzs(rng):
    def content(size):
        return bytes(pixels(rng, size))
    yield "xyz", [xyz(w, h, deflate(content(768 + w * h), level, bits)) for w, h in ((1, 1), (3, 7), (320, 240), (1, 500)) for level in (0, 6)
                  for bits in (9, 15)]
    yield "xyz size", [xyz(9, 5, deflate(content(size))) for size in (0, 1, 767, 768, 800, 768 + 44, 768 + 46, 2000)]
    good = xyz(9, 5, deflate(content(768 + 45)))
    yield "xyz damaged", [good[:size] for size in (4, 5, 7, 8, 9, 20, len(good) - 1)] + [good + b"abc", good[:-1] + bytes([good[-1] ^ 1]),
                                                                                         good[:8] + b"\x79" + good[9:], xyz(0, 5, good[8:]), xyz(5, 0, good[8:])]


def groups(rng, rounds):
    """Name and files."""
    for color, depths in DEPTHS.items():
        for depth in depths:
            for interlace in (0, 1):
                yield f"png {color} {depth} {interlace}", [good_png(rng, color, depth, interlace) for _ in range(12)]
    yield "png large", [good_png(rng, color, 8, interlace, (320, 240)) for color in DEPTHS for interlace in (0, 1)]
    yield from odd_pngs(rng)
    yield "window", [small_window(rng, bits, declared) for _ in range(4) for bits in (10, 12, 15) for declared in range(8, 17)]
    yield "cut", list(cut_pngs(rng))
    yield "codes", odd_codes()
    for i in range(rounds):
        yield f"damaged data {i}", [damaged_data(rng) for _ in range(100)]
    yield from bmps(rng)
    yield from xyzs(rng)
    yield "unknown", [b"abcd", b"abc", b"\0", b"BM", b"BMx", b"XYZ", b"XYZ2abcd", b"GIF89a", b"xPNG", b"xPN"]
