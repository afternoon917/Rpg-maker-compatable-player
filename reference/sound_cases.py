#!/usr/bin/env python3
"""Random lists of commands for `headless sound`, with the sound files that they use.

Both programs (the original and the port) run the lists, and every line that they print has
to be equal. compare_sound.sh does that.

  sound_cases.py OUT_FOLDER --seed N --count N [--games FOLDER]

OUT_FOLDER/files gets the sound files and OUT_FOLDER/NNNN.txt the lists, numbered from 0.
With --games the lists also use the .ogg, .mp3, .mid and .wav files below that folder.

The paths in the lists are absolute, so a program can run them from any folder. The same seed
(and the same --games folder and OUT_FOLDER) gives the same files. List 17 is the same
whatever --count is. Every list makes between 1 and 20 seconds of sound.

Three kinds of lists: mostly the mixer as a game uses it (bgm, se, fades, changes while it
plays), then decoders alone (open, read, rewind, loop), then files that do not exist or are
no sound. Left out, because other comparisons are needed for them: the commands of the MIDI
message printer (midi...), of the FM synthesizer (fm...) and soundfont.

What the lists avoid because the original cannot do it: `decode 0` (an assert), a pitch below
1 (the resampler gets a ratio of nothing) or so low for a file of a low rate or with many
channels that the resampler takes nothing from its whole buffer (it then writes past it, see
`lowest_pitch`), a change of the pitch while a file with an odd rate plays (the resampler
overflows and crashes, see `keeps_pitch`), and `read`, `rewind` and `loop` when no decoder
is open (the original calls that a bad command), and `decode` before the first `stop` of a
speaker (the original then tells an unset value as `playing=`; so every list starts with
`stop`, and `stop` follows every `reset`). `read` and its friends are therefore only
used after files that are known to open.

And where the port is different on purpose: a MIDI file as sound effect (the original plays it at
1% speed, which takes minutes), and a volume below 0 for music (a MIDI file then has another
volume on a PC than on a phone). The port also opens music for which there is no free channel, so
now and then a list differs by a line about that file.
"""

import argparse
import math
import random
import struct
from pathlib import Path

RATE = 44100  # frames in a second that the loudspeaker of `headless sound` takes
BUFFER = 735  # frames of one 60th of a second
COMMON_RATES = [8000, 11025, 16000, 22050, 32000, 44100, 48000]
ODD_RATES = [1000, 8001, 11111, 12345, 22049, 37800, 44099, 44101, 47999, 96000]


class Sound:
    """A file for the lists"""

    def __init__(self, path, group, opens, per_second=2 * RATE):
        self.path = path
        self.group = group  # "wav", "midi", "bad", ..., see `Choice`
        self.opens = opens  # a decoder can be read after `open`
        self.per_second = per_second  # samples of all channels in a second
        # Whether `bgm` may be used. "covered": only on empty channels, and `stop` has to
        # follow before anything can ask the broken music for its rate, see `bad_list`.
        self.bgm = "any"
        self.lowest_pitch = 1
        self.keeps_pitch = False  # `pitch` must not change while it plays


# ---------------------------------------------------------------- WAV

