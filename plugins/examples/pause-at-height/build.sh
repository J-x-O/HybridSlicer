#!/bin/sh
# Builds the plugin and refreshes the copy the slicer's tests use
# (tests/fixtures/plugins/pause_at_height.wasm).
set -e
cd "$(dirname "$0")"
# Needs a compiler with the wasm32-unknown-unknown target. When another cargo or rustc comes
# first on the PATH, name the right one: RUSTC=~/.rustup/toolchains/<toolchain>/bin/rustc ./build.sh
cargo build --release --target wasm32-unknown-unknown
mkdir -p ../../../tests/fixtures/plugins
cp target/wasm32-unknown-unknown/release/pause_at_height.wasm ../../../tests/fixtures/plugins/
