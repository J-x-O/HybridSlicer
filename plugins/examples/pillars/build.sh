#!/bin/sh
# Packs the plugin as target/<id>.hsplugin: manifest.json, main.py and the SDK beside it.
set -e
cd "$(dirname "$0")"
id=$(sed -n 's/^ *"id": "\(.*\)",/\1/p' manifest.json | head -n 1)
rm -rf target/package && mkdir -p target/package
cp manifest.json main.py target/package/
cp ../../sdk-python/hybridslicer_plugin.py target/package/
(cd target/package && rm -f "../$id.hsplugin" && zip -qr "../$id.hsplugin" .)
echo "Packed target/$id.hsplugin. Check it with:"
echo "  hybridslicer --plugin-check target/$id.hsplugin"
