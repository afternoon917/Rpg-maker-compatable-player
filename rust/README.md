# State of the port

This crate is the engine of EasyRPG Player in Rust. It is not finished, and **no game can be
played with it**: there is no picture, no sound and no app. What exists runs a game without a
screen, so that its state can be compared with the original frame by frame.
[ARCHITECTURE.md](ARCHITECTURE.md) describes how it is built.

| part | state |
|---|---|
| Game files (database, maps, map tree, saved games) | read and written |
| Text encodings, INI files, folders, ZIP, LZH and TAR archives | done |
| Start of a game: encoding, engine version, patches, options, `RPG_RT.exe` | done |
| Logo, title and language choice | rules only |
| Maps, events, event commands, movement, vehicles, messages and choices | rules only. The commands of the Maniac patch and of EasyRPG itself are skipped with a warning |
| Party, items, levels, timers, pictures, screen effects, transitions, weather | rules only |
| Drawing | basic operations on bitmaps. No map, window or text is drawn |
| Sound and music | missing |
| Menus, shop, name input, game over, saving and loading | missing. The run ends when a game opens one |
| Battles | missing. The run ends when one starts |
| Patches (Maniac, DynRPG, Destiny, KeyPatch, ...) | recognized, but only small parts have an effect |
| Projects of the EasyRPG editor (XML) | refused with a message |

"Rules only" means that the state changes as in the original and nothing is shown.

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
the state (variables, party, map, events, screen, ...) and of the random numbers. The set `maps`
has 548 walks through the test games of EasyRPG.

```sh
walk() { # program, folder for the traces
    python3 reference/scenarios.py run --set maps --data WORK_DIR/xml \
        --games WORK_DIR/testgame --engine "$1" --out "$2" --jobs 2
}
walk $CPP WORK_DIR/maps-cpp
walk $RUST WORK_DIR/maps-rust
python3 reference/scenarios.py compare WORK_DIR/maps-cpp WORK_DIR/maps-rust
```

The other set is 200 small random games, with 599 walks. They use more event commands, and in
more ways. The memory limit is a precaution: a broken map tree makes the original take all
memory.

```sh
python3 reference/random_maps.py make --lcf2xml WORK_DIR/build/liblcf/lcf2xml --out WORK_DIR/random
walk() {
    (ulimit -v 4000000
     python3 reference/random_maps.py run --games WORK_DIR/random --engine "$1" --out "$2" --jobs 2)
}
walk $CPP WORK_DIR/random-cpp
walk $RUST WORK_DIR/random-rust
python3 reference/scenarios.py compare WORK_DIR/random-cpp WORK_DIR/random-rust
```

The last line has to end with `0 different`. Otherwise `compare` names the first frame that
differs in each walk, and the part of the state. `--only TEXT` runs some walks, `--part 1/4` a
quarter of them; then add `--common` to `compare`.

The walks end before the first menu, shop or battle. They say nothing about pictures and sound,
and nothing about patches, which are off. No commercial game is among them.

### Single parts

The scripts `reference/check_*.py` give both programs the same input:

```sh
set -- --cpp $CPP --rust $RUST --data WORK_DIR/testgame
python3 reference/check_text.py "$@"     # encodings, comparison of file names, INI files
python3 reference/check_detect.py "$@"   # the encoding of a game that names none
python3 reference/check_files.py "$@"    # searching in folders and archives
python3 reference/check_ops.py "$@"      # variables, switches, random numbers, bitmaps
python3 reference/check_lcf.py "$@"      # reading and writing game files
python3 reference/check_exe.py "$@"      # what RPG_RT.exe says
python3 reference/check_setup.py "$@"    # everything decided at the start of a game
```

### Without building the original

`app-cases` has 471 recorded results of the original. `rust/app-cases/check.sh` compares the port
with them in a few seconds. This covers less than the scripts and walks. See
[app-cases/README.md](app-cases/README.md).