def samples(rng, kind, frames, channels, rate):
    """`frames * channels` numbers between -1 and 1"""
    loud = rng.choice([1.0, 1.0, 0.9, 0.6, 0.3, 0.05])
    values = []
    pitches = [rng.choice([50, 110, 440, 1000, 3000, 7000, rate / 2.2]) for _ in range(channels)]
    halves = [rng.randint(1, 200) for _ in range(channels)]
    for i in range(frames):
        for c in range(channels):
            if kind == "sine":
                values.append(loud * math.sin(2 * math.pi * pitches[c] * i / rate))
            elif kind == "noise":
                values.append(loud * rng.uniform(-1, 1))
            elif kind == "square":
                values.append(loud if (i // halves[c]) % 2 == 0 else -loud)
            elif kind == "silence":
                values.append(0.0)
            elif kind == "full-up":
                values.append(1.0)
            elif kind == "full-down":
                values.append(-1.0)
            else:  # full scale, the sign changes every frame
                values.append(1.0 if (i + c) % 2 == 0 else -1.0)
    return values


def pcm(values, bits):
    if bits == 8:
        return bytes(max(0, min(255, int(v * 128 + 128))) for v in values)
    limit = 1 << (bits - 1)
    whole = [max(-limit, min(limit - 1, int(v * limit))) for v in values]
    if bits == 16:
        return struct.pack("<%dh" % len(whole), *whole)
    return b"".join(v.to_bytes(bits // 8, "little", signed=True) for v in whole)


def chunk(name, body, size=None):
    pad = b"\0" if len(body) % 2 else b""
    return name + struct.pack("<I", len(body) if size is None else size) + body + pad


def fmt_chunk(tag, channels, rate, block, bits, more=b""):
    body = struct.pack("<HHIIHH", tag, channels, rate, rate * block & 0xFFFFFFFF, block, bits)
    return chunk(b"fmt ", body + more)


def riff(*chunks):
    body = b"WAVE" + b"".join(chunks)
    return b"RIFF" + struct.pack("<I", len(body)) + body


def wav_bytes(rng, kind, frames, channels, rate, bits):
    data = pcm(samples(rng, kind, frames, channels, rate), bits)
    block = channels * bits // 8
    return riff(fmt_chunk(1, channels, rate, block, bits), chunk(b"data", data))


def lowest_pitch(data):
    """The lowest pitch at which the original can play this file.

    Its resampler (`AudioResampler::FillBufferDifferentRate`) holds 512 samples. If the
    frames made from a full buffer need less than one frame of it, it counts the old samples
    again, gets a negative space and crashes. Half of that limit is kept as a margin.
    """
    at = data.find(b"fmt ")
    if data[:4] != b"RIFF" or at < 0 or at + 16 > len(data):
        return 1
    channels, rate = struct.unpack_from("<HI", data, at + 10)
    held = max(1, 512 // max(channels, 1))
    return max(1, min(100, math.ceil(2 * RATE * 100 / (max(rate, 1) * held))))


def keeps_pitch(data):
    """Whether the original may crash when the pitch of this playing file changes.

    speexdsp computes with 32 bit numbers when its ratio changes, which is too little if the
    rate of the file and 44100 have only a small common divisor (11111, 22049, 47999 ...).
    """
    at = data.find(b"fmt ")
    if data[:4] != b"RIFF" or at < 0 or at + 16 > len(data):
        return False
    return math.gcd(struct.unpack_from("<I", data, at + 12)[0], RATE) < 50


def frame_count(rng, rate):
    pick = rng.random()
    if pick < 0.12:
        return rng.choice([0, 1, 2, 3, 7, 10, 100])
    if pick < 0.30:  # ends exactly at the end of a buffer of the loudspeaker
        return BUFFER * rng.choice([1, 1, 2, 3, 10, 30, 60])
    if pick < 0.42:  # ends exactly at the end of a block of `DecodeAll` (8192 bytes)
        return rng.choice([2048, 4096, 8192]) * rng.choice([1, 1, 2, 3, 5])
    if pick < 0.75:
        return rng.randint(1, rate // 2)
    return rng.randint(rate // 2, 3 * rate)


def odd_wavs(rng):
    """WAV files that are unusual or damaged. Yields name, bytes and whether it surely opens."""
    base = pcm(samples(rng, "noise", 3000, 2, 22050), 16)
    fmt = fmt_chunk(1, 2, 22050, 4, 16)
    yield "data too short", riff(fmt, chunk(b"data", base[:5001], len(base))), True
    yield "data size huge", riff(fmt, chunk(b"data", base[:4000], 0xFFFFFFFF)), True
    yield "data size odd", riff(fmt, chunk(b"data", base[:4003])), True
    yield "data empty", riff(fmt, chunk(b"data", b"")), True
    yield "data smaller than file", riff(fmt, chunk(b"data", base, 1000)), True
    yield "more chunks", riff(chunk(b"LIST", b"abc"), fmt, chunk(b"fact", b"1234"),
                              chunk(b"data", base), chunk(b"junk", bytes(99))), True
    yield "riff size wrong", b"RIFF\x04\0\0\0WAVE" + fmt + chunk(b"data", base), False
    yield "fmt longer", riff(fmt_chunk(1, 2, 22050, 4, 16, b"\0\0"), chunk(b"data", base)), True
    extensible = struct.pack("<HHIH", 22, 16, 3, 1) + bytes.fromhex("000000001000800000aa00389b71")
    yield "extensible", riff(fmt_chunk(0xFFFE, 2, 22050, 4, 16, extensible), chunk(b"data", base)), True
    for bits in (24, 32):
        data = pcm(samples(rng, "noise", 2000, 2, 32000), bits)
        yield "%d bit" % bits, riff(fmt_chunk(1, 2, 32000, bits // 4, bits), chunk(b"data", data)), True
    floats = [rng.choice([rng.uniform(-1, 1), 1.0, -1.0, 1.5, -3.0]) for _ in range(5000)]
    yield "float", riff(fmt_chunk(3, 1, 44100, 4, 32), chunk(b"data", struct.pack("<5000f", *floats))), True
    noise = rng.randbytes(8192)
    yield "a law", riff(fmt_chunk(6, 1, 8000, 1, 8), chunk(b"data", noise)), True
    yield "mu law", riff(fmt_chunk(7, 2, 11025, 2, 8), chunk(b"data", noise)), True
    for channels in (1, 2):
        block = 256 * channels
        coefficients = [(256, 0), (512, -256), (0, 0), (192, 64), (240, 0), (460, -208), (392, -232)]
        more = struct.pack("<HHH", 32, (256 - 7) * 2 + 2, 7)
        more += b"".join(struct.pack("<hh", *pair) for pair in coefficients)
        blocks = b"".join(
            bytes(rng.randrange(7) for _ in range(channels))
            + struct.pack("<%dh" % (3 * channels), *([200] * channels + [0] * (2 * channels)))
            + rng.randbytes(block - 7 * channels) for _ in range(12))
        yield "ms adpcm %d" % channels, riff(fmt_chunk(2, channels, 22050, block, 4, more),
                                            chunk(b"data", blocks)), True
        blocks = b"".join(
            b"".join(struct.pack("<hBB", rng.randint(-999, 999), rng.randrange(89), 0)
                     for _ in range(channels))
            + rng.randbytes(block - 4 * channels) for _ in range(12))
        more = struct.pack("<HH", 2, (256 - 4) * 2 + 1)
        yield "ima adpcm %d" % channels, riff(fmt_chunk(0x11, channels, 22050, block, 4, more),
                                             chunk(b"data", blocks)), True
    for channels in (3, 6):
        data = pcm(samples(rng, "noise", 9000, channels, 22050), 16)
        yield "%d channels" % channels, riff(
            fmt_chunk(1, channels, 22050, 2 * channels, 16), chunk(b"data", data)), True
    # Damaged in the header: whether they open is for the programs to say
    whole = riff(fmt, chunk(b"data", base[:400]))
    for length in (4, 8, 12, 20, 30, 36, 40, 43, 44, 45):
        yield "cut at %d" % length, whole[:length], False
    yield "no fmt", riff(chunk(b"data", base[:400])), False
    yield "no data", riff(fmt), False
    yield "rate 0", riff(fmt_chunk(1, 1, 0, 2, 16), chunk(b"data", base[:400])), False
    yield "no channels", riff(fmt_chunk(1, 0, 8000, 0, 16), chunk(b"data", base[:400])), False
    yield "unknown format", riff(fmt_chunk(0x55, 2, 8000, 4, 16), chunk(b"data", base[:400])), False
    # Numbers in the header that do not fit together: channels, rate, bytes of a frame, bits
    for name, channels, rate, block, bits in [
            ("60 channels", 60, 22050, 120, 16), ("300 channels", 300, 22050, 600, 16),
            ("rate 384000", 1, 384000, 2, 16), ("rate huge", 2, 0xFFFFFFFF, 4, 16),
            ("block 0", 2, 22050, 0, 16), ("block 3", 2, 22050, 3, 16), ("block 7", 1, 22050, 7, 16),
            ("12 bit", 2, 22050, 4, 12), ("0 bit", 2, 22050, 4, 0), ("64 bit", 1, 22050, 8, 64)]:
        yield name, riff(fmt_chunk(1, channels, rate, block, bits), chunk(b"data", base[:4800])), False


# ---------------------------------------------------------------- MIDI

def variable(number):
    out = [number & 0x7F]
    while number >= 0x80:
        number >>= 7
        out.append(0x80 | (number & 0x7F))
    return bytes(reversed(out))


def track_bytes(rng, events, running=0.7):
    """`events`: pairs of a time in ticks and the bytes of a message"""
    out, last, status = bytearray(), 0, 0
    for time, message in sorted(events, key=lambda event: event[0]):
        out += variable(time - last)
        last = time
        if message[0] < 0xF0:
            if message[0] == status and rng.random() < running:  # running status
                out += message[1:]
            else:
                out += message
            status = message[0]
        else:
            out += message
    out += variable(rng.choice([0, 0, 10, 500])) + b"\xff\x2f\x00"
    return b"MTrk" + struct.pack(">I", len(out)) + out


def meta(kind, body):
    return bytes([0xFF, kind]) + variable(len(body)) + body


def channel_events(rng, channel, length, beat):
    """Music of one channel from tick 0 to `length`; `beat` is a quarter note in ticks"""
    events = []
    drums = channel == 9
    if not drums:
        events.append((0, bytes([0xC0 | channel, rng.randrange(128)])))
    for control, chance in ((7, 0.6), (10, 0.5), (91, 0.2), (93, 0.2), (11, 0.2)):
        if rng.random() < chance:
            events.append((0, bytes([0xB0 | channel, control, rng.randrange(128)])))
    scale = rng.choice([[0, 2, 4, 5, 7, 9, 11], [0, 3, 5, 7, 10], [0, 1, 4, 5, 7, 8, 11]])
    root = rng.randint(36, 72)
    step = max(1, beat // rng.choice([1, 1, 2, 2, 4]))
    time = rng.choice([0, 0, 0, beat, 4 * beat])
    while time < length:
        if rng.random() < 0.85:
            notes = 1 if rng.random() < 0.8 else rng.randint(2, 4)
            for _ in range(notes):
                if drums:
                    note = rng.randint(35, 81)
                else:
                    note = root + rng.choice(scale) + 12 * rng.randint(-1, 1)
                end = min(length, time + max(1, int(step * rng.choice([0.5, 1, 1, 2, 4]))))
                events.append((time, bytes([0x90 | channel, note, rng.randint(1, 127)])))
                if rng.random() < 0.5:
                    events.append((end, bytes([0x80 | channel, note, 64])))
                else:
                    events.append((end, bytes([0x90 | channel, note, 0])))
        if rng.random() < 0.12:
            events.extend(change(rng, channel, time))
        time += step
    return events


def change(rng, channel, time):
    """Messages that change how the channel sounds"""
    status = 0xB0 | channel
    pick = rng.randrange(10)
    if pick == 0:  # pitch bend
        return [(time, bytes([0xE0 | channel, rng.randrange(128), rng.randrange(128)]))]
    if pick == 1:  # pitch bend range
        return [(time, bytes([status, 101, 0])), (time, bytes([status, 100, rng.choice([0, 0, 1, 2])])),
                (time, bytes([status, 6, rng.randrange(25)])), (time, bytes([status, 38, rng.randrange(128)]))]
    if pick == 2:
        return [(time, bytes([status, rng.choice([1, 7, 10, 11]), rng.randrange(128)]))]
    if pick == 3:  # sustain pedal, released again: held notes cost time to make
        return [(time, bytes([status, 64, 127])), (time + rng.randint(1, 500), bytes([status, 64, 0]))]
    if pick == 4:  # all sound off, reset of the controllers, all notes off
        return [(time, bytes([status, rng.choice([120, 121, 123]), 0]))]
    if pick == 5:
        return [(time, bytes([0xC0 | channel, rng.randrange(128)]))]
    if pick == 6:  # pressure
        return [(time, bytes([0xD0 | channel, rng.randrange(128)]))]
    if pick == 7:
        return [(time, bytes([0xA0 | channel, rng.randrange(128), rng.randrange(128)]))]
    if pick == 8:  # bank
        return [(time, bytes([status, rng.choice([0, 32]), rng.randrange(128)]))]
    return [(time, bytes([status, rng.randrange(128), rng.randrange(128)]))]


def tiny_midi(rng):
    """A few milliseconds of notes.

    A MIDI file whose pitch nobody sets (alone after `open`) is played at 1% speed.
    """
    end = rng.randint(1, 8)
    events = [(0, meta(0x51, rng.randint(250000, 800000).to_bytes(3, "big")))]
    for channel in rng.sample(range(16), rng.randint(1, 3)):
        note = rng.randint(36, 81)
        events.append((0, bytes([0xC0 | channel, rng.randrange(128)])))
        events.append((0, bytes([0x90 | channel, note, rng.randint(60, 127)])))
        events.append((end, bytes([0x80 | channel, note, 64])))
    if rng.random() < 0.3:
        events.append((rng.randrange(end + 1), bytes([0xB0, 111, 0])))
    return b"MThd" + struct.pack(">IHHH", 6, 0, 1, 480) + track_bytes(rng, events)


def midi_bytes(rng, seconds, loop):
    midi_format = rng.choice([0, 1, 1])
    division = rng.choice([24, 48, 96, 120, 192, 480, 960])
    tempo = rng.randint(250000, 1000000)
    length = max(1, int(seconds * 1000000 * division / tempo))
    conductor = [(0, meta(0x51, tempo.to_bytes(3, "big")))] if rng.random() < 0.85 else []
    conductor.append((0, meta(0x03, b"random")))
    if rng.random() < 0.15:  # GM, GS or XG reset, or master volume
        conductor.append((0, b"\xf0" + rng.choice([
            variable(5) + bytes([0x7E, 0x7F, 0x09, 0x01, 0xF7]),
            variable(10) + bytes([0x41, 0x10, 0x42, 0x12, 0x40, 0x00, 0x7F, 0x00, 0x41, 0xF7]),
            variable(8) + bytes([0x43, 0x10, 0x4C, 0x00, 0x00, 0x7E, 0x00, 0xF7]),
            variable(7) + bytes([0x7F, 0x7F, 0x04, 0x01, 0x00, rng.randrange(128), 0xF7])])))
    for _ in range(rng.choice([0, 0, 1, 3])):  # tempo changes
        conductor.append((rng.randrange(length), meta(0x51, rng.randint(150000, 1500000).to_bytes(3, "big"))))
    if loop:
        where = rng.choice([0, length // 4, length // 2, rng.randrange(length), length])
        conductor.append((where, bytes([0xB0 | rng.randrange(16), 111, rng.randrange(128)])))
    conductor.append((length, meta(0x06, b"end")))
    channels = rng.sample(range(16), rng.choice([1, 1, 2, 2, 3, 4, 6]))
    if rng.random() < 0.6 and 9 not in channels:
        channels.append(9)
    parts = [channel_events(rng, channel, length, division) for channel in channels]
    if midi_format == 0:
        tracks = [conductor + [event for part in parts for event in part]]
    else:
        tracks = [conductor] + parts
    header = b"MThd" + struct.pack(">IHHH", 6, midi_format, len(tracks), division)
    return header + b"".join(track_bytes(rng, track) for track in tracks)


def odd_midis(rng):
    """Unusual or damaged MIDI files: name, bytes and whether it surely opens.

    A MIDI file that ends before the end of its track, or says it has more tracks than it
    has, makes the original read past its end for ever. So the damage here is all made by hand, and every
    track has its end.
    """
    note = [(0, b"\x90\x3c\x64"), (96, b"\x80\x3c\x40")]

    def midi(*events, midi_format=0, division=96, running=0.7):
        head = b"MThd" + struct.pack(">IHHH", 6, midi_format, 1, division)
        return head + track_bytes(rng, list(events), running)

    plain = midi(*note)
    yield "very short", midi((0, b"\x90\x3c\x64"), (1, b"\x80\x3c\x40")), True
    yield "no notes", midi(), True
    yield "loop at the end", midi(*note, (96, b"\xb0\x6f\x00")), True
    yield "loop at the start", midi((0, b"\xb0\x6f\x00"), *note), True
    yield "starts late", midi((900, b"\x90\x3c\x64"), (1200, b"\x80\x3c\x40")), True
    yield "smpte", midi(*note, division=0xE728), True
    yield "format 2", midi(*note, midi_format=2), True
    yield "no tracks", b"MThd" + struct.pack(">IHHH", 6, 1, 0, 96), False
    yield "header length", plain[:7] + b"\x07" + plain[8:], True
    length = len(plain) - 22
    for more in (1, 50):
        yield "track length %d" % more, plain[:18] + struct.pack(">I", length + more) + plain[22:], True
    yield "bytes after the end", plain + rng.randbytes(100), True
    yield "values too large", midi(
        (0, b"\x90\xc8\x64"), (0, b"\x90\x40\xff"), (0, b"\xb0\x07\xc8"), (0, b"\xb0\x0a\xff"),
        (0, b"\xb0\xf0\x90"), (0, b"\xe0\xff\xff"), *note, running=0), True
    yield "other messages", midi((0, b"\xf1\x10"), (1, b"\xf5\x00"), *note, running=0), True
    yield "sysex without end", midi((0, b"\xf0\x03\x7e\x7f\x09"), *note), True
    yield "tempo short", midi((0, meta(0x51, b"\x07")), *note), True


# ---------------------------------------------------------------- the files

def bad_files(rng):
    """Files that are no sound: name and bytes.

    Not among them, because the original then uses memory that it never set or has freed: a
    file that starts with ID3 and has no sound behind it, and one that looks like Vorbis and
    is none.
    """
    yield "empty.wav", b""
    yield "one byte.wav", b"R"
    yield "three bytes.ogg", b"Ogg"
    yield "text.wav", b"../Music/other.wav\n"
    yield "text.mp3", b"This is not a sound.\n" * 40
    yield "zeros.mp3", bytes(3000)
    for i in range(4):
        yield "random %d.mp3" % i, rng.randbytes(rng.choice([4, 100, 5000, 40000]))
    yield "riff.wav", b"RIFF" + rng.randbytes(200)
    yield "avi.wav", b"RIFF\x40\0\0\0AVI " + rng.randbytes(56)
    yield "ogg.ogg", b"OggS" + rng.randbytes(300)
    yield "ogg short.ogg", b"OggS" + bytes(10)
    yield "opus.opus", b"OggS" + bytes(24) + b"OpusHead" + rng.randbytes(300)
    yield "wma.wav", bytes([0x30, 0x26, 0xB2, 0x75]) + rng.randbytes(100)
    yield "flac.wav", b"fLaC" + rng.randbytes(100)
    yield "aiff.wav", b"FORM" + rng.randbytes(100)
    yield "png.mp3", b"\x89PNG\r\n\x1a\n" + rng.randbytes(500)


def make_files(rng, folder, games):
    folder.mkdir(parents=True, exist_ok=True)
    sounds = []

    def add(name, data, group, opens, per_second=2 * RATE):
        path = folder / name
        path.write_bytes(data)
        sound = Sound(path, group, opens, per_second)
        # A WAV or Opus file that cannot be opened stays on its channel of the music, and the
        # original then tells a rate that it never set. With WMA it even reads freed memory.
        if not opens and data[:4] == bytes([0x30, 0x26, 0xB2, 0x75]):
            sound.bgm = "never"
        elif not opens and (data[:4] == b"RIFF" or data[28:32] == b"Opus"):
            sound.bgm = "covered"
        sound.lowest_pitch = lowest_pitch(data)
        sound.keeps_pitch = keeps_pitch(data)
        sounds.append(sound)

    kinds = ["sine"] * 6 + ["noise"] * 4 + ["square"] * 3 + ["silence", "full", "full-up", "full-down"]
    for i in range(70):
        rate = rng.choice(COMMON_RATES + [44100, 44100, 22050]) if i % 5 else rng.choice(ODD_RATES)
        channels, bits = rng.choice([1, 2]), rng.choice([8, 16])
        frames = frame_count(rng, min(rate, 48000))
        data = wav_bytes(rng, rng.choice(kinds), frames, channels, rate, bits)
        add("tone %02d.wav" % i, data, "wav", True, rate * channels)
    # Long ones: the cache of the sounds holds 3 MB
    for i in range(8):
        data = wav_bytes(rng, rng.choice(["sine", "square", "full"]), 3 * 48000, 2, 48000, 16)
        add("long %d.wav" % i, data, "wav", True, 96000)
    # Loud ones with full scale, for the limiter
    for i, kind in enumerate(["full", "full-up", "full-down", "square"]):
        add("loud %d.wav" % i, wav_bytes(rng, kind, RATE, 2, RATE, 16), "wav", True)
    for name, data, opens in odd_wavs(rng):
        add("odd %s.wav" % name, data, "wav" if opens else "bad", opens, 44100)
    for i in range(24):
        seconds = rng.choice([1, 1, 2, 3, 5, 8, 12, 20])
        add("song %02d.mid" % i, midi_bytes(rng, seconds, rng.random() < 0.45), "midi", True)
    for i in range(6):
        add("tiny %d.mid" % i, tiny_midi(rng), "midi-tiny", True)
    for name, data, opens in odd_midis(rng):
        group = "midi-tiny" if name in ("very short", "no notes") else "midi"
        add("odd %s.mid" % name, data, group if opens else "bad", opens)
    for name, data in bad_files(rng):
        add("bad " + name, data, "bad", False)
    for name in ("missing.wav", "no such folder/missing.ogg", "missing with  two spaces.mid"):
        sounds.append(Sound(folder / name, "bad", False))
    if games:
        sounds.extend(game_files(games))
    return sounds


def game_files(games):
    found = []
    for path in sorted(games.rglob("*")):
        if path.suffix.lower() not in (".ogg", ".mp3", ".mid", ".wav") or not path.is_file():
            continue
        data = path.read_bytes()
        head = data[:4]
        # Some games have text files that only name another sound
        opens = head in (b"RIFF", b"OggS", b"MThd") or head[:3] == b"ID3" or head[:1] == b"\xff"
        size = path.stat().st_size
        if path.suffix.lower() in (".ogg", ".mp3"):
            group = "game-short" if size < 200_000 else "game-stream"
        else:
            # MIDI and long music are not loaded as sound effects: that takes very long
            group = "game-sound" if size < 200_000 and head != b"MThd" else "game-music"
        sound = Sound(path.resolve(), group if opens else "bad", opens)
        # The rate of an OGG or MP3 is not read here: all of them are 8000 or more
        sound.lowest_pitch = 1 if head == b"MThd" else max(10, lowest_pitch(data))
        sound.keeps_pitch = keeps_pitch(data)
        found.append(sound)
    return found


# ---------------------------------------------------------------- the lists

class Choice:
    """Files by group, for one list"""

    def __init__(self, rng, sounds):
        self.rng = rng
        self.groups = {}
        for sound in sounds:
            self.groups.setdefault(sound.group, []).append(sound)

    def pick(self, weights):
        groups = [group for group in weights if group in self.groups]
        group = self.rng.choices(groups, [weights[group] for group in groups])[0]
        return self.rng.choice(self.groups[group])

    def music(self):
        sound = self.pick({"wav": 45, "midi": 22, "midi-tiny": 3, "game-music": 8, "game-sound": 8,
                           "game-short": 7, "game-stream": 7, "bad": 3})
        return sound if sound.bgm == "any" else self.music()

    def effect(self):
        return self.pick({"wav": 72, "game-sound": 17, "game-short": 6, "bad": 3})


def volume(rng):
    return rng.choices([100, rng.randint(50, 99), rng.randint(1, 49), 0, rng.choice([-5, 101, 1000])],
                       [50, 27, 13, 7, 3])[0]


def pitch(rng):
    return rng.choices([100, rng.randint(50, 200), rng.randint(10, 400), 10, 400, rng.randint(1, 9)],
                       [55, 20, 14, 5, 5, 1])[0]


def balance(rng):
    return rng.choices([50, rng.randint(0, 100), 0, 100, rng.choice([-10, 130])], [55, 25, 9, 9, 2])[0]


def duration(rng):
    """Milliseconds of a fade"""
    return rng.choices([0, rng.randint(1, 500), rng.randint(500, 5000), rng.randint(5000, 60000), -100],
                       [35, 30, 25, 8, 2])[0]


class MixerList:
    def __init__(self, rng, sounds):
        self.rng = rng
        self.choice = Choice(rng, sounds)
        self.lines = []
        self.frames = 0
        self.total = int(RATE * (1 + 19 * rng.random() ** 2))
        # A list likes a few sounds, so that they come again (cache) and pile up
        self.effects = [self.choice.effect() for _ in range(rng.randint(2, 8))]
        self.size = BUFFER
        self.lowest = 1  # of the music that may still play, for `pitch`
        self.steady = False  # such a music does not allow `pitch`

    def add(self, text):
        self.lines.append(text)

    def decode(self, count=None):
        rng = self.rng
        frames = self.size
        if rng.random() < 0.08:
            frames = rng.choice([1, 2, 100, 512, 734, 736, 1024, 1470, 4096, 11025, 44100])
        if count is None:
            count = rng.choices([1, rng.randint(2, 10), rng.randint(10, 60), rng.randint(60, 200)],
                                [22, 40, 30, 8])[0]
        count = min(count, max(1, math.ceil((self.total - self.frames) / frames)))
        self.add("decode %d %d" % (frames, count))
        self.frames += frames * count

    def bgm(self, sound=None):
        rng = self.rng
        fade = 0 if rng.random() < 0.7 else duration(rng)
        sound = sound or self.choice.music()
        self.lowest = max(self.lowest, sound.lowest_pitch)
        self.steady = self.steady or sound.keeps_pitch
        speed = max(pitch(rng), sound.lowest_pitch)
        self.add("bgm %d %d %d %d %s" % (abs(volume(rng)), speed, fade, balance(rng), sound.path))

    def se(self, sound=None, level=None):
        rng = self.rng
        sound = sound or (rng.choice(self.effects) if rng.random() < 0.7 else self.choice.effect())
        level = volume(rng) if level is None else level
        speed = max(pitch(rng), sound.lowest_pitch)
        self.add("se %d %d %d %s" % (level, speed, balance(rng), sound.path))

    def burst(self):
        """Many sounds at once, more than there are channels for"""
        rng = self.rng
        count = rng.choice([3, 5, 10, 20, 31, 32, 33, 45])
        same = rng.random() < 0.5
        first = rng.choice(self.effects)
        for _ in range(count):
            self.se(first if same else None)

    def big_cache(self):
        """More than the 3 MB that the cache keeps"""
        long = [s for s in self.choice.groups["wav"] if s.path.name.startswith("long")]
        for sound in self.rng.sample(long, len(long)):
            self.se(sound, self.rng.choice([100, 30]))
            if self.rng.random() < 0.3:
                self.add("se-stop")
                self.decode(1)

    def stop(self):
        self.add("stop")
        self.lowest, self.steady = 1, False

    def act(self):
        rng = self.rng
        action = rng.choices(
            ["bgm", "double", "stop", "fade", "volume", "pitch", "balance", "se", "burst", "cache",
             "se-stop", "pause", "resume", "music-volume", "sound-volume", "reset", "loud", "wait"],
            [12, 1, 3, 7, 5, 6, 5, 20, 5, 0.5, 3, 4, 5, 3, 3, 1, 3, 14])[0]
        if action == "bgm":
            self.stop()
            self.bgm()
        elif action == "double":
            # The second one goes to the free channel. Only after a buffer the first channel is
            # free again, and a third one there leaves the second one playing.
            self.bgm()
            if rng.random() < 0.6:
                self.decode(rng.randint(1, 10))
                self.bgm()
        elif action == "fade":
            self.add("fade %d" % duration(rng))
        elif action == "volume":
            self.add("volume %d" % abs(volume(rng)))
        elif action == "stop":
            self.stop()
        elif action == "pitch":
            if not self.steady:
                self.add("pitch %d" % max(pitch(rng), self.lowest))
        elif action == "balance":
            self.add("balance %d" % balance(rng))
        elif action == "se":
            for _ in range(rng.choices([1, 2, 3], [6, 3, 1])[0]):
                self.se()
        elif action == "burst":
            self.burst()
        elif action == "cache":
            self.big_cache()
        elif action in ("music-volume", "sound-volume"):
            self.add("%s %d" % (action, volume(rng)))
        elif action == "pause":
            self.add("pause")
            if rng.random() < 0.8:
                self.decode()
                self.add("resume")
        elif action == "se-stop":
            self.add("se-stop")
            if rng.random() < 0.3:  # the channels are still taken
                self.se()
        elif action == "loud":
            loud = [s for s in self.choice.groups["wav"] if s.path.name.startswith("loud")]
            for _ in range(rng.randint(2, 6)):
                self.se(rng.choice(loud), rng.choice([100, 100, 90, 60]))
        elif action == "reset":
            self.add("reset")
            self.stop()
        elif action != "wait":
            self.add(action)

    def make(self):
        rng = self.rng
        if rng.random() < 0.15:  # the loudspeaker of this list takes other buffers
            self.size = rng.choice([256, 512, 1024, 1470, 2048, 4096])
        self.stop()
        if rng.random() < 0.85:
            self.bgm()
        while self.frames < self.total:
            for _ in range(rng.choices([1, 2, 3, 4], [5, 3, 1, 1])[0]):
                self.act()
            self.decode()
        return self.lines


def decoder_list(rng, sounds):
    choice = Choice(rng, sounds)
    lines = []
    seconds = 1 + 19 * rng.random() ** 2
    files = rng.choices([1, 2, 3], [6, 3, 1])[0]
    for _ in range(files):
        sound = choice.pick({"wav": 55, "midi": 18, "midi-tiny": 8, "game-music": 8, "game-sound": 6,
                             "game-short": 10, "game-stream": 9})
        if not sound.opens:
            continue
        lines.append("open %s" % sound.path)
        if rng.random() < 0.5:
            lines.append("loop %d" % (rng.random() < 0.8))
        budget = int(sound.per_second * seconds / files)
        usual = rng.choice([1470, 4096, 8192, 2 * BUFFER, 16384])
        reads = 0
        while budget > 0 and reads < 300:
            size = usual
            if rng.random() < 0.3:
                size = rng.choice([1, 2, 3, 5, 7, 100, 101, 1000, 4095, 4097, 44100, 100001])
            if rng.random() < 0.01:
                size = 0
            count = rng.choice([1, 2, 3, 5, 10, 20])
            count = max(1, min(count, budget // max(size, 1) + 1))
            lines.append("read %d %d" % (size, count))
            budget -= max(size, 64) * count
            reads += count
            pick = rng.random()
            if pick < 0.06:
                lines.append("rewind")
            elif pick < 0.10:
                lines.append("loop %d" % rng.randint(0, 1))
    return lines


def bad_list(rng, sounds):
    choice = Choice(rng, sounds)
    lines = ["stop"]
    good = choice.pick({"wav": 1, "midi-tiny": 1})
    slow = good.lowest_pitch
    if rng.random() < 0.7:
        lines.append("bgm 100 %d 0 50 %s" % (max(100, slow), good.path))
        lines.append("decode %d %d" % (BUFFER, rng.randint(1, 30)))
    for _ in range(rng.randint(3, 12)):
        sound = choice.pick({"bad": 1})
        what = rng.choice(["open", "bgm", "se", "se"])
        if what == "open":
            lines.append("open %s" % sound.path)
        elif what == "bgm" and sound.bgm != "never":
            if sound.bgm == "covered" or rng.random() < 0.6:
                lines.append("stop")
            speed = max(pitch(rng), sound.lowest_pitch, slow)
            lines.append("bgm %d %d %d %d %s" % (volume(rng), speed, duration(rng), balance(rng), sound.path))
            if sound.bgm == "covered":
                # In the original the broken one keeps its channel and names itself as the music
                lines.append("stop")
                if rng.random() < 0.5:
                    lines.append("bgm 90 %d 0 50 %s" % (max(100, slow), good.path))
                    lines.append("decode %d %d" % (BUFFER, rng.randint(1, 20)))
                lines.append("stop")
        elif what == "se":
            for _ in range(rng.choice([1, 1, 2])):
                speed = max(pitch(rng), sound.lowest_pitch)
                lines.append("se %d %d %d %s" % (volume(rng), speed, balance(rng), sound.path))
        if rng.random() < 0.6:
            lines.append("decode %d %d" % (BUFFER, rng.randint(1, 20)))
        if rng.random() < 0.2:
            change = rng.choice(["fade 500", "volume 50", "pitch 150", "balance 0", "pause",
                                 "resume", "stop", "se-stop", "reset"])
            if not (good.keeps_pitch and change == "pitch 150"):
                lines.append(change)
                if change == "reset":
                    lines.append("stop")
    # Whatever happened, a good file still plays
    lines.append("stop")
    lines.append("bgm 100 %d 0 50 %s" % (max(100, slow), good.path))
    if good.group == "wav":
        lines.append("se 80 %d 50 %s" % (max(100, slow), good.path))
    lines.append("decode %d %d" % (BUFFER, rng.randint(60, 120)))
    return lines


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path, metavar="OUT_FOLDER")
    parser.add_argument("--seed", type=int, required=True)
    parser.add_argument("--count", type=int, required=True, help="number of lists")
    parser.add_argument("--games", type=Path, help="folder with games whose sound files are used too")
    args = parser.parse_args()
    if args.games and not args.games.is_dir():
        parser.error("no folder: %s" % args.games)

    out = args.out.resolve()
    sounds = make_files(random.Random("%d files" % args.seed), out / "files", args.games)
    for number in range(args.count):
        rng = random.Random("%d list %d" % (args.seed, number))
        pick = rng.random()
        if pick < 0.68:
            kind, lines = "mixer", MixerList(rng, sounds).make()
        elif pick < 0.90:
            kind, lines = "decoders", decoder_list(rng, sounds)
        else:
            kind, lines = "bad files", bad_list(rng, sounds)
        head = "# sound_cases.py --seed %d, list %d: %s\n" % (args.seed, number, kind)
        (out / ("%04d.txt" % number)).write_text(head + "".join(line + "\n" for line in lines))
    print("%d lists and %d sounds in %s" % (args.count, len(sounds), out))


if __name__ == "__main__":
    main()
