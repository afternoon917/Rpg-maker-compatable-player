# Recorded behaviour of the original

What the driver of the original engine (`reference/host`, commands `lcf`, `text`,
`files`, `ops`, `exe`, `play` and `sound`) printed, wrote and returned for the cases of
`reference/make_cases.py`. A build of the Rust port is compared with it, no C++ build
is needed.

## Replay

In the root of the repository, with [rust-anything](https://github.com/erkamyaman/rust-anything)
6.3.0 (`cargo install rust-anything --version 6.3.0`), one command builds the port and
compares all cases, locally or as a step of a CI job (on Linux or macOS):

    rust/app-cases/check.sh

It is the same as

    cargo build --release --manifest-path rust/Cargo.toml
    rust-anything app replay . --build "rust/app-cases/quiet.sh rust/target/release/headless"

It exits with an error when a case differs and writes the differences to
`replay-report.md` here. `--case NAME` runs one case.

Compared are the exit code, standard output and written files. `quiet.sh` drops
standard error: the messages of the two programs are not the same, as in
`reference/check_*.py`.

The cases of `play` run a whole game without a screen: its keys come from a file of the
case, and the trace with a hash of every part of the state in every frame is compared as a
written file. A difference shows at which line of the trace, so in which frame, it starts.
`PARTS` in `reference/scenarios.py` says which part of the state each number stands for.

## Record again

Only when the cases change. It needs the driver of the original (`reference/build.sh`)
and must not be done with the Rust program.

    # With an engine that has the libraries for sound, as reference/build.sh makes it
    mkdir -p rust/target/reference
    ln -sf /path/to/original/headless rust/target/reference/headless
    python3 reference/make_cases.py rust/target/cases.jsonl --stage sample
    rust-anything app record . --inputs rust/target/cases.jsonl --no-traps --fresh sample \
        -- rust/app-cases/quiet.sh rust/target/reference/headless
    rm -r sample rust/.app-record

`--stage sample` copies the game folder from `files/sample`. To make it new from a clone
of the test game, add `--testgame DIR --save FILE2000 FILE2003`. To make the games of the
`play` cases new, needed when `WALKS`, `BATTLES`, `random_maps.py` or `battle_games.py` changes, add
`--lcf2xml PROGRAM` with the `lcf2xml` that `reference/build.sh` builds. After a change of
the games, check that every run still lasts 150 to 450 frames and ends as intended.

Names that some systems cannot store (`x?z`, or `a` next to `A`) belong into an archive
such as `files/sample/names.zip`, not into the `files` of a case: Git could not check them
out on Windows, and the order of equal names depends on the file system.

## Game files

`files/sample/game` holds the database, the map tree, `RPG_RT.ini` and three maps of
TestGame-2000 from [EasyRPG TestGame](https://github.com/EasyRPG/TestGame), commit
`4bbedb73492c80b79d8290e0b06ea86875b0bdc8`. `files/sample/2003/RPG_RT.ldb` is a part of the
database of TestGame-2003 from there: heroes, system, battle commands, classes and battle
animations. The test game is under the GPL, its `COPYING` is version 3 like the one in the
root of this repository; the authors are named in its `AUTHORS.md`.

The two `Save01.lsd` were saved by the original engine running these games. `game.zip`,
`game.lzh` and `game.tar` are packed from the files in `game`, with a placeholder instead
of the database. Everything else below `files/sample` (the placeholders for pictures and
sounds, the INI files, and the archives with projects and with odd or Japanese names) is
made by `reference/make_cases.py`. The archives have no valid checksums: neither program
looks at them, but other tools report an error.

The games in `files/sample/play` are random games of `reference/random_maps.py`, each in one
ZIP archive, which the engine opens like a folder. All their data is made by that script.
Together they have the six kinds of engines, western, Japanese and Korean text, games whose
encoding the engine has to find, and one run that ends with an error because a map is
missing. Three of them have music and sounds, and are played with sound as well. The four
whose names begin with `g` are battle tests of `reference/battle_games.py`, two of 2000 and
two of 2003: whole battles, compared with their pictures and sound. The files in
`files/sample/sound` are for the cases of `sound`. There are only WAV and MIDI files and one
soundfont, all made by `make_cases.py` and `sound_cases.py`: the samples of OGG and MP3
files are not all the same in both programs. The programs in `files/sample/exe` are written
by `make_cases.py`: headers, sections and resources only, nothing that could run.
