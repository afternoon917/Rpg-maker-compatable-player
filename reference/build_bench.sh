#!/bin/sh
# Builds the benchmarks of the original engine for reference/bench_ops.py.
#
# Run reference/build.sh with the same folder first. Also needs clang and the
# development package of Google Benchmark. The compiler is clang with -O2, like in
# the Android app: GCC makes some of the original's loops several times slower.
set -eu

[ $# -eq 1 ] || { echo "usage: $0 WORK_DIR" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
work=$(cd "$1" && pwd)

cmake -S "$work/player" -B "$work/build/bench" -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
	-DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ \
	-DPLAYER_TARGET_PLATFORM=libretro -DBUILD_SHARED_LIBS=OFF -DPLAYER_BUILD_LIBLCF=ON \
	-DPLAYER_WITH_FREETYPE=OFF -DPLAYER_WITH_LHASA=ON \
	-DREFERENCE_HOST="$here/bench_host" -DCMAKE_CXX_STANDARD_LIBRARIES="-lbenchmark -lpthread"
cmake --build "$work/build/bench" --target headless
echo "benchmarks: $work/build/bench/headless"
