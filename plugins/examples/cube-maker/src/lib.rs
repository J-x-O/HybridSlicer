//! Cube maker: a card beside the model with a size and an Add cube button, and an Add menu
//! item. An example of a plugin of kind `ui`: it answers events with items and commands.
use hybridslicer_plugin::{json, ui_plugin, Value};

ui_plugin!(manifest = "../manifest.json", event = event);

fn event(e: &Value) -> Result<Value, String> {
    let target = e["target"].as_str().unwrap_or_default();
    match e["type"].as_str().unwrap_or_default() {
        // The menu item has no card, so it adds a cube of a fixed size.
        "click" if e["card"].is_null() && target == "cube" => Ok(json!({"commands": [add(30.0)]})),
        "click" if target == "add" => {
            let size = e["values"]["size"].as_f64().unwrap_or(20.0);
            Ok(json!({"commands": [add(size), {"command": "toast", "text": format!("Added a {size} mm cube.")}]}))
        }
        // Opening the card, or a new selection: show the items with what is selected now.
        "open" | "selection" => Ok(json!({"items": items(e)})),
        _ => Ok(json!({})),
    }
}

fn items(e: &Value) -> Vec<Value> {
    let selected: Vec<String> = e["context"]["selection"].as_array().into_iter().flatten().map(|o| {
        let s = &o["size"];
        format!("{}: {:.1} × {:.1} × {:.1} mm", o["name"].as_str().unwrap_or("?"), s[0].as_f64().unwrap_or(0.0), s[1].as_f64().unwrap_or(0.0), s[2].as_f64().unwrap_or(0.0))
    }).collect();
    let mut out = vec![
        json!({"type": "number", "id": "size", "label": "Size", "min": 1, "max": 200, "step": 0.5, "unit": "mm", "value": 20}),
        json!({"type": "button", "id": "add", "label": "Add cube"}),
        json!({"type": "separator"}),
    ];
    if selected.is_empty() {
        out.push(json!({"type": "text", "text": "Nothing is selected."}));
    } else {
        out.push(json!({"type": "text", "text": "Selected:"}));
        out.extend(selected.into_iter().map(|t| json!({"type": "text", "text": t})));
    }
    out
}

/// An `object.add` command for a cube of `s` mm, its triangles facing out.
fn add(s: f64) -> Value {
    let v: Vec<[f64; 3]> = (0..8).map(|i| [if i & 1 != 0 { s } else { 0.0 }, if i & 2 != 0 { s } else { 0.0 }, if i & 4 != 0 { s } else { 0.0 }]).collect();
    let t = [[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]];
    json!({"command": "object.add", "name": format!("Cube {s} mm"), "mesh": {"vertices": v, "triangles": t}})
}
