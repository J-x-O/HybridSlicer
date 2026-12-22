"""Pillar supports: an example of a HybridSlicer support plugin written in Python.

Every surface that faces down more steeply than the angle gets square pillars on a grid. A
pillar stands on the plate, or on the model where the model is below it, and keeps the
print's top gap under the surface it holds. Its last two layers are interface, so the
surface rests on dense lines. Small and slow on big models: it is a starting point.
"""

import math

import hybridslicer_plugin as hs


def block(x, y, half, z0, z1):
    """A box around (x, y), `half` wide either way, from z0 to z1."""
    v = [(x + sx * half, y + sy * half, z) for z in (z0, z1) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    t = [(0, 2, 1), (0, 3, 2), (4, 5, 6), (4, 6, 7)]
    for i in range(4):
        j = (i + 1) % 4
        t += [(i, j, j + 4), (i, j + 4, i + 4)]
    return hs.Mesh(v, t)


def down_hit(mesh, x, y, below):
    """The highest point of the model under (x, y) lower than `below`, or None."""
    best = None
    for a, b, c in mesh.triangles:
        (ax, ay, az), (bx, by, bz), (cx, cy, cz) = mesh.vertices[a], mesh.vertices[b], mesh.vertices[c]
        d = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
        if abs(d) < 1e-12:
            continue
        u = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / d
        v = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / d
        if u < 0 or v < 0 or u + v > 1:
            continue
        z = u * az + v * bz + (1 - u - v) * cz
        if z < below - 1e-3 and (best is None or z > best):
            best = z
    return best


@hs.support
def run(mesh, job, p):
    layer = job.get("layer_height") or 0.2
    first = job.get("first_layer_height") or layer
    gap = layer * max(1, job.get("z_gap_layers") or 1)
    limit = -math.cos(math.radians(p.number("angle")))
    spacing, half = p.number("spacing"), p.number("size") / 2
    # The lowest overhang in each grid cell, and every face that needs holding up.
    cells = {}
    held = []
    for n, (a, b, c) in enumerate(mesh.triangles):
        if n % 500 == 0 and hs.cancelled():
            raise RuntimeError("Cancelled")
        pa, pb, pc = mesh.vertices[a], mesh.vertices[b], mesh.vertices[c]
        ux, uy, uz = (pb[i] - pa[i] for i in range(3))
        vx, vy, vz = (pc[i] - pa[i] for i in range(3))
        nx, ny, nz = uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx
        size = math.sqrt(nx * nx + ny * ny + nz * nz)
        if size == 0 or nz / size > limit:
            continue
        x, y, z = ((pa[i] + pb[i] + pc[i]) / 3 for i in range(3))
        if z < first * 1.5:
            continue
        held.append(n)
        cell = (round(x / spacing), round(y / spacing))
        if cell not in cells or z < cells[cell][2]:
            cells[cell] = (x, y, z)
    out = hs.Supports()
    pillars = 0
    for done, (x, y, z) in enumerate(sorted(cells.values())):
        hs.progress(done, len(cells))
        top = z - gap
        ground = down_hit(mesh, x, y, z)
        bottom = 0.0 if ground is None else ground + gap
        if top - bottom < 2 * layer:
            continue
        cap = max(bottom, top - 2 * layer)
        if cap > bottom:
            out.add(block(x, y, half, bottom, cap), hs.SUPPORT)
        out.add(block(x, y, half, cap, top), hs.INTERFACE)
        pillars += 1
    if not cells:
        out.warn("Nothing faces down steeply enough to need pillars.")
    else:
        out.tell("%d pillars hold up %d faces." % (pillars, len(held)))
        # The faces it holds up show in blue on the plate.
        out.mark(held, "info")
    return out


hs.main()
