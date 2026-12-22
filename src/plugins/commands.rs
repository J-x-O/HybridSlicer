//! The app commands a plugin may run from its cards, menu items and buttons. A plugin names the
//! ones it needs in its manifest's `commandAllowlist`, and the person agrees to them when
//! installing it. None of them reads or writes a file, changes the person's preferences or
//! touches another plugin.
//!
//! An answer's commands are read and checked here, all of them before any runs; the window runs
//! them as one undo step (`app/plugins.rs`).

use crate::mesh::Mesh;
use glam::Vec3;
use serde_json::{Map, Value};

/// Every command a plugin may ask for.
pub const ALLOWED: &[&str] = &["setting.set", "plugin.params.set", "object.add", "object.select", "object.data.set", "object.rotate", "plate.arrange", "slice.start", "toast", "ui.open"];

/// The most a plugin may keep on one model with `object.data.set`, as JSON.
pub const MAX_OBJECT_DATA: usize = 1 << 20;

/// The windows `ui.open` may open.
pub const WINDOWS: &[&str] = &["printer", "material", "note", "mixes", "lists", "shortcuts", "about", "plugins"];

/// The most commands one answer may hold, and the largest model `object.add` takes.
pub const MAX_COMMANDS: usize = 64;
pub const MAX_TRIANGLES: usize = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warn,
    Bad,
}

#[derive(Clone, Debug)]
pub enum Command {
    /// Sets one print setting of the active process by its saved name.
    SettingSet { key: String, value: Value },
    /// Sets some of this plugin's own values in the print.
    ParamsSet(Map<String, Value>),
    ObjectAdd { name: String, mesh: Mesh },
    ObjectSelect(Vec<u64>),
    /// Keeps this plugin's own data on a model (`None` takes it away). It goes with the
    /// model into projects and into a support plugin's input.
    ObjectData { id: u64, data: Option<Value> },
    /// Turns a model by a rotation (x, y, z, w), about its middle, and sets it on the plate.
    ObjectRotate { id: u64, quat: glam::Quat },
    PlateArrange,
    SliceStart,
    Toast { text: String, tone: Tone },
    UiOpen(String),
}

impl Command {
    /// Whether it changes the plate, so the batch needs an undo step.
    pub fn changes_plate(&self) -> bool {
        matches!(self, Command::ObjectAdd { .. } | Command::PlateArrange | Command::ObjectData { .. } | Command::ObjectRotate { .. })
    }
}

/// Reads a model given as `{"vertices": [[x, y, z], ...], "triangles": [[a, b, c], ...]}`.
pub fn mesh_from_json(v: &Value) -> Result<Mesh, String> {
    let verts = v.get("vertices").and_then(Value::as_array).ok_or("the model has no \"vertices\" list")?;
    let tris = v.get("triangles").and_then(Value::as_array).ok_or("the model has no \"triangles\" list")?;
    if tris.is_empty() || tris.len() > MAX_TRIANGLES {
        return Err(format!("a model needs 1 to {MAX_TRIANGLES} triangles"));
    }
    let mut out = Mesh { v: Vec::with_capacity(verts.len()), t: Vec::with_capacity(tris.len()) };
    for p in verts {
        let c: Vec<f32> = p.as_array().map(|a| a.iter().filter_map(Value::as_f64).map(|x| x as f32).collect()).unwrap_or_default();
        if c.len() != 3 || c.iter().any(|x| !x.is_finite() || x.abs() > 1e5) {
            return Err("every vertex must be three numbers within 100 m".into());
        }
        out.v.push(Vec3::new(c[0], c[1], c[2]));
    }
    for t in tris {
        let i: Vec<u64> = t.as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
        if i.len() != 3 || i.iter().any(|&k| k as usize >= out.v.len()) {
            return Err("every triangle must be three vertex numbers that exist".into());
        }
        out.t.push([i[0] as u32, i[1] as u32, i[2] as u32]);
    }
    Ok(out)
}

