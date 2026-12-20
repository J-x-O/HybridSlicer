//! Care for big layers: after a layer with a large lit area, lift slower and rest longer before
//! the next light. An example of a `resin-layers` plugin.
use hybridslicer_plugin::{json, json_plugin, Params, Value};

json_plugin!(manifest = "../manifest.json", run = run);

fn run(layer: Value, p: &Params) -> Result<Value, String> {
    let area = layer["area_mm2"].as_f64().unwrap_or(0.0);
    // Bottom layers have their own slow settings already.
    if layer["bottom"].as_bool().unwrap_or(false) || area < p.number("area")? {
        return Ok(json!({}));
    }
    let wait = layer["wait_s"].as_f64().unwrap_or(0.0).max(p.number("wait")?);
    Ok(json!({"lift_speed": p.number("lift_speed")?, "wait_s": wait}))
}
