#!/usr/bin/env python3
"""Writes the tables of the encoding detection from the source of ICU.

  generate_detect.py ICU/icu4c/source/i18n [OUTPUT]

ICU is the source of version 74.2, https://github.com/unicode-org/icu, tag release-74-2.
OUTPUT is rust/src/text/detect/tables.rs when it is left out. Needs rustfmt. The same source
always gives the same file.

Changed against ICU, with the same result:
- the lower halves of the maps are equal but for IBM's encodings, so only the upper ones are
  kept (`letter` in detect.rs has the rule for the others)
- the two maps for Arabic in IBM's encoding, one after the other, are one
"""
import re
import subprocess
import sys
from pathlib import Path

HEADER = """\
// Written by rust/tools/generate_detect.py from the charset detector of ICU 74.2
// (csrsbcs.cpp, csrmbcs.cpp). Do not edit.
// Copyright (C) 2005-2016, International Business Machines Corporation and others.
// Copyright (C) 2016 and later: Unicode, Inc. and others. License in THIRD_PARTY_NOTICES

"""
# Name here: language, name in ICU
NGRAMS = {
    "8859_1": [(language, ("ngrams_8859_1", language)) for language in "en da de es fr it nl no pt sv".split()],
    "8859_2": [(language, ("ngrams_8859_2", language)) for language in "cs hu pl ro".split()],
    "8859_5": [("ru", "ngrams_8859_5_ru")],
    "8859_6": [("ar", "ngrams_8859_6_ar")],
    "8859_7": [("el", "ngrams_8859_7_el")],
    "8859_8I": [("he", "ngrams_8859_8_I_he")],
    "8859_8": [("he", "ngrams_8859_8_he")],
    "8859_9": [("tr", "ngrams_8859_9_tr")],
    "1251": [("ru", "ngrams_windows_1251")],
    "1256": [("ar", "ngrams_windows_1256")],
    "KOI8_R": [("ru", "ngrams_KOI8_R")],
    "IBM424": [("he, right to left", "ngrams_IBM424_he_rtl"), ("he, left to right", "ngrams_IBM424_he_ltr")],
    "IBM420": [("ar, right to left", "ngrams_IBM420_ar_rtl"), ("ar, left to right", "ngrams_IBM420_ar_ltr")],
}
MAPS = [(name, name) for name in ("8859_1", "8859_2", "8859_5", "8859_6", "8859_7", "8859_8", "8859_9", "KOI8_R")]
MAPS += [("1251", "windows_1251"), ("1256", "windows_1256")]
COMMON = [("SHIFT_JIS", "sjis"), ("EUC_JP", "euc_jp"), ("EUC_KR", "euc_kr"), ("BIG5", "big5"), ("GB18030", "gb_18030")]


def read(file):
    """The arrays of numbers in a file by their names; those with a language get the name of
    the array around them and the language."""
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", file.read_text(encoding="utf-8"), flags=re.S)
    numbers = lambda body: [int(n, 16) for n in re.findall(r"0x[0-9A-Fa-f]+", body)]
    arrays = {name: numbers(body) for name, body in re.findall(r"(\w+)\s*\[\]\s*=\s*\{([^{}]*)\}", text)}
    for name, body in re.findall(r"NGramsPlusLang (\w+)\[\]\s*=\s*\{(.*?)\n\};", text, flags=re.S):
        for ngrams, language in re.findall(r"\{\s*\{([^{}]*)\},\s*\"(\w+)\"\s*\}", body):
            arrays[name, language] = numbers(ngrams)
    return arrays


def ordered(numbers, length=None):
    assert numbers == sorted(set(numbers)) and length in (None, len(numbers))
    return numbers


def literal(start, data):
    """Code with a byte string over several lines after it."""
    parts = [chr(b) if 0x20 <= b < 0x7F and b not in b'"\\' else f"\\x{b:02x}" for b in data]
    lines = [f'{start}b"']
    for part in parts:
        if len(lines[-1] + part) > 98:
            lines[-1] += "\\"
            # A space at the start of a line does not belong to the string
            lines.append("    ")
            part = part.replace(" ", "\\x20")
        lines[-1] += part
    return "\n".join(lines) + '"'


def ngrams(start, numbers):
    return literal(start, b"".join(n.to_bytes(3, "big") for n in ordered(numbers, 64)))


def main():
    source = Path(sys.argv[1])
    output = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).parents[1] / "src/text/detect/tables.rs"
    arrays = read(source / "csrsbcs.cpp") | read(source / "csrmbcs.cpp")

    out = [HEADER, "use super::{Ngrams, ngrams};\n"]
    for name, languages in NGRAMS.items():
        out.append(f"\npub static NGRAMS_{name}: [Ngrams; {len(languages)}] = [\n")
        out += [ngrams(f"// {language}\nngrams(", arrays[original]) + "),\n" for language, original in languages]
        out.append("];\n")
    left = {key for key in arrays if str(key[0] if isinstance(key, tuple) else key).startswith("ngrams_")}
    assert left == {original for languages in NGRAMS.values() for _, original in languages}

    lower = [0 if c == "'" else ord(c.lower()) if c.isalpha() else 0x20 for c in map(chr, range(0x80))]
    out.append("\n/// The letters that stand for the bytes from 0x80: small ones, or spaces.\npub type High = [u8; 0x80];\n")
    for name, original in MAPS:
        table = arrays[f"charMap_{original}"]
        assert len(table) == 0x100 and table[:0x80] == lower
        out.append(literal(f"\npub static HIGH_{name}: &High = ", table[0x80:]) + ";\n")

    ibm424, ibm420, unshape = (arrays[name] for name in ("charMap_IBM424_he", "charMap_IBM420_ar", "unshapeMap_IBM420"))
    assert len(ibm424) == len(ibm420) == len(unshape) == 0x100
    # What `ibm420` in detect.rs puts in the place of two letters written as one
    assert all(ibm420[letter] == ibm420[unshape[letter]] == letter for letter in (0xB1, 0x47, 0x49, 0x56))
    out.append(literal("\npub static IBM424: &[u8; 0x100] = ", ibm424) + ";\n")
    out.append("\n/// All forms of an Arabic letter are the same one.\n")
    out.append(literal("pub static IBM420: &[u8; 0x100] = ", (ibm420[b] for b in unshape)) + ";\n")

    out.append("\n/// Frequent characters of encodings with two bytes, sorted.")
    for name, original in COMMON:
        numbers = ordered(arrays[f"commonChars_{original}"])
        out.append(f"\npub static COMMON_{name}: &[u16] = &[{', '.join(f'0x{n:04x}' for n in numbers)}];\n")

    output.parent.mkdir(exist_ok=True)
    output.write_text("".join(out), encoding="utf-8")
    subprocess.run(["rustfmt", "--edition", "2024", output], check=True)


if __name__ == "__main__":
    main()
