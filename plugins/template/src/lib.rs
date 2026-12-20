//! A starting point for a plugin: a G-code plugin that writes a note in front of every few
//! layers. Copy this folder, change `manifest.json` (id, name, kind, params) and `run`, then
//! build it with `./build.sh` and check it as `plugins/AGENTS.md` says.
//!
//! For another kind, swap the macro: `json_plugin!` (fdm-layers, resin-layers),
//! `generator_plugin!`, `mesh_tool_plugin!`, `exporter_plugin!` or `ui_plugin!`; the examples
//! next to this folder show each one.

use hybridslicer_plugin::{gcode_plugin, Block, GcodeLayer, Params};

gcode_plugin!(manifest = "../manifest.json", run = run);

/// Called once for the start block, once per layer (side by side, in any order) and once for
/// the end block. Return the text that takes the place of `gcode`.
fn run(layer: &GcodeLayer, gcode: &str, p: &Params) -> Result<String, String> {
    let every = p.int("every")?.max(1) as usize;
    if layer.block != Block::Layer || layer.index % every != 0 {
        // Nothing to do: hand the text back as it came.
        return Ok(gcode.to_owned());
    }
    let text = p.text("text")?.replace(['\n', '\r'], " ");
    Ok(format!("; {text} (layer {} of {}, Z {:.2} mm)\n{gcode}", layer.index + 1, layer.count, layer.z))
}
