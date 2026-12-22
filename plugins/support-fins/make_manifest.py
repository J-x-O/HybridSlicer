#!/usr/bin/env python3
"""Writes manifest.json from Support Fins' own settings list and German texts.

    python3 build.py && python3 make_manifest.py

The labels, tips, defaults and ranges come from upstream's options.json (in the package
build.py unpacked for this computer), and the German translations from its website
(web/i18n/de.js at the release's commit), read with the V8 in that package. Settings
for resin (Direction, Pin depth) and Bridge counterbores (which cuts into the model, which a
support plugin can't do) are left out. Run it again after moving to a new upstream release.
"""
import json
import pathlib
import sys
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
COMMIT = "6c816d02b4984d25a5268260b21e14765c613c22"
DE_JS = f"https://raw.githubusercontent.com/gittrahan/support-fins/{COMMIT}/web/i18n/de.js"

# Our param name -> options.json key, in the order the rows show, by card.
CARDS = [
    ("SUPPORT FINS", [("mode", "mode"), ("threshold", "threshold"), ("coverage", "coverage"), ("plate_only", "plateOnly")]),
    ("TINES", [("tines", "tines"), ("tine_grip", "tineDensity")]),
    ("CLEARANCES", [("gap", "gap"), ("side_clearance", "sideClearance"), ("bottom_gap", "bottomGap"), ("line_anchors", "bottomAnchors"), ("bed_pad", "padStyle")]),
    ("SWAY BRACES", [("sway", "sway.on"), ("sway_grip_from", "sway.gripFrom"), ("sway_tine_spacing", "sway.tineSpacing"), ("sway_depth", "sway.reach")]),
    ("WALLS", [("cutouts", "cutout"), ("separate_walls", "separateWalls"), ("long_walls", "longWalls")]),
]
ADVANCED = {"side_clearance", "bottom_gap", "line_anchors", "sway_grip_from", "sway_tine_spacing", "separate_walls", "long_walls"}
PERCENT = {"coverage", "tine_grip", "sway_depth"}
# Choices are shown by their names here; main.py turns them back into the engine's values.
CHOICES = {
    "mode": (["Auto", "Full coverage", "Only drawn walls"], "Auto"),
    "bed_pad": (["Off", "Auto", "Light", "Sure hold"], "Auto"),
    "cutouts": (["None", "Diamond", "Triangle", "Arch", "Lattice", "Honeycomb"], "None"),
    "separate_walls": (["Auto", "On", "Off"], "Auto"),
}
MODE_TIP = (" Only drawn walls: no fins of its own, only the walls drawn with the fin tool on the plate.")
# German for the words this plugin adds; the rest comes from upstream.
OURS_DE = {
    "Support fins": "Stützfinnen",
    "Thin walls under each overhang that grip the part with one-layer tines and snap off clean. The fin engine is Support Fins by gittrahan (printfins.com), unchanged.":
        "Dünne Wände unter jedem Überhang, die das Teil mit einschichtigen Haltezacken greifen und sich sauber abbrechen lassen. Die Finnen berechnet Support Fins von gittrahan (printfins.com), unverändert.",
    "Placement mode": "Platzierung",
    "Auto": "Auto", "Full coverage": "Volle Abdeckung", "Only drawn walls": "Nur gezeichnete Wände",
    "Off": "Aus", "On": "An", "Light": "Leicht", "Sure hold": "Sicherer Halt",
    "None": "Keine", "Diamond": "Raute", "Triangle": "Dreieck", "Arch": "Bogen", "Lattice": "Gitter", "Honeycomb": "Waben",
    "SUPPORT FINS": "STÜTZFINNEN", "TINES": "HALTEZACKEN", "CLEARANCES": "ABSTÄNDE", "SWAY BRACES": "STÜTZRIPPEN", "WALLS": "WÄNDE",
    "DRAWN WALLS": "GEZEICHNETE WÄNDE", "Remove drawn walls": "Gezeichnete Wände entfernen",
    "Draw a fin: click where it starts on the model, then where it ends": "Finne zeichnen: klicke, wo sie auf dem Modell beginnt, dann wo sie endet",
    MODE_TIP.strip(): "Nur gezeichnete Wände: keine eigenen Finnen, nur die Wände, die mit dem Finnen-Werkzeug auf der Platte gezeichnet wurden.",
}


