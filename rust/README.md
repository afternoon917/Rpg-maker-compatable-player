# State of the port

This crate is the engine of EasyRPG Player in Rust. Maps, events, messages, pictures, menus, shops,
battles, patches, translations, saved games, music and sounds work. The `headless` program runs a
game without a window, so that its state and its pictures can be compared with the original frame
by frame.
[ARCHITECTURE.md](ARCHITECTURE.md) describes how it is built.

| part | state |
|---|---|
| Game files (database, maps, map tree, saved games) | read and written |
| Text encodings, INI files, folders, ZIP, LZH and TAR archives | done |
| Start of a game: encoding, engine version, patches, options, `RPG_RT.exe` | done |
| Logo, title and language choice | done |
| Translations of a game (folder `Language`) | done, see section 18 of [ARCHITECTURE.md](ARCHITECTURE.md) |
| Maps, events, event commands, movement, vehicles, messages and choices | done |
| Party, items, levels, timers, pictures, screen effects, transitions, weather, battle animations on the map | done |
| Images (PNG, BMP, XYZ), texts with the built-in fonts and ExFont | done |
| Fonts of a game (TTF, OTF, TTC, WOFF, FON, FNT, BDF) | done. A few glyphs of damaged fonts look different, see section 17 of [ARCHITECTURE.md](ARCHITECTURE.md) |
| Run Time Package (RTP) | found with `--rtp-path` or in `RPG2K_RTP_PATH`, `RPG2K3_RTP_PATH` and `RPG_RTP_PATH`, also under the names of another language. The app uses the `rtp` folder of its settings |
| Music and sounds: WAV, MP3, Ogg Vorbis, Opus, tracker modules (MOD, XM, S3M, IT), MIDI with the built-in synthesizer, a soundfont or GUS patches | done |
| Saving and loading, with the lists of saved games | done |
| Menus, settings, shop, inn, name input, game over | done |
| Debug menu | done |
| Battles of RPG Maker 2000 and 2003, and games of 2003 with the system of 2000 | done |
| Patches (Maniac, DynRPG with the plugins that EasyRPG has built in, KeyPatch, PowerMode 2003, ...) and the commands of EasyRPG itself | done. Some differences are on purpose, see section 16 of [ARCHITECTURE.md](ARCHITECTURE.md) |
| Projects of the EasyRPG editor (XML) | refused with a message |
| The app (time, keys, touches, settings, log, error screen) | starts a game of its list, from a folder of the phone or an archive in it, or the one game in its APK, and saves there, see the [README](../README.md) of the repository. Version 0.8.0 was tried in an emulator with Android 9, as x86_64 and as x86: list, map, menu, saving, loading after the app was stopped, battles of 2003, settings, turning the phone, coming back from the background, and as x86_64 also fonts of the player with their preview, the choice of a language, the debug menu and a game with tracker modules (without listening to it). Older versions were tried there with battles of 2000, volumes and a soundfont, for which the emulator was too slow to play it without gaps. On a phone (arm64-v8a) only version 0.7.0 was played, and armeabi-v7a was not tried on any device |

"Done" means equal state and equal pictures in everything that is compared below. The places
where the port differs on purpose have a comment in the code.

## Comparing with the original

All commands start in the root of the repository. `WORK_DIR` is a folder outside of it. The
original has to be built once; `reference/build.sh` lists what it needs. It also fetches the
test games.

```sh
reference/build.sh WORK_DIR
cargo build --release --manifest-path rust/Cargo.toml
CPP=WORK_DIR/build/player/headless
RUST=rust/target/release/headless
```

The logo shows which build of the program it is while SHIFT is held, and a few walks hold it. For
equal pictures there, too, give `cargo build` the text of the original: `EASYRPG_BUILD="git@COMMIT
(DATE)"`, as it stands behind the version in the picture of the original.

### Unit tests

```sh
cd rust
cargo test                                              # without the original
EASYRPG_REFERENCE=/full/path/of/CPP cargo test          # with it
```

Many tests of the engine write a small game. With the variable they play it in both programs
and compare every frame. Without it they only play it here, which says much less.

### Walks through the test games

A walk plays a game with fixed keys and writes one line for each frame: a hash of every part of
the state (variables, party, map, events, screen, ...), of the random numbers, and of all pixels
of the picture. The set `maps` has 548 walks through the test games of EasyRPG.

