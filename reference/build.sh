#!/bin/sh
# Downloads the original engine at fixed versions, applies the patches and builds
# the headless reference driver and the tools for the test data.
#
# Needs: cmake, ninja, a C++17 compiler and the development packages of fmt, ICU,
# inih, pixman, libpng, expat, zlib, lhasa, nlohmann-json, vorbis and opusfile, bzip2, xz
# and meson.
set -eu

PLAYER=63a773fa5ac5de9138e4d592c0267e8bc34ac8a4
LIBLCF=2df84eb9dc9ce239dc0627763f7e4c92e9a2aabb
TESTGAME=4bbedb73492c80b79d8290e0b06ea86875b0bdc8
LIBRETRO_COMMON=0dba3604873f41c37cd166dfb700a335743cc343

[ $# -eq 1 ] || { echo "usage: $0 WORK_DIR" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
work=$(cd "$1" && pwd)

fetch() { # repository commit folder
	[ -e "$work/$3/.complete" ] && return
	rm -rf "${work:?}/$3"
	mkdir -p "$work/$3"
	curl -fsSL -o "$work/download.tar.gz" "https://codeload.github.com/$1/tar.gz/$2"
	tar -xzf "$work/download.tar.gz" -C "$work/$3" --strip-components=1
	rm "$work/download.tar.gz"
	touch "$work/$3/.complete"
}

patches="0001-reference-hooks 0003-fixes 0004-sound 0005-settings-of-the-app"
patched=$work/player/.patched
if [ -e "$patched" ] && [ "$(cat "$patched")" != "$patches" ]; then
	# From an older version of this script
	rm -f "$work/player/.complete"
fi
fetch EasyRPG/Player "$PLAYER" player
fetch EasyRPG/liblcf "$LIBLCF" liblcf
fetch EasyRPG/TestGame "$TESTGAME" testgame
fetch libretro/libretro-common "$LIBRETRO_COMMON" libretro-common

if [ ! -e "$patched" ]; then
	for name in $patches; do
		patch -d "$work/player" -p1 < "$here/patches/$name.patch"
	done
	mkdir -p "$work/player/lib" "$work/player/builds/libretro/libretro-common"
	cp -R "$work/liblcf" "$work/player/lib/liblcf"
	cp -R "$work/libretro-common/." "$work/player/builds/libretro/libretro-common/"
	echo "$patches" > "$patched"
fi

# What plays the sound and draws the fonts of games is the same as in the Android app.
"$here/build_sound_libraries.sh" "$work/sound"
"$here/build_font_libraries.sh" "$work/fonts"
export PKG_CONFIG_PATH="$work/sound/prefix/lib/pkgconfig:$work/fonts/prefix/lib/pkgconfig"
cmake -S "$work/player" -B "$work/build/player" -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo \
	-DPLAYER_TARGET_PLATFORM=libretro -DBUILD_SHARED_LIBS=OFF -DPLAYER_BUILD_LIBLCF=ON \
	-DPLAYER_WITH_FREETYPE=ON -DPLAYER_WITH_HARFBUZZ=ON -DPLAYER_WITH_LHASA=ON \
	-DPLAYER_WITH_WILDMIDI=ON -DPLAYER_WITH_XMP=ON -DPLAYER_WITH_LIBSNDFILE=OFF \
	-DPLAYER_WITH_FLUIDLITE=OFF -DPLAYER_WITH_NATIVE_MIDI=OFF -DPLAYER_AUDIO_RESAMPLER=speexdsp \
	"-DCMAKE_PREFIX_PATH=$work/sound/prefix;$work/fonts/prefix" -DREFERENCE_HOST="$here/host"
cmake --build "$work/build/player" --target headless
cmake -S "$work/liblcf" -B "$work/build/liblcf" -G Ninja -DCMAKE_BUILD_TYPE=Release \
	-DBUILD_SHARED_LIBS=OFF -DLIBLCF_ENABLE_TOOLS=ON -DLIBLCF_ENABLE_TESTS=OFF
cmake --build "$work/build/liblcf"

# The games name no encoding, so one is fixed for both engines.
tool=$(find "$work/build/liblcf" -name lcf2xml -type f | head -n 1)
for game in 2000 2003 EasyRPG Maniac PowerMode2003; do
	mkdir -p "$work/xml/$game"
	(cd "$work/xml/$game" && for file in "$work/testgame/TestGame-$game"/*.l[dm][btu]; do
		"$tool" --encoding 1252 "$file" > /dev/null
	done)
done
echo "driver: $work/build/player/headless"
