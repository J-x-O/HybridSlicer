# Support fins

Thin walls under each overhang that grip the part with one-layer **tines** and snap off clean,
as a support type of HybridSlicer's own. The fins are made by **[Support Fins] by gittrahan**
(MIT): the same engine as printfins.com and its Cura, Orca, FreeCAD and Blender plugins, run
unchanged. Thank you, gittrahan, for the engine and for letting HybridSlicer use it.

[Support Fins]: https://github.com/gittrahan/support-fins

## Using it

Install `support-fins-<system>.hsplugin` for your computer with **Plugins › Install plugin…**.
It is a Python plugin: it runs with the Python set under **File › Preferences › Plugins**
(3.8 or newer) and needs nothing installed besides; its package carries V8.

- **Support type › Support fins** on the Support tab turns it on. Its settings show below:
  placement (Auto, Full coverage, or only the walls you draw), the overhang angle, tines and
  their grip, clearances, the bed pad, sway braces for tall parts, and cutouts.
- The fins show on the plate before slicing, and so does what Support Fins says about the part
  (walls, tines, overhangs it couldn't reach, pieces left floating). Faces the fins hold up
  are painted blue, slivers and small holes left for bridging amber.
- The **fin tool** among the plate's tools draws a wall by hand: click on the model where it
  starts, then where it ends. Shift-click a drawn wall to take it away. Drawn walls stay with
  the model (and in the project) when you move or turn it. The model's **DRAWN WALLS** card
  counts them and removes them.
- The fins print as part of the model, fused to it by their tines, which is how Support Fins'
  own plugins bake them in. Slice and print as usual.

Left out for now: Bridge counterbores (they cut steps into the model, which a support plugin
can't do yet), and vertical tines and pin depth, which are for resin.

## Building the packages

    python3 build.py                  # this computer's system
    python3 build.py all              # linux-x64, linux-arm64, mac-arm64, mac-x64, windows-x64

Nothing is compiled. `build.py` downloads Support Fins' FreeCAD plugin of release v1.0.20 for
each system, checks it against the SHA-256 in the script, and takes from it the engine bundle
(`fins_engine.js`, built by upstream's `plugins/shared/bundle.py` from commit
`6c816d02b4984d25a5268260b21e14765c613c22`), `options.json`, upstream's Python host
`supportfins_host.py` and mini-racer with V8 for that system. It packs them with `main.py`,
`manifest.json`, the Python SDK and `licenses/` into `target/support-fins-<system>.hsplugin`.

`manifest.json` is written by `make_manifest.py` from upstream's `options.json` and the German
texts of its website (`web/i18n/de.js`). To move to a newer upstream release, change the
release and the hashes in `build.py`, run `build.py`, then `make_manifest.py`, and check that
the plugin still slices (`cargo test -- --ignored live_support_fins` in HybridSlicer).

## Licenses

This folder's own files are MIT OR Apache-2.0, like HybridSlicer. Each package also holds, with
their licenses in `licenses/`: Support Fins (MIT, gittrahan), mini-racer (ISC), V8 (BSD
3-Clause), ICU data (Unicode License V3), and inside the engine bundle Clipper (Boost) and JSBN
(Tom Wu's MIT-style license).
