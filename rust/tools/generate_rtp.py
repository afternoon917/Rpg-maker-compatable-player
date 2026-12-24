#!/usr/bin/env python3
"""Writes the names of the files in all Run Time Packages from the source of EasyRPG Player.

  generate_rtp.py PLAYER/src [OUTPUT]

OUTPUT is rust/src/files/rtp.tsv when it is left out. The original has a row for each file, with
its name in every RTP. Here is a line for each RTP and category instead: version, name of the
RTP, category and its files. The same place in the lines of a category is the same file. It is
empty in an RTP that lacks it, and missing at the end of a line.
"""
import re
import sys
from pathlib import Path


def main():
    source = Path(sys.argv[1])
    default = Path(__file__).parent.parent / "src/files/rtp.tsv"
    output = Path(sys.argv[2]) if len(sys.argv) > 2 else default
    header = (source / "rtp.h").read_text(encoding="utf-8")
    names = re.search(r"makeEnumTags<Type>\((.*?)\);", header, flags=re.S).group(1)
    names = re.findall(r'"([^"]*)"', names)
    tables = (source / "rtp_table.cpp").read_text(encoding="utf-8")
    lines = []
    for version, table in ((2000, "rtp_table_2k"), (2003, "rtp_table_2k3")):
        body = re.search(rf"{table}\[\]\[\d\] = \{{(.*?)\n\}};", tables, flags=re.S).group(1)
        rows = [re.findall(r'nullptr|"[^"]*"', row) for row in body.strip().splitlines()]
        rows = [["" if name == "nullptr" else name[1:-1] for name in row] for row in rows]
        columns = len(rows[0])
        for category in dict.fromkeys(row[0] for row in rows if row[0]):
            files = [row for row in rows if row[0] == category]
            for column in range(1, columns):
                line = [str(version), names[column - 1], category]
                line += [row[column] for row in files]
                lines.append("\t".join(line).rstrip("\t") + "\n")
        names = names[columns - 1:]
    output.write_text("".join(lines), encoding="utf-8")


if __name__ == "__main__":
    main()