def german():
    """Upstream's German texts, keyed by the English, read by V8."""
    sys.path.insert(0, str(next((HERE / "target").glob("*/vendor"))))
    from py_mini_racer import MiniRacer
    src = urllib.request.urlopen(DE_JS).read().decode("utf-8")
    ctx = MiniRacer()
    table = json.loads(ctx.eval("JSON.stringify((" + src.replace("export default", "", 1).rstrip().rstrip(";") + "))"))
    # Plural entries ({"one", "other"}) don't fit a manifest's plain texts.
    return {k: v for k, v in table.items() if isinstance(v, str)}


def main():
    options_file = next((HERE / "target").glob("*/options.json"), None)
    if options_file is None:
        sys.exit("Run build.py first: this reads options.json from the package it unpacks.")
    options = {o["key"]: o for o in json.loads(options_file.read_text(encoding="utf-8"))["options"]}
    de_up = german()
    params, cards, de = {}, [], {}

    def text(english):
        if english in de_up:
            de[english] = de_up[english]
        elif english in OURS_DE:
            de[english] = OURS_DE[english]
        return english

    for title, rows in CARDS:
        cards.append({"id": title.lower().replace(" ", "-"), "title": text(title), "where": "settings", "printer": "fdm", "params": [n for n, _ in rows]})
        for name, key in rows:
            o = options[key]
            label = text(o["label"])
            tip = o.get("tooltip", "")
            text(tip)
            param = {"type": "bool" if o["type"] == "bool" else "choice" if o["type"] == "choice" else "number", "label": label}
            if name in CHOICES:
                param["options"], param["default"] = CHOICES[name]
                for c in param["options"]:
                    text(c)
            elif o["type"] == "bool":
                param["default"] = o["default"]
            else:
                scale = 100 if name in PERCENT else 1
                param["default"], param["min"], param["max"] = (round(o[k] * scale, 6) for k in ("default", "min", "max"))
                unit = "%" if name in PERCENT else (o.get("hint") if o.get("hint") in ("°", "mm") else "mm up" if o.get("hint") == "mm up" else "")
                if unit:
                    param["unit"] = "mm" if unit == "mm up" else unit
            if name == "mode":
                tip += MODE_TIP
                text(MODE_TIP.strip())
            param["tip"] = tip
            if name in ADVANCED:
                param["advanced"] = True
            params[name] = param
    cards.append({"id": "drawn", "title": text("DRAWN WALLS"), "where": "object", "printer": "fdm", "dynamic": True, "selection": True})
    text("Remove drawn walls")
    manifest = {
        "$schema": "../../docs/plugin-manifest.schema.json",
        "abi": 1,
        "api": 1,
        "id": "org.hybridslicer.support-fins",
        "name": text("Support fins"),
        "version": "1.0.0",
        "author": "gittrahan (Support Fins engine, MIT), HybridSlicer",
        "description": text("Thin walls under each overhang that grip the part with one-layer tines and snap off clean. The fin engine is Support Fins by gittrahan (printfins.com), unchanged."),
        "kind": "support",
        "printer": "fdm",
        "runtime": {"type": "python", "entry": "main.py", "python": ">=3.8"},
        "time": 900,
        "permissions": ["progress", "ui.card", "ui.tool", "commands"],
        "commandAllowlist": ["object.data.set"],
        "params": params,
        "translations": {"de": de},
        "contributes": {
            "cards": cards,
            "tools": [{"id": "draw", "icon": "support", "tip": text("Draw a fin: click where it starts on the model, then where it ends")}],
        },
    }
    # The mode's tip is joined from two texts: German for the whole.
    mode_tip = params["mode"]["tip"]
    if options["mode"]["tooltip"] in de:
        de[mode_tip] = de[options["mode"]["tooltip"]] + " " + OURS_DE[MODE_TIP.strip()]
    (HERE / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    missing = sorted({p["label"] for p in params.values()} - set(de))
    print(f"Wrote manifest.json: {len(params)} values, {len(de)} German texts" + (f"; no German for {missing}" if missing else ""))


if __name__ == "__main__":
    main()