/// Reads an answer's `commands`. Any command the plugin's allow-list doesn't name, or that is
/// wrong, refuses the whole list, so nothing runs.
pub fn parse(list: &Value, allowlist: &[String]) -> Result<Vec<Command>, String> {
    let Some(list) = list.as_array() else { return Err("\"commands\" must be a list".into()) };
    if list.len() > MAX_COMMANDS {
        return Err(format!("an answer may hold at most {MAX_COMMANDS} commands"));
    }
    let mut out = Vec::with_capacity(list.len());
    for c in list {
        let name = c.get("command").and_then(Value::as_str).ok_or("every command needs a \"command\" name")?;
        if !allowlist.iter().any(|a| a == name) {
            return Err(format!("the plugin may not run {name:?}: its manifest's commandAllowlist doesn't name it"));
        }
        let text = |k: &str| c.get(k).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| format!("{name} needs \"{k}\""));
        out.push(match name {
            "setting.set" => {
                let key = text("key")?;
                if key == "plugins" || key == "name" {
                    return Err(format!("setting.set can't change {key:?}"));
                }
                Command::SettingSet { key, value: c.get("value").cloned().ok_or("setting.set needs \"value\"")? }
            }
            "plugin.params.set" => Command::ParamsSet(c.get("values").and_then(Value::as_object).cloned().ok_or("plugin.params.set needs \"values\"")?),
            "object.add" => {
                let name = text("name").unwrap_or_else(|_| "Plugin model".into()).chars().take(100).collect();
                Command::ObjectAdd { name, mesh: mesh_from_json(c.get("mesh").ok_or("object.add needs \"mesh\"")?).map_err(|e| format!("object.add: {e}"))? }
            }
            "object.select" => {
                let ids = c.get("ids").and_then(Value::as_array).ok_or("object.select needs \"ids\"")?;
                Command::ObjectSelect(ids.iter().filter_map(Value::as_u64).collect())
            }
            "object.data.set" => {
                let id = c.get("id").and_then(Value::as_u64).ok_or("object.data.set needs the model's \"id\"")?;
                let data = c.get("data").cloned().filter(|d| !d.is_null());
                if data.as_ref().is_some_and(|d| serde_json::to_vec(d).map_or(usize::MAX, |b| b.len()) > MAX_OBJECT_DATA) {
                    return Err(format!("object.data.set may keep at most {} MiB on a model", MAX_OBJECT_DATA >> 20));
                }
                Command::ObjectData { id, data }
            }
            "object.rotate" => {
                let id = c.get("id").and_then(Value::as_u64).ok_or("object.rotate needs the model's \"id\"")?;
                let q: Vec<f32> = c.get("quat").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).map(|x| x as f32).collect()).unwrap_or_default();
                let quat = (q.len() == 4).then(|| glam::Quat::from_xyzw(q[0], q[1], q[2], q[3])).filter(|q| q.is_finite() && q.length() > 1e-6).ok_or("object.rotate needs \"quat\": [x, y, z, w], a rotation")?;
                Command::ObjectRotate { id, quat: quat.normalize() }
            }
            "plate.arrange" => Command::PlateArrange,
            "slice.start" => Command::SliceStart,
            "toast" => {
                let tone = match c.get("kind").and_then(Value::as_str).unwrap_or("info") {
                    "warn" => Tone::Warn,
                    "bad" => Tone::Bad,
                    _ => Tone::Info,
                };
                Command::Toast { text: text("text")?.chars().take(500).collect(), tone }
            }
            "ui.open" => {
                let what = text("what")?;
                if !WINDOWS.contains(&what.as_str()) {
                    return Err(format!("ui.open can open {}, not {what:?}", WINDOWS.join(", ")));
                }
                Command::UiOpen(what)
            }
            other => return Err(format!("{other:?} isn't a command plugins can run")),
        });
    }
    Ok(out)
}

