#!/bin/sh
# run.sh GAME LIBSDL3.so: the libraries and the Java classes of the app on a PC, without a phone.
# GAME is the folder of a small game with a title picture. Needs Java 21, ANDROID_HOME and the
# classes of a build: ./gradlew :app:compileDebugJavaWithJavac
# android/ in the folder java stands in for the few parts of Android that they need.
set -e
here=$(cd "$(dirname "$0")" && pwd)
app=$here/../../app/build
game=$(realpath "$1")
sdl=$(realpath "$2")
target=${CARGO_TARGET_DIR:-$here/../target}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd "$here/.." && RUSTFLAGS="-L native=$(dirname "$sdl")" cargo build --offline -p easyrpg-android -p gamebrowser)

# Libraries from the cache of Gradle, and the classes of SDL
for name in documentfile core annotation-jvm material drawerlayout ini4j activity \
    lifecycle-common; do
    file=$(find "${GRADLE_USER_HOME:-$HOME/.gradle}"/caches/modules-2 -name "$name-[0-9]*.[aj]ar" |
        grep -v sources | sort -V | tail -1)
    case $file in
        *.aar) unzip -oq "$file" classes.jar -d "$work/$name" ;;
        *) mkdir "$work/$name" && cp "$file" "$work/$name/classes.jar" ;;
    esac
done
unzip -oq "$here"/../../app/SDL3-*.aar classes.jar -d "$work/sdl"
platform=$(ls -d "$ANDROID_HOME"/platforms/* | sort -V | tail -1)
classes=$app/intermediates/javac/debug/compileDebugJavaWithJavac/classes
resources=$app/intermediates/compile_r_class_jar/debug/generateDebugRFile/R.jar
libraries=$(echo "$work"/*/classes.jar | tr ' ' ':')
path=$classes:$resources:$libraries:$platform/android.jar

mkdir "$work/test" "$work/storage"
javac --enable-preview --release 21 -nowarn -Xlint:-options -d "$work/test" -cp "$path" \
    $(find "$here/java" -name '*.java')
# Not even root may read a folder without permission here
drop=-dac_override,-dac_read_search
LC_ALL=C.UTF-8 SDL_VIDEO_DRIVER=dummy SDL_AUDIO_DRIVER=dummy timeout 300 \
    setpriv --inh-caps $drop --bounding-set $drop \
    java -Xcheck:jni --enable-preview --enable-native-access=ALL-UNNAMED \
    --add-opens java.base/java.io=ALL-UNNAMED -cp "$work/test:$path" \
    org.easyrpg.player.BridgeTest "$game" "$work/storage" \
    "$target/debug/libgamebrowser.so" "$sdl" "$target/debug/libeasyrpg_android.so"
