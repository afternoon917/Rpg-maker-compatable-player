#!/usr/bin/env python3
"""Compares the speed of the original's benchmarks with the ones of the port.

The programs run alternately, so that a busy machine disturbs both, and both measure
real time. The table has the median of all rounds in nanoseconds. Benchmarks that only
one side has are left out. The folder needs the original's benchmark programs
`variables`, `switches` and `bitmap`; `blend` (built from bench_blend.cpp in this
folder) is used when it is there.
"""
import argparse
import json
import statistics
import subprocess
import sys
from pathlib import Path


def original(program, names):
    # The names have no special characters. BM_X runs only with $, else BM_XRange would too
    command = [program, "--benchmark_filter=^(" + "|".join(names) + ")$", "--benchmark_min_time=0.05s",
               "--benchmark_format=json"]
    done = subprocess.run(command, capture_output=True, text=True, check=True)
    if not done.stdout.strip():
        return {}
    units = {"ns": 1, "us": 1e3, "ms": 1e6}
    return {b["name"]: b["real_time"] * units[b["time_unit"]] for b in json.loads(done.stdout)["benchmarks"]}


def port(program, name=""):
    done = subprocess.run([program, name], capture_output=True, text=True, check=True)
    return {name: float(time) for name, time in (line.split() for line in done.stdout.splitlines())}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cpp-bench", required=True, type=Path, help="folder with the original's benchmark programs")
    parser.add_argument("--rust-bench", required=True, help="benchmark program of the port")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--filter", default="", help="only benchmarks with this in their name")
    options = parser.parse_args()

    programs = [options.cpp_bench / name for name in ("variables", "switches", "bitmap", "blend")]
    programs = [program for program in programs if program.exists()]
    ours, theirs = {}, {}
    for _ in range(options.rounds):
        times = port(options.rust_bench, options.filter)
        for name, time in times.items():
            ours.setdefault(name, []).append(time)
        for program in programs:
            for name, time in original(program, times).items():
                theirs.setdefault(name, []).append(time)

    print(f"{'':38}{'original':>12}{'port':>12}{'faster':>9}")
    for name in ours:
        if name in theirs:
            a, b = statistics.median(theirs[name]), statistics.median(ours[name])
            print(f"{name:38}{a:12.1f}{b:12.1f}{a / b:8.2f}x")
    return 0 if theirs else 2


if __name__ == "__main__":
    sys.exit(main())
