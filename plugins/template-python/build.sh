#!/bin/sh
# Packs the plugin as target/<id>.hsplugin: manifest.json, main.py and the SDK beside it (the
# copy next to main.py when there is one, else the one in this repository).
set -e
cd "$(dirname "$0")"
id=$(python3 -c 'import json; print(json.load(open("manifest.json"))["id"])')
if [ -z "$id" ]; then
    echo "manifest.json has no id" >&2
    exit 1
fi
sdk=hybridslicer_plugin.py
[ -f "$sdk" ] || sdk=../sdk-python/hybridslicer_plugin.py
rm -rf target/package && mkdir -p target/package
cp manifest.json main.py "$sdk" target/package/
(cd target/package && rm -f "../$id.hsplugin" && zip -qr "../$id.hsplugin" .)
echo "Packed target/$id.hsplugin. Check it with:"
echo "  hybridslicer --plugin-check target/$id.hsplugin"
