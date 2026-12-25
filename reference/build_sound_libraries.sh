#!/bin/sh
# build_sound_libraries.sh WORK_DIR: the libraries for the sound of the reference driver, in the
# versions and with the options of the Android app (EasyRPG/buildscripts), into WORK_DIR/prefix.
# Without assembler: all samples have to be the same on each computer.
#
# Ogg, Vorbis and Opus come from the system: their decoders have not changed for years.
set -eu

MPG123=1.34.1
FLUIDSYNTH=2.6.4
SPEEXDSP=1.2.1

[ $# -eq 1 ] || { echo "usage: $0 WORK_DIR" >&2; exit 2; }
mkdir -p "$1"
work=$(cd "$1" && pwd)
prefix=$work/prefix
[ -e "$prefix/.complete" ] && exit
mkdir -p "$prefix/include/speex" "$prefix/lib/pkgconfig" "$work/build/speexdsp"

fetch() { # url folder
	[ -e "$work/$2/.complete" ] && return
	rm -rf "${work:?}/$2"
	mkdir -p "$work/$2"
	curl -fsSL -o "$work/download.tar" "$1"
	tar -xf "$work/download.tar" -C "$work/$2" --strip-components=1
	rm "$work/download.tar"
	touch "$work/$2/.complete"
}

fetch "https://downloads.sourceforge.net/project/mpg123/mpg123/$MPG123/mpg123-$MPG123.tar.bz2" mpg123
fetch "https://codeload.github.com/FluidSynth/fluidsynth/tar.gz/refs/tags/v$FLUIDSYNTH" fluidsynth
fetch "https://codeload.github.com/xiph/speexdsp/tar.gz/refs/tags/SpeexDSP-$SPEEXDSP" speexdsp

(
	cd "$work/mpg123"
	./configure --prefix="$prefix" --enable-static --disable-shared --with-cpu=generic \
		--disable-fifo --disable-ipv6 --disable-network --disable-int-quality \
		--disable-components --enable-libmpg123
	make -j2 install
)

# Only the resampler, its configure script would have to be generated
cp "$work"/speexdsp/include/speex/speex_resampler.h \
	"$work"/speexdsp/include/speex/speexdsp_types.h "$prefix/include/speex/"
cat > "$prefix/include/speex/speexdsp_config_types.h" <<'END'
#include <stdint.h>
typedef int16_t spx_int16_t;
typedef uint16_t spx_uint16_t;
typedef int32_t spx_int32_t;
typedef uint32_t spx_uint32_t;
END
cc -O2 -DFLOATING_POINT -DUSE_SMALLFT -DEXPORT= -I"$prefix/include" \
	-c "$work/speexdsp/libspeexdsp/resample.c" -o "$work/build/speexdsp/resample.o"
ar rcs "$prefix/lib/libspeexdsp.a" "$work/build/speexdsp/resample.o"
cat > "$prefix/lib/pkgconfig/speexdsp.pc" <<END
Name: speexdsp
Description: Resampler
Version: $SPEEXDSP
Libs: -L$prefix/lib -lspeexdsp -lm
Cflags: -I$prefix/include
END

off=
for name in alsa aufile dbus ipv6 jack ladspa libinstpatch libsndfile midishare network oss sdl3 \
	pulseaudio pipewire readline threads openmp native-dls; do
	off="$off -Denable-$name=OFF"
done
# shellcheck disable=SC2086
cmake -S "$work/fluidsynth" -B "$work/build/fluidsynth" -G Ninja -DCMAKE_BUILD_TYPE=Release \
	-DBUILD_SHARED_LIBS=OFF -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib $off
cmake --build "$work/build/fluidsynth" --target install
touch "$prefix/.complete"
