#!/usr/bin/env python3
"""Packs Support fins as target/support-fins-<system>.hsplugin, one package for each system.

    python3 build.py                  # this computer's system
    python3 build.py linux-x64 mac-arm64
    python3 build.py all

Nothing is compiled here. The fin engine and the V8 that runs it come from Support Fins'
own release (gittrahan/support-fins, MIT): its FreeCAD plugin for each system holds the
engine bundle built from the release's commit (fins_engine.js, by its plugins/shared/
bundle.py), options.json, the Python host (supportfins_host.py) and mini-racer with V8
for that system. Each download is checked against the SHA-256 below before it is used,
so a package always holds exactly that release. A new upstream release means new hashes
here and, when its settings changed, `python3 make_manifest.py` again.
"""
import hashlib
import io
import json
import os
import pathlib
import platform
import shutil
import sys
import urllib.request
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
RELEASE = "v1.0.20"   # commit 6c816d02b4984d25a5268260b21e14765c613c22
URL = "https://github.com/gittrahan/support-fins/releases/download/{release}/support-fins-freecad-{system}.zip"
SHA256 = {
    "linux-x64": "5df57d36a21188e614ebd17f88fcf23ae80cbb6c1a56d9fce153559433508300",
    "linux-arm64": "8030d0b97d201124c002d901d9e10ca5b59c88c0bde03d5f48c3a7144030e03e",
    "mac-arm64": "2ede7948ff285bab4a5d05a1a11ff4ae45c20a0ca511858c313ebaca0ca0742a",
    "mac-x64": "bf5b5872eb95d59677f02c658cf1cbf38eb3d55bca89f35b8bb318bd30055400",
    "windows-x64": "fdc1524ecdf1cb5bfa1d09bdc23040987e42658a904e45e4906bf3818c0e7c4d",
}
# What is taken from upstream's package, below its SupportFins/ folder.
TAKEN = ("fins_engine.js", "options.json", "supportfins_host.py")
OURS = ("manifest.json", "main.py", "README.md")


def this_system():
    machine = platform.machine().lower()
    arm = machine in ("arm64", "aarch64")
    if sys.platform == "darwin":
        return "mac-arm64" if arm else "mac-x64"
    if sys.platform == "win32":
        return "windows-x64"
    return "linux-arm64" if arm else "linux-x64"


def download(system):
    """Upstream's package for `system`, downloaded once into target/download/ and checked."""
    cache = HERE / "target" / "download" / f"support-fins-freecad-{system}.zip"
    if not cache.exists():
        cache.parent.mkdir(parents=True, exist_ok=True)
        url = URL.format(release=RELEASE, system=system)
        print(f"Downloading {url}")
        with urllib.request.urlopen(url) as r:
            data = r.read()
        cache.write_bytes(data)
    data = cache.read_bytes()
    got = hashlib.sha256(data).hexdigest()
    if got != SHA256[system]:
        cache.unlink()
        sys.exit(f"{cache.name} isn't the file this build expects (SHA-256 {got}); it was removed. Run again to download it anew.")
    return zipfile.ZipFile(io.BytesIO(data))


def pack(system):
    upstream = download(system)
    folder = HERE / "target" / system
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for name in upstream.namelist():
        rel = name.split("/", 1)[1] if "/" in name else ""
        if rel in TAKEN or (rel.startswith("vendor/py_mini_racer/") and not rel.endswith("/")):
            (folder / rel).parent.mkdir(parents=True, exist_ok=True)
            (folder / rel).write_bytes(upstream.read(name))
    for name in OURS:
        if (HERE / name).exists():   # the first build, before make_manifest.py, has no manifest yet
            shutil.copy(HERE / name, folder / name)
    shutil.copy(HERE.parent / "sdk-python" / "hybridslicer_plugin.py", folder / "hybridslicer_plugin.py")
    shutil.copytree(HERE / "licenses", folder / "licenses")
    (folder / "system.json").write_text(json.dumps({"system": system, "upstream": RELEASE}) + "\n", encoding="utf-8")
    manifest = json.loads((HERE / "manifest.json").read_text(encoding="utf-8")) if (HERE / "manifest.json").exists() else {"id": "?", "version": "?"}
    out = HERE / "target" / f"support-fins-{system}.hsplugin"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(folder.rglob("*")):
            if f.is_file():
                z.write(f, f.relative_to(folder).as_posix())
    print(f"Packed {out.relative_to(HERE)} ({out.stat().st_size / 1e6:.1f} MB), {manifest['id']} {manifest['version']}")
    return out


if __name__ == "__main__":
    args = sys.argv[1:] or [this_system()]
    if args == ["all"]:
        args = list(SHA256)
    for s in args:
        if s not in SHA256:
            sys.exit(f"No package for {s!r}: the systems are {', '.join(SHA256)}.")
        pack(s)
    print("Check one with:  hybridslicer --plugin-check target/support-fins-<system>.hsplugin")
