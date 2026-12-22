"""Support fins for HybridSlicer: thin walls under each overhang that grip the part with
one-layer tines and snap off clean, from Support Fins by gittrahan
(https://github.com/gittrahan/support-fins, MIT).

The geometry is entirely Support Fins' own engine, the same one printfins.com and its Cura,
Orca and FreeCAD plugins run, unchanged: fins_engine.js, run in V8 through mini-racer by
upstream's Python host (supportfins_host.py). This file only hands it each model with the
print's layers and nozzle, and gives back the fins, the faces they hold up and the report.

The fins print as part of the model (role PART), fused to it by their tines, as upstream's
plugins bake them in. Walls drawn by hand with the plate tool are kept on the model in its
own coordinates (object.data.set) and built with the engine's Draw mode.
"""
import base64
import json
import math
import os
import sys
from array import array

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "vendor"))
sys.path.insert(0, HERE)

import hybridslicer_plugin as hs  # noqa: E402

# Settings the engine doesn't take from this plugin: Bridge counterbores cut steps into the
# part, which a support plugin can't do, so the engine leaves them out for an unknown host.
HOST = "hybridslicer"

# The manifest's values -> the engine's options (options.json keys), with how to convert.
CHOICES = {
    "mode": {"Auto": "auto", "Full coverage": "full", "Only drawn walls": "drawn"},
    "bed_pad": {"Off": "off", "Auto": "auto", "Light": "light", "Sure hold": "sure"},
    "cutouts": {"None": "none", "Diamond": "diamond", "Triangle": "triangle", "Arch": "arch", "Lattice": "lattice", "Honeycomb": "honeycomb"},
    "separate_walls": {"Auto": "auto", "On": "on", "Off": "off"},
}
KEYS = {
    "mode": "mode", "threshold": "threshold", "coverage": "coverage", "plate_only": "plateOnly",
    "tines": "tines", "tine_grip": "tineDensity",
    "gap": "gap", "side_clearance": "sideClearance", "bottom_gap": "bottomGap", "line_anchors": "bottomAnchors", "bed_pad": "padStyle",
    "sway": "sway.on", "sway_grip_from": "sway.gripFrom", "sway_tine_spacing": "sway.tineSpacing", "sway_depth": "sway.reach",
    "cutouts": "cutout", "separate_walls": "separateWalls", "long_walls": "longWalls",
}
# Shown in percent here, 0..1 in the engine.
PERCENT = {"coverage", "tine_grip", "sway_depth"}

_ctx = None


def engine():
    """V8 with the fin engine, started once for this program."""
    global _ctx
    if _ctx is None:
        if not os.path.isfile(os.path.join(HERE, "fins_engine.js")):
            raise RuntimeError("the fin engine is missing from the package; build it with build.py")
        try:
            import supportfins_host
            _ctx = supportfins_host.host_engine(open(os.path.join(HERE, "fins_engine.js"), encoding="utf-8").read())
        except OSError as e:
            built = json.load(open(os.path.join(HERE, "system.json"))).get("system", "?") if os.path.isfile(os.path.join(HERE, "system.json")) else "?"
            raise RuntimeError(f"V8 couldn't start ({e}). This package is for {built}; install the one for this computer") from None
    return _ctx


def engine_options(ctx, p, job):
    """The print's values and its layers and nozzle -> checked engine options."""
    import supportfins_host
    values = {}
    for name, key in KEYS.items():
        v = p.get(name)
        if name in CHOICES:
            v = CHOICES[name].get(v, v)
        elif name in PERCENT:
            v = float(v) / 100.0
        values[key] = v
    if values["mode"] == "drawn":
        values["mode"] = "auto"
    values["tineDir"] = "horizontal"   # filament prints
    values["layerHeight"] = float(job.get("layer_height") or 0.2)
    if job.get("nozzle"):
        values["nozzle"] = float(job["nozzle"])
    options = supportfins_host.host_options(ctx, values, HOST)
    return options


def levels_of(job, bottom):
    """The print's layer boundaries from the model's bottom up, as the engine wants them."""
    tops = [float(z) - bottom for z in job.get("levels") or []]
    out = [0.0]
    for z in tops:
        if z > out[-1] + 1e-6:
            out.append(round(z, 6))
    return out if len(out) > 2 else None


def soup_of(mesh):
    """The model as the engine's triangle soup: float64 x, y, z of each corner."""
    v = mesh.vertices
    flat = array("d", (c for t in mesh.triangles for i in t for c in v[i]))
    if sys.byteorder != "little":
        flat.byteswap()
    return base64.b64encode(flat.tobytes()).decode("ascii")


def triangles_of(out):
    """An engine answer's triangles, back on the plate: a list of corner triples."""
    seated = array("f")
    seated.frombytes(base64.b64decode(out["triangles"]))
    if sys.byteorder != "little":
        seated.byteswap()
    off = out["offset"]
    o = (off["x"], off["y"], off["z"])
    pts = [(seated[i] - o[0], seated[i + 1] - o[1], seated[i + 2] - o[2]) for i in range(0, len(seated), 3)]
    return [pts[i:i + 3] for i in range(0, len(pts), 3)]


