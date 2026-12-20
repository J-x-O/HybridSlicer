//! Flow for one kind of line: multiplies the flow of every line of one kind (sparse infill,
//! outer wall, ...) from a height up. An example of an `fdm-layers` plugin.
use hybridslicer_plugin::{json_plugin, Params, Value};

json_plugin!(manifest = "../manifest.json", run = run);

fn run(mut layer: Value, p: &Params) -> Result<Value, String> {
    let (feature, flow, from) = (p.choice("feature")?.to_owned(), p.number("flow")?, p.number("from")?);
    if layer["z"].as_f64().unwrap_or(0.0) < from - 1e-6 || flow == 1.0 {
        return Ok(layer);
    }
    let change = |paths: &mut Value| {
        for path in paths.as_array_mut().into_iter().flatten() {
            if path["feature"] == feature.as_str() {
                path["flow"] = (path["flow"].as_f64().unwrap_or(1.0) * flow).into();
            }
        }
    };
    for object in layer["objects"].as_array_mut().into_iter().flatten() {
        for island in object["islands"].as_array_mut().into_iter().flatten() {
            for depth in island["walls"].as_array_mut().into_iter().flatten() {
                change(depth);
            }
            for key in ["thin", "fill", "ironing"] {
                change(&mut island[key]);
            }
        }
        change(&mut object["support"]);
    }
    Ok(layer)
}
