#!/bin/sh
# Builds the plugin and refreshes the copy the slicer's tests use
# (tests/fixtures/plugins/subdivide.wasm).
#
#   ./build.sh          the WebAssembly module
#   ./build.sh native   also the same plugin as a program for this computer, packed as
#                       target/subdivide-native.hsplugin (see "Runtimes" in docs/plugins.md)
set -e
cd "$(dirname "$0")"
# Needs a compiler with the wasm32-unknown-unknown target. When another cargo or rustc comes
# first on the PATH, name the right one: RUSTC=~/.rustup/toolchains/<toolchain>/bin/rustc ./build.sh
cargo build --release --lib --target wasm32-unknown-unknown
mkdir -p ../../../tests/fixtures/plugins
cp target/wasm32-unknown-unknown/release/subdivide.wasm ../../../tests/fixtures/plugins/

if [ "$1" = native ]; then
    cargo build --release --bin subdivide
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64) sys=linux-x86_64 ;;
        Linux-aarch64) sys=linux-aarch64 ;;
        Darwin-arm64) sys=macos-aarch64 ;;
        Darwin-x86_64) sys=macos-x86_64 ;;
        *) echo "Pack it by hand on this system." >&2; exit 1 ;;
    esac
    pkg=target/package
    rm -rf "$pkg" && mkdir -p "$pkg/bin"
    cp target/release/subdivide "$pkg/bin/subdivide-$sys"
    # The same manifest, plus where the program is.
    sed "s|\"kind\": \"mesh-tool\",|\"kind\": \"mesh-tool\",\n  \"runtime\": {\"type\": \"native\", \"entry\": {\"$sys\": \"bin/subdivide-$sys\"}},|" manifest.json > "$pkg/manifest.json"
    (cd "$pkg" && rm -f ../subdivide-native.hsplugin && zip -qr ../subdivide-native.hsplugin .)
    echo "target/subdivide-native.hsplugin"
fi
