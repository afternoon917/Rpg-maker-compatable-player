#!/usr/bin/env python3
"""samples_away.py LINES_A LINES_B RAW_A RAW_B: how far the samples of two runs are apart.

Used by compare_sound.sh, and for the traces of two walks with sound. Prints the largest distance of two samples, or "none" if the lines of
the runs differ in more than the hashes of the samples.
"""
import array
import re
import sys


def lines(path):
    """Without the hashes of samples: of `headless sound`, and of `headless play`"""
    with open(path, encoding="utf-8", errors="replace") as file:
        return [re.sub(r"(^[DR] |\bsnd=)[0-9a-f]{16}", r"\1", line) for line in file]


def samples(path):
    with open(path, "rb") as file:
        data = file.read()
    return array.array("h", data[: len(data) // 2 * 2])


a, b = samples(sys.argv[3]), samples(sys.argv[4])
if lines(sys.argv[1]) != lines(sys.argv[2]) or len(a) != len(b):
    print("none")
else:
    print(max((abs(x - y) for x, y in zip(a, b)), default=0))
