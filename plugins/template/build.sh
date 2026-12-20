#!/bin/sh
# Builds the plugin into target/wasm32-unknown-unknown/release/<name>.wasm.
set -e
cd "$(dirname "$0")"
# Needs a compiler with the wasm32-unknown-unknown target. When another cargo or rustc comes
# first on the PATH, name the right one: RUSTC=~/.rustup/toolchains/<toolchain>/bin/rustc ./build.sh
cargo build --release --target wasm32-unknown-unknown
name=$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -n 1 | tr - _)
echo "Built target/wasm32-unknown-unknown/release/$name.wasm. Check it with:"
echo "  hybridslicer --plugin-check target/wasm32-unknown-unknown/release/$name.wasm"