```sh
walk() { # program, folder for the traces
    python3 reference/scenarios.py run --set maps --data WORK_DIR/xml \
        --games WORK_DIR/testgame --engine "$1" --out "$2" --jobs 2 -- --layers state,pixels
}
walk $CPP WORK_DIR/maps-cpp
walk $RUST WORK_DIR/maps-rust
python3 reference/scenarios.py compare WORK_DIR/maps-cpp WORK_DIR/maps-rust
```

The second set is 200 small random games, with 599 walks. They use more event commands, and in
more ways. The memory limit is a precaution: a broken map tree makes the original take all
memory.

```sh
python3 reference/random_maps.py make --lcf2xml WORK_DIR/build/liblcf/lcf2xml --out WORK_DIR/random
walk() {
    (ulimit -v 4000000
     python3 reference/random_maps.py run --games WORK_DIR/random --engine "$1" --out "$2" \
         --jobs 2 -- --layers state,pixels)
}
walk $CPP WORK_DIR/random-cpp
walk $RUST WORK_DIR/random-rust
python3 reference/scenarios.py compare WORK_DIR/random-cpp WORK_DIR/random-rust
```

The third set is for drawing: 180 random games with images of all kinds, 576 walks. Its games are
made with `draw_maps.py`, everything else is as above:

```sh
python3 reference/draw_maps.py make --lcf2xml WORK_DIR/build/liblcf/lcf2xml --out WORK_DIR/draw
```

The last line of `compare` has to end with `0 different`. Otherwise `compare` names the first frame that
differs in each walk, and the part of the state. `--only TEXT` runs some walks, `--part 1/4` a
quarter of them; then add `--common` to `compare`.

`px` in the output of `compare` is the picture. `reference/pixel_diff.py` plays such walks again,
sorts them by the place of the first difference and makes images of both pictures and of the
difference; `--help` has the arguments.

The walks of these three sets end before the first menu, shop or battle. They say nothing about
sound, and nothing about patches, which are off. No commercial game is among them.

### Walks through menus

Two more sets go through the menu and its scenes, shops, inns, the name input, saved games, the
game over and title screens; a walk ends before the first battle. The set `menus` of `scenarios.py` is for the
test games (its buttons are in `reference/menu_walks.json`), `menu_games.py` makes 172 small games
of its own. The saved games that a walk writes are compared too.

```sh
python3 reference/scenarios.py run --set menus --data WORK_DIR/xml --games WORK_DIR/testgame \
    --engine "$1" --out "$2" --jobs 2 -- --layers state,pixels
python3 reference/menu_games.py make --lcf2xml WORK_DIR/build/liblcf/lcf2xml --engine $CPP --out WORK_DIR/menus
python3 reference/menu_games.py run --games WORK_DIR/menus --engine "$1" --out "$2" --jobs 2 -- --layers state,pixels
python3 reference/menu_games.py longer --games WORK_DIR/random --engine "$1" --out "$2" -- --layers state,pixels
```

`make` plays each walk with the original to choose the buttons (`reference/walker.py`; it needs
Linux). `longer` adds the random walks that the second set stops at a game over. To check that each
program continues the saved games of the other one, `resume` loads every saved game of a finished
run and plays on:

```sh
python3 reference/menu_games.py resume --games WORK_DIR/menus --saves RUN_DIR --engine $CPP --out A -- --layers state,pixels
python3 reference/menu_games.py resume --games WORK_DIR/menus --saves RUN_DIR --engine $RUST --out B -- --layers state,pixels
python3 reference/scenarios.py compare A B
```

### Battles

`battle_games.py` makes random games full of battles, of the `--kind` `2000`, `2003` or `2003e`
(the English version). The walks compare the state of every battler and all pixels, with
`--sound` the sound as well:

```sh
walk() { # program, folder for the traces
    (ulimit -v 9000000
     python3 reference/battle_games.py run --kind 2003 --count 200 --games WORK_DIR/battles \
         --lcf2xml WORK_DIR/build/liblcf/lcf2xml \
         --engine "$1" --out "$2" --jobs 2)
}
walk $CPP WORK_DIR/battles-cpp
walk $RUST WORK_DIR/battles-rust
python3 reference/battle_games.py compare WORK_DIR/battles-cpp WORK_DIR/battles-rust
```

