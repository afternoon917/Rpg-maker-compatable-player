#!/bin/sh
# Builds the Rust port and compares it with the recorded behaviour of the original. Exits
# with an error when a case differs. Needs cargo and rust-anything, see README.md.
# RUST_ANYTHING names the program when it is not on the PATH.
set -e
cd "$(dirname "$0")/../.."
cargo build --release --manifest-path rust/Cargo.toml --bin headless
exec "${RUST_ANYTHING:-rust-anything}" app replay . \
	--build "rust/app-cases/quiet.sh ${CARGO_TARGET_DIR:-rust/target}/release/headless"
