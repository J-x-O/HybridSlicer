//! Pause at height: puts a pause command in front of the first layer at or above a height, so
//! the printer stops there for a filament change or to drop a magnet or a nut into the print.

use hybridslicer_plugin::{gcode_plugin, GcodeLayer, Params};

gcode_plugin!(manifest = "../manifest.json", run = run);

fn run(layer: &GcodeLayer, gcode: &str, p: &Params) -> Result<String, String> {
    let height = p.number("height")?;
    if layer.first_at_or_above(height) {
        let command = p.choice("command")?;
        return Ok(format!("; Pause at {height:.2} mm (Pause at height plugin)\n{command}\n{gcode}"));
    }
    Ok(gcode.to_owned())
}