With `--more` the script makes other games instead: whole choices of skills, items and targets, long
and foreign texts, files that do not exist, larger screens, menus and saved games between the
battles. A game that opens the settings can differ in the log, which has the time.

`scenarios.py run` without `--set`, with `--only troop`, fights against every troop of the test games. `check_rules.py`
fights the same troops without a scene and compares what each action does.

### Patches

`patch_games.py` makes random games with the commands of the patches. Each step of a game tries one
command and shows what came of it, so the first frame that differs leads to the step in `steps.txt`.
Besides state and pixels, `compare` looks at the warnings of both programs:

```sh
export LCF2XML=WORK_DIR/build/liblcf/lcf2xml
walk() { # program, folder for the traces
    (ulimit -v 9000000
     python3 reference/patch_games.py run --count 150 --games WORK_DIR/patches --engine "$1" --out "$2" --jobs 2)
}
walk $CPP WORK_DIR/patches-cpp
walk $RUST WORK_DIR/patches-rust
python3 reference/patch_games.py compare WORK_DIR/patches-cpp WORK_DIR/patches-rust
```

Two of these 1350 games differ, `maniac0051` and `maniac0085`: they have strings with bytes that are
not UTF-8. The set `patches` of `scenarios.py` has 229 walks through the test games of the patches.

### Fonts, tracker and GUS music, debug menu, languages

`extra_games.py` makes games for them, 112, 96, 80 and 108 of the `--kind` `fonts`, `music`, `debug` and
`translations`. It needs a folder with free fonts, which are not in the repository; the docstring of the
script names them.

```sh
walk() { # program, folder for the traces, kind
    (ulimit -v 9000000
     python3 reference/extra_games.py run --kind "$3" --games WORK_DIR/extra --engine "$1" --out "$2" --jobs 2 \
         --lcf2xml $LCF2XML --fonts WORK_DIR/free-fonts --testgames WORK_DIR/testgame)
}
walk $CPP WORK_DIR/fonts-cpp fonts
walk $RUST WORK_DIR/fonts-rust fonts
python3 reference/extra_games.py compare WORK_DIR/fonts-cpp WORK_DIR/fonts-rust
```

`mixed_games.py` uses the steps of `patch_games.py` and `extra_games.py` for games that have many of these
features at once, with battles, menus, saved games and resets between them. It takes the same options,
without `--kind` and `--testgames`; `--first 1000` begins with other games. Apart from
crashes of the original (exit code -11 in `problems.json` of its folder) two rare differences are left, see
the beginning of the script.

### Sound

`sound_cases.py` writes lists of sound commands with files of all kinds, and `compare_sound.sh` runs
them in both programs. OGG and MP3 are rounded elsewhere (see [ARCHITECTURE.md](ARCHITECTURE.md),
section 14), so a list may be `near`; one that plays many of them at once can be up to 10 away.

```sh
python3 reference/sound_cases.py WORK_DIR/sound-lists --seed 1 --count 120 --games WORK_DIR/testgame
TOLERANCE=2 reference/compare_sound.sh $CPP $RUST WORK_DIR/sound-lists 2
```

The walks above are compared with sound if `--audio --layers state,sound` follows after `--`. If
only `snd` differs, play the walk with `--sound-out FILE` in both programs:
`samples_away.py TRACE_A TRACE_B FILE_A FILE_B` tells how far away the samples are.

### Single parts

The scripts `reference/check_*.py` give both programs the same input:

```sh
set -- --cpp $CPP --rust $RUST --data WORK_DIR/testgame
python3 reference/check_text.py "$@"     # encodings, comparison of file names, INI files, drawing of texts
python3 reference/check_detect.py "$@"   # the encoding of a game that names none
python3 reference/check_files.py "$@"    # searching in folders and archives
python3 reference/check_ops.py "$@"      # variables, switches, random numbers, drawing, image files
python3 reference/check_lcf.py "$@"      # reading and writing game files
python3 reference/check_exe.py "$@"      # what RPG_RT.exe says
python3 reference/check_rules.py "$@"    # the rules of battles: hits, damage, states, who chooses what
python3 reference/check_setup.py "$@"    # everything decided at the start of a game
```

### Without building the original

`app-cases` has 509 recorded results of the original. `rust/app-cases/check.sh` compares the port
with them in a few seconds. This covers less than the scripts and walks. See
[app-cases/README.md](app-cases/README.md).
