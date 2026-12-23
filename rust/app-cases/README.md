# Recorded behaviour of the original

What the driver of the original engine (`reference/host`, commands `lcf`, `text`,
`files` and `ops`) printed, wrote and returned for the cases of
`reference/make_cases.py`. A build of the Rust port is compared with it, no C++ build
is needed.

## Replay

In the root of the repository, with [rust-anything](https://github.com/erkamyaman/rust-anything)
6.3.0 (`cargo install rust-anything --version 6.3.0`):

    cargo build --release --manifest-path rust/Cargo.toml
    rust-anything app replay . --build "rust/app-cases/quiet.sh rust/target/release/headless"

It exits with an error when a case differs and writes the differences to
`replay-report.md` here. `--case NAME` runs one case.

Compared are the exit code, standard output and written files. `quiet.sh` drops
standard error: the messages of the two programs are not the same, as in
`reference/check_*.py`.

## Record again

Only when the cases change. It needs the driver of the original (`reference/build.sh`)
and must not be done with the Rust program.

    mkdir -p rust/target/reference
    ln -sf /path/to/original/headless rust/target/reference/headless
    python3 reference/make_cases.py rust/target/cases.jsonl --stage sample
    rust-anything app record . --inputs rust/target/cases.jsonl --no-traps --fresh sample \
        -- rust/app-cases/quiet.sh rust/target/reference/headless
    rm -r sample rust/.app-record

`--stage sample` copies the game folder from `files/sample`. To make it new from a clone
of the test game, add `--testgame DIR --save FILE2000 FILE2003`.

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
