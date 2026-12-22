"""A starting point for a plugin written in Python: a G-code plugin that writes a note in front
of every few layers. Copy this folder, change manifest.json (id, name, kind, params) and `work`,
then pack it with ./build.sh and check it as plugins/AGENTS.md says.

For another kind, swap the decorator: @hs.json_run (fdm-layers, resin-layers), @hs.generator,
@hs.mesh_tool, @hs.run (exporter: bytes in, bytes out), and @hs.event for cards and menus.
"""

import hybridslicer_plugin as hs


@hs.gcode
def work(gcode, p):
    """Called once for the start block, once per layer and once for the end block. Return the
    text that takes the place of `gcode`."""
    ctx = p.context
    layer = ctx.get("layer") or {}
    every = max(1, p.int("every"))
    if ctx.get("block") != "layer" or layer.get("index", 0) % every != 0:
        return gcode  # nothing to do: hand the text back as it came
    text = p.text("text").replace("\n", " ").replace("\r", " ")
    return "; %s (layer %d of %d, Z %.2f mm)\n%s" % (text, layer["index"] + 1, layer["count"], layer["z"], gcode)


hs.main()
