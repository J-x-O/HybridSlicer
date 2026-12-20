#!/bin/sh
# Builds the plugin and refreshes the copy the slicer's tests use
# (tests/fixtures/plugins/numbered_gcode.wasm).
set -e
cd "$(dirname "$0")"
# Needs a compiler with the wasm32-unknown-unknown target. When another cargo or rustc comes
# first on the PATH, name the right one: RUSTC=~/.rustup/toolchains/<toolchain>/bin/rustc ./build.sh
cargo build --release --target wasm32-unknown-unknown
mkdir -p ../../../tests/fixtures/plugins
cp target/wasm32-unknown-unknown/release/numbered_gcode.wasm ../../../tests/fixtures/plugins/