/// Sets one field of a process (`FdmProcess` or `ResinProcess`) by its saved name. The new value
/// must have the field's type: a wrong one leaves the process as it was.
pub fn set_field<T: serde::Serialize + serde::de::DeserializeOwned>(process: &T, key: &str, value: &Value) -> Result<T, String> {
    let mut v = serde_json::to_value(process).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().ok_or("the settings can't be read")?;
    let Some(old) = obj.get(key) else { return Err(format!("there is no print setting {key:?}")) };
    let same_kind = std::mem::discriminant(old) == std::mem::discriminant(value) || (old.is_null() || value.is_null());
    if !same_kind {
        return Err(format!("the print setting {key:?} takes a value like {old}, not {value}"));
    }
    obj.insert(key.to_owned(), value.clone());
    let back: T = serde_json::from_value(v).map_err(|e| format!("the print setting {key:?} can't be {value}: {e}"))?;
    // A value the setting can't hold (a fraction for a whole number) is refused, not rounded.
    let check = serde_json::to_value(&back).map_err(|e| e.to_string())?;
    if check.get(key) != Some(value) && !(value.is_number() && check.get(key).and_then(Value::as_f64).zip(value.as_f64()).is_some_and(|(a, b)| (a - b).abs() < 1e-4)) {
        return Err(format!("the print setting {key:?} can't be {value}"));
    }
    Ok(back)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn allow(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn commands_must_be_allowed_and_well_formed() {
        let ok = parse(&json!([{"command": "toast", "text": "Hi", "kind": "warn"}, {"command": "slice.start"}]), &allow(&["toast", "slice.start"])).unwrap();
        assert_eq!(ok.len(), 2);
        assert!(matches!(&ok[0], Command::Toast { tone: Tone::Warn, .. }));
        let e = parse(&json!([{"command": "toast", "text": "Hi"}, {"command": "slice.start"}]), &allow(&["toast"])).unwrap_err();
        assert!(e.contains("slice.start"), "{e}");
        assert!(parse(&json!([{"command": "ui.open", "what": "update"}]), &allow(&["ui.open"])).is_err());
        assert!(parse(&json!([{"command": "setting.set", "key": "plugins", "value": {}}]), &allow(&["setting.set"])).is_err());
        assert!(parse(&json!([{"command": "toast"}]), &allow(&["toast"])).is_err());
        let many: Vec<Value> = (0..65).map(|_| json!({"command": "slice.start"})).collect();
        assert!(parse(&Value::Array(many), &allow(&["slice.start"])).is_err());
    }

    #[test]
    fn model_data_and_turns_are_checked() {
        let a = allow(&["object.data.set", "object.rotate"]);
        let ok = parse(&json!([{"command": "object.data.set", "id": 7, "data": {"fins": [1, 2]}}, {"command": "object.data.set", "id": 7, "data": null}, {"command": "object.rotate", "id": 7, "quat": [0, 0, 2, 0]}]), &a).unwrap();
        assert!(matches!(&ok[0], Command::ObjectData { id: 7, data: Some(_) }));
        assert!(matches!(&ok[1], Command::ObjectData { id: 7, data: None }));
        assert!(matches!(&ok[2], Command::ObjectRotate { id: 7, quat } if (quat.z - 1.0).abs() < 1e-6));
        assert!(parse(&json!([{"command": "object.rotate", "id": 7, "quat": [0, 0, 0, 0]}]), &a).is_err());
        assert!(parse(&json!([{"command": "object.data.set", "data": 1}]), &a).is_err());
        let big = "x".repeat(MAX_OBJECT_DATA + 1);
        assert!(parse(&json!([{"command": "object.data.set", "id": 1, "data": big}]), &a).unwrap_err().contains("MiB"));
    }

    #[test]
    fn a_model_is_checked_before_it_is_added() {
        let tri = json!({"vertices": [[0, 0, 0], [10, 0, 0], [0, 10, 0], [0, 0, 10]], "triangles": [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]]});
        let m = mesh_from_json(&tri).unwrap();
        assert_eq!((m.v.len(), m.t.len()), (4, 4));
        assert!(mesh_from_json(&json!({"vertices": [[0, 0, 0]], "triangles": [[0, 0, 5]]})).unwrap_err().contains("exist"));
        assert!(mesh_from_json(&json!({"vertices": [[0, 0, "x"]], "triangles": [[0, 0, 0]]})).is_err());
        assert!(mesh_from_json(&json!({"vertices": [], "triangles": []})).is_err());
    }

    #[test]
    fn settings_are_set_by_name_and_type() {
        let p = crate::profiles::FdmProcess::default();
        let q = set_field(&p, "layer_height", &json!(0.12)).unwrap();
        assert!((q.layer_height - 0.12).abs() < 1e-6);
        assert!(set_field(&p, "layer_height", &json!("thin")).is_err());
        assert!(set_field(&p, "no_such_setting", &json!(1)).is_err());
        assert!(set_field(&p, "walls", &json!(2.5)).is_err(), "a whole number can't take a fraction");
        assert!(set_field(&p, "walls", &json!(3)).is_ok());
    }
}
