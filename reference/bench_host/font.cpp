/*
 * The original's bench/font.cpp as a part of one program, see main.cpp.
 *
 * This file is free software: you can redistribute it and/or modify it under the
 * terms of the GNU General Public License as published by the Free Software
 * Foundation, either version 3 of the License, or (at your option) any later
 * version.
 */
#include <benchmark/benchmark.h>
#undef BENCHMARK_MAIN
#define BENCHMARK_MAIN() static_assert(true)
// text.cpp has a variable with the same name
#define symbol font_symbol
#include "../bench/font.cpp"