def mesh_of(tris):
    """Triangles as one mesh, corners that meet shared, so each piece is closed."""
    index, verts, faces = {}, [], []
    for tri in tris:
        face = []
        for p in tri:
            k = (round(p[0], 5), round(p[1], 5), round(p[2], 5))
            if k not in index:
                index[k] = len(verts)
                verts.append(k)
            face.append(index[k])
        if len(set(face)) == 3:
            faces.append(tuple(face))
    return hs.Mesh(verts, faces)


def place(pose, p):
    """A point in the model's own coordinates, on the plate (pose: 16 numbers, by column)."""
    x, y, z = p
    return tuple(pose[r] * x + pose[4 + r] * y + pose[8 + r] * z + pose[12 + r] for r in range(3))


def unplace(pose, p):
    """A point on the plate, in the model's own coordinates."""
    m = [[pose[c * 4 + r] for c in range(3)] for r in range(3)]
    d = [p[r] - pose[12 + r] for r in range(3)]
    det = (m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
           + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]))
    if abs(det) < 1e-12:
        raise ValueError("the model's placement can't be turned back")
    inv = [[(m[(r + 1) % 3][(c + 1) % 3] * m[(r + 2) % 3][(c + 2) % 3] - m[(r + 1) % 3][(c + 2) % 3] * m[(r + 2) % 3][(c + 1) % 3]) / det
            for r in range(3)] for c in range(3)]
    return tuple(round(sum(inv[r][k] * d[k] for k in range(3)), 4) for r in range(3))


def walls_of(data):
    walls = (data or {}).get("walls") if isinstance(data, dict) else None
    return [w for w in walls or [] if isinstance(w, list) and len(w) == 2]


