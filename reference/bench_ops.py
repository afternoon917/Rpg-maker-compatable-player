#!/usr/bin/env python3
"""Compares the speed of the original's operations with the ones of the port.

The programs run alternately, so that a busy machine disturbs both. Both measure real
time and give the median of 7 repetitions; the table has the median of all rounds in
nanoseconds. Benchmarks that only one side has are left out. Run it while nothing else
runs: a message says so when the original had to wait for the processor.

  reference/build_bench.sh WORK_DIR
  cargo bench --bench ops --no-run      (in rust/, shows the path of the program)
  reference/bench_ops.py --cpp WORK_DIR/build/bench/headless --rust PROGRAM
"""
import argparse
import json
import statistics
import subprocess
import sys

UNITS = {"ns": 1, "us": 1e3, "ms": 1e6}


def port(program, name):
    done = subprocess.run([program, name], capture_output=True, text=True, check=True)
    return {name: float(time) for name, time in (line.split() for line in done.stdout.splitlines())}


def original(program, names):
    """{name: (real time, processor time)}"""
    command = [program, "--benchmark_filter=^(" + "|".join(names) + ")$", "--benchmark_min_time=0.01s",
               "--benchmark_repetitions=7", "--benchmark_report_aggregates_only=true", "--benchmark_format=json"]
    done = subprocess.run(command, capture_output=True, text=True, check=True)
    return {b["run_name"]: (b["real_time"] * UNITS[b["time_unit"]], b["cpu_time"] * UNITS[b["time_unit"]])
            for b in json.loads(done.stdout)["benchmarks"] if b["aggregate_name"] == "median"}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cpp", required=True, help="benchmark program of the original")
    parser.add_argument("--rust", required=True, help="benchmark program of the port")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--filter", default="", help="only benchmarks with this in their name")
    options = parser.parse_args()

    ours, theirs, waited = {}, {}, 0
    for _ in range(options.rounds):
        times = port(options.rust, options.filter)
        for name, time in times.items():
            ours.setdefault(name, []).append(time)
        for name, (real, processor) in original(options.cpp, times).items():
            theirs.setdefault(name, []).append(real)
            waited += real > processor * 1.05
    both = [name for name in ours if name in theirs]
    if not both:
        print("no benchmark in common", file=sys.stderr)
        return 2

    print(f"{'':38}{'original':>12}{'port':>12}{'faster':>9}")
    for name in both:
        a, b = statistics.median(theirs[name]), statistics.median(ours[name])
        print(f"{name:38}{a:12.1f}{b:12.1f}{a / b:8.2f}x")
    if waited:
        print(f"rough: the original waited for the processor in {waited} of {options.rounds * len(both)} measurements")
    return 0


if __name__ == "__main__":
    sys.exit(main())
