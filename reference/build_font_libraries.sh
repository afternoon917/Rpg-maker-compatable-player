#!/bin/sh
# build_font_libraries.sh WORK_DIR: FreeType, HarfBuzz, libxmp-lite and WildMidi for a reference
# driver with fonts, tracker and GUS music, in the versions and with the options of the Android app
# (EasyRPG/buildscripts), into WORK_DIR/prefix.
#
# zlib and libpng come from the system, as for the reference driver without these libraries.
set -eu

FREETYPE=2.15.0
HARFBUZZ=15.2.0
XMP=4.7.4
WILDMIDI=0.5.1
JOBS=2

[ $# -eq 1 ] || { echo "usage: $0 WORK_DIR" >&2; exit 2; }
mkdir -p "$1"
work=$(cd "$1" && pwd)
prefix=$work/prefix
[ -e "$prefix/.complete" ] && exit
mkdir -p "$prefix"

fetch() { # url folder
	[ -e "$work/$2/.complete" ] && return
	rm -rf "${work:?}/$2"
	mkdir -p "$work/$2"
	curl -fsSL -o "$work/download.tar" "$1"
	tar -xf "$work/download.tar" -C "$work/$2" --strip-components=1
	rm "$work/download.tar"
	touch "$work/$2/.complete"
}

fetch "https://downloads.sourceforge.net/project/freetype/freetype2/$FREETYPE/freetype-$FREETYPE.tar.xz" freetype
fetch "https://github.com/harfbuzz/harfbuzz/releases/download/$HARFBUZZ/harfbuzz-$HARFBUZZ.tar.xz" harfbuzz
fetch "https://github.com/libxmp/libxmp/releases/download/libxmp-$XMP/libxmp-lite-$XMP.tar.gz" libxmp-lite
fetch "https://codeload.github.com/Mindwerks/wildmidi/tar.gz/refs/tags/wildmidi-$WILDMIDI" wildmidi

export PKG_CONFIG_PATH="$prefix/lib/pkgconfig"

library() { # folder cmake_options...
	name=$1
	shift
	rm -rf "${work:?}/build/$name"
	cmake -S "$work/$name" -B "$work/build/$name" -G Ninja -DCMAKE_BUILD_TYPE=Release \
		-DBUILD_SHARED_LIBS=OFF -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib \
		-DCMAKE_PREFIX_PATH="$prefix" "$@"
	cmake --build "$work/build/$name" -j $JOBS --target install
}

# The app builds FreeType a second time, with HarfBuzz for the hinting. That FreeType only looks
# for libharfbuzz.so.0 when it runs (FT_DYNAMIC_HARFBUZZ), which a phone does not have, while a
# computer has one. So HarfBuzz is left out of FreeType here.
library freetype -DFT_DISABLE_BZIP2=ON -DFT_DISABLE_BROTLI=ON -DFT_REQUIRE_ZLIB=ON -DFT_REQUIRE_PNG=ON \
	-DFT_DISABLE_HARFBUZZ=ON
rm -rf "$work/build/harfbuzz"
meson setup "$work/build/harfbuzz" "$work/harfbuzz" --prefix "$prefix" --libdir lib --buildtype=release \
	-Ddefault_library=static -Dfreetype=enabled -Dicu=disabled -Dtests=disabled -Dutilities=disabled \
	-Draster=disabled -Dvector=disabled -Dsubset=disabled \
	-Dglib=disabled -Dgobject=disabled -Dcairo=disabled -Ddocs=disabled
meson compile -C "$work/build/harfbuzz" -j $JOBS
meson install -C "$work/build/harfbuzz"
library libxmp-lite -DBUILD_STATIC=ON -DBUILD_SHARED=OFF
library wildmidi -DWANT_PLAYER=OFF -DWANT_STATIC=ON -DBUILD_TESTING=OFF
touch "$prefix/.complete"