@hs.support
def run(mesh, job, p):
    out = hs.Supports()
    if not mesh.triangles:
        return out
    import supportfins_host as host
    ctx = engine()
    options = engine_options(ctx, p, job)
    bottom = min(v[2] for v in mesh.vertices)
    levels = levels_of(job, bottom)
    if levels:
        options["levels"] = levels
    soup = soup_of(mesh)
    tris = []
    if p.get("mode") != "Only drawn walls":
        hs.progress(0, 2)
        got = json.loads(ctx.call("SupportFinsEngine.computeFinsB64", soup, json.dumps(options)))
        tris += triangles_of(got)
        stats = got["stats"]
        line = host.host_report(stats)
        unserved = stats.get("unserved") or 0
        if unserved:
            try:
                hint = json.loads(ctx.call("SupportFinsEngine.tiltHintB64", soup, json.dumps(options), int(unserved), int(stats.get("floating") or 0)))
                if hint:
                    line += "; " + host.tilt_words(hint)
            except Exception as e:  # the hint is extra: the fins stand without it
                hs.log(f"no tilt hint: {e}", 1)
        out.tell(line)
        if unserved or stats.get("floating") or stats.get("fullBare") or stats.get("supportFindings"):
            out.warn(line)
        # The site's red (overhangs the fins hold) and amber (slivers and small holes left
        # for bridging) after generating.
        if got["overFaces"]:
            out.mark(got["overFaces"], "info")
        if got["smallFaces"]:
            out.mark(got["smallFaces"], "warn")
    walls = walls_of(job.get("data"))
    pose = job.get("pose") or [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
    built = 0
    for n, (a, b) in enumerate(walls):
        hs.progress(1, 2)
        a, b = place(pose, a), place(pose, b)
        got = json.loads(ctx.call("SupportFinsEngine.drawWallB64", soup, json.dumps(list(a)), json.dumps(list(b)), json.dumps(options)))
        if got.get("ok"):
            tris += triangles_of(got)
            built += 1
        else:
            out.warn(f"The wall drawn by hand number {n + 1} can't be built: {got.get('reason')}")
    if walls:
        out.tell(f"{built} of {len(walls)} walls drawn by hand")
    if tris:
        out.add(mesh_of(tris), hs.PART)
    return out


# Words the plugin draws on the plate itself.
WORDS = {
    "Click where the wall ends.": {"de": "Klicke, wo die Wand endet.", "fr": "Cliquez où le mur se termine.", "es": "Haz clic donde termina la pared."},
    "Draw walls on the model: click where one starts, then where it ends. Shift-click a drawn wall to take it away.": {
        "de": "Wände auf das Modell zeichnen: klicke, wo eine beginnt, dann wo sie endet. Umschalt-Klick auf eine gezeichnete Wand nimmt sie weg.",
        "fr": "Dessinez des murs sur le modèle : cliquez où un mur commence, puis où il se termine. Maj-clic sur un mur dessiné l'enlève.",
        "es": "Dibuja paredes en el modelo: haz clic donde empieza una y luego donde termina. Mayús-clic en una pared dibujada la quita."},
    "A wall needs to be at least 2 mm long.": {"de": "Eine Wand muss mindestens 2 mm lang sein.", "fr": "Un mur doit mesurer au moins 2 mm.", "es": "Una pared debe medir al menos 2 mm."},
    "Both ends of a wall go on the same model.": {"de": "Beide Enden einer Wand gehören auf dasselbe Modell.", "fr": "Les deux extrémités d'un mur vont sur le même modèle.", "es": "Los dos extremos de una pared van en el mismo modelo."},
    "One wall drawn by hand on {name}.": {"de": "Eine von Hand gezeichnete Wand auf {name}.", "fr": "Un mur dessiné à la main sur {name}.", "es": "Una pared dibujada a mano en {name}."},
    "{n} walls drawn by hand on {name}.": {"de": "{n} von Hand gezeichnete Wände auf {name}.", "fr": "{n} murs dessinés à la main sur {name}.", "es": "{n} paredes dibujadas a mano en {name}."},
    "Pick a model to see the walls drawn on it.": {"de": "Wähle ein Modell, um die darauf gezeichneten Wände zu sehen.", "fr": "Choisissez un modèle pour voir les murs dessinés dessus.", "es": "Elige un modelo para ver las paredes dibujadas en él."},
}


def word(text, **values):
    return WORDS.get(text, {}).get(hs.language(), text).format(**values)


def wall_lines(pose, walls, colour="#3fa9f5"):
    return [{"points": [list(place(pose, a)), list(place(pose, b))], "color": colour} for a, b in walls]


def nearest(walls, at):
    """The drawn wall closest to `at` (model coordinates), and how far it is."""
    best = (None, float("inf"))
    for i, (a, b) in enumerate(walls):
        ab = [b[k] - a[k] for k in range(3)]
        length = sum(c * c for c in ab) or 1e-12
        t = max(0.0, min(1.0, sum((at[k] - a[k]) * ab[k] for k in range(3)) / length))
        d = math.dist(at, [a[k] + t * ab[k] for k in range(3)])
        if d < best[1]:
            best = (i, d)
    return best


@hs.event
def event(e):
    kind, value = e.get("type"), e.get("value")
    if kind == "tool":
        if value:
            return {"state": None, "overlay": None, "message": word("Draw walls on the model: click where one starts, then where it ends. Shift-click a drawn wall to take it away.")}
        return {"state": None, "overlay": None}
    if kind == "pick":
        return pick(value or {}, e.get("state") or {})
    if kind in ("open", "selection", "click"):
        return card(e, kind == "click" and e.get("target") == "clear")
    return {}


def pick(v, state):
    if v.get("object") is None or not v.get("pose"):
        return {"state": None, "overlay": None}
    obj, pose = v["object"], v["pose"]
    at = unplace(pose, v["point"])
    data = v.get("data") if isinstance(v.get("data"), dict) else {}
    walls = walls_of(data)
    if v.get("modifiers", {}).get("shift"):
        i, d = nearest(walls, at)
        if i is None or d > 3.0:
            return {"state": None, "overlay": None}
        walls.pop(i)
        return {"state": None, "overlay": None, "commands": [{"command": "object.data.set", "id": obj, "data": dict(data, walls=walls) if walls else None}]}
    start = state.get("start")
    if start is None:
        point = {"at": v["point"], "color": "#3fa9f5", "size": 10}
        return {"state": {"object": obj, "start": list(at)}, "overlay": {"points": [point], "labels": [{"at": v["point"], "text": word("Click where the wall ends.")}], "lines": wall_lines(pose, walls, "#3fa9f580")}}
    if state.get("object") != obj:
        return {"state": None, "overlay": None, "message": word("Both ends of a wall go on the same model.")}
    if math.dist(start, at) < 2.0:
        return {"state": None, "overlay": None, "message": word("A wall needs to be at least 2 mm long.")}
    walls.append([start, list(at)])
    return {"state": None, "overlay": None, "commands": [{"command": "object.data.set", "id": obj, "data": dict(data, walls=walls)}]}


def card(e, clear):
    """The object card: the walls drawn on the selected models, and a button to take them away."""
    chosen = (e.get("context") or {}).get("selection") or []
    commands, items = [], []
    for o in chosen:
        walls = walls_of(o.get("data"))
        if clear and walls:
            commands.append({"command": "object.data.set", "id": o["id"], "data": None})
            walls = []
        line = "One wall drawn by hand on {name}." if len(walls) == 1 else "{n} walls drawn by hand on {name}."
        items.append({"type": "text", "text": word(line, n=len(walls), name=o.get("name", ""))})
    if not chosen:
        items.append({"type": "text", "text": word("Pick a model to see the walls drawn on it.")})
    items.append({"type": "button", "id": "clear", "label": "Remove drawn walls", "enabled": any(walls_of(o.get("data")) for o in chosen) and not clear})
    answer = {"items": items}
    if commands:
        answer["commands"] = commands
    return answer


hs.main()
