/*
 * Benchmarks of the original engine for reference/bench_ops.py: the original's own
 * ones for variables, switches, drawing, fonts and texts, and the ones in extra.cpp.
 * reference/build_bench.sh builds this program.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include <benchmark/benchmark.h>
#include "output.h"

int main(int argc, char** argv) {
	// The libretro build has no folder for a log file before a frontend is attached
	Output::SetLogLevel(LogLevel::Error);
	benchmark::Initialize(&argc, argv);
	benchmark::RunSpecifiedBenchmarks();
}
