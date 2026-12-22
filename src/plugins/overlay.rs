//! What a plugin may draw on the plate: an `overlay` of lines, points, labels, arrows and small
//! meshes, and a `highlight` of faces of models. An answer to an event carries them, read and
//! checked here; the plate view draws them (`app/view.rs`) until the plugin answers with new ones
//! or `null`. A plugin never draws anything itself.
//!
//! Everything is in plate coordinates, in mm. Colours are `#rrggbb` or `#rrggbbaa`.

use glam::Vec3;
use serde_json::Value;

/// The most of each a plugin's overlay may hold.
pub const MAX_LINE_POINTS: usize = 200_000;
pub const MAX_POINTS: usize = 10_000;
pub const MAX_LABELS: usize = 200;
pub const MAX_LABEL: usize = 200;
pub const MAX_TRIANGLES: usize = 100_000;
/// The most faces one answer's highlight may name, over all models.
pub const MAX_FACES: usize = 2_000_000;

/// How a highlighted face or a mark looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something will go wrong here: red.
    Bad,
    /// Worth a look: amber.
    Warn,
    /// Just showing: the accent colour.
    Info,
}

impl Tone {
    fn parse(v: Option<&Value>) -> Result<Tone, String> {
        match v.and_then(Value::as_str).unwrap_or("info") {
            "bad" => Ok(Tone::Bad),
            "warn" => Ok(Tone::Warn),
            "info" => Ok(Tone::Info),
            other => Err(format!("a tone is \"bad\", \"warn\" or \"info\", not {other:?}")),
        }
    }

    pub fn rgba(self) -> [u8; 4] {
        match self {
            Tone::Bad => [232, 72, 64, 200],
            Tone::Warn => [240, 170, 40, 200],
            Tone::Info => [80, 160, 240, 200],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Overlay {
    /// Lines through their points, each with a colour; `closed` joins the last to the first.
    pub lines: Vec<(Vec<Vec3>, [u8; 4], bool)>,
    /// Dots of a size in screen pixels.
    pub points: Vec<(Vec3, [u8; 4], f32)>,
    pub labels: Vec<(Vec3, String)>,
    pub arrows: Vec<(Vec3, Vec3, [u8; 4])>,
    pub meshes: Vec<(crate::mesh::Mesh, [u8; 4])>,
}

/// Faces of one model to show in a tone.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub object: u64,
    pub faces: Vec<u32>,
    pub tone: Tone,
}

/// A `#rrggbb` or `#rrggbbaa` colour; `default` when there is none.
pub fn colour(v: Option<&Value>, default: [u8; 4]) -> Result<[u8; 4], String> {
    let Some(v) = v else { return Ok(default) };
    let s = v.as_str().ok_or("a colour is a text like \"#ff8800\"")?;
    let hex = s.strip_prefix('#').filter(|h| (h.len() == 6 || h.len() == 8) && h.chars().all(|c| c.is_ascii_hexdigit())).ok_or_else(|| format!("{s:?} isn't a colour like \"#ff8800\""))?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    Ok([byte(0), byte(2), byte(4), if hex.len() == 8 { byte(6) } else { 255 }])
}

/// A point `[x, y, z]` within 100 m.
pub fn point(v: Option<&Value>) -> Result<Vec3, String> {
    let c: Vec<f32> = v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).map(|x| x as f32).collect()).unwrap_or_default();
    if c.len() != 3 || c.iter().any(|x| !x.is_finite() || x.abs() > 1e5) {
        return Err("a point is [x, y, z], each within 100 m".into());
    }
    Ok(Vec3::new(c[0], c[1], c[2]))
}

fn list<'a>(v: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(format!("\"{key}\" must be a list")),
    }
}

/// Reads an overlay. Anything wrong refuses all of it, so a plugin finds its mistake.
pub fn parse(v: &Value) -> Result<Overlay, String> {
    if !v.is_object() {
        return Err("\"overlay\" must be an object or null".into());
    }
    let white = [255, 255, 255, 255];
    let mut out = Overlay::default();
    let mut line_points = 0;
    for l in list(v, "lines")? {
        let pts = l.get("points").and_then(Value::as_array).ok_or("each line needs \"points\"")?;
        line_points += pts.len();
        if line_points > MAX_LINE_POINTS {
            return Err(format!("an overlay's lines may have at most {MAX_LINE_POINTS} points"));
        }
        let pts: Vec<Vec3> = pts.iter().map(|p| point(Some(p))).collect::<Result<_, _>>()?;
        if pts.len() < 2 {
            return Err("a line needs at least two points".into());
        }
        out.lines.push((pts, colour(l.get("color"), white)?, l.get("closed").and_then(Value::as_bool).unwrap_or(false)));
    }
    let points = list(v, "points")?;
    if points.len() > MAX_POINTS {
        return Err(format!("an overlay may have at most {MAX_POINTS} points"));
    }
    for p in points {
        let size = p.get("size").and_then(Value::as_f64).unwrap_or(5.0).clamp(1.0, 30.0) as f32;
        out.points.push((point(p.get("at"))?, colour(p.get("color"), white)?, size));
    }
    let labels = list(v, "labels")?;
    if labels.len() > MAX_LABELS {
        return Err(format!("an overlay may have at most {MAX_LABELS} labels"));
    }
    for l in labels {
        let text: String = l.get("text").and_then(Value::as_str).ok_or("each label needs \"text\"")?.chars().take(MAX_LABEL).map(|c| if c.is_control() { ' ' } else { c }).collect();
        out.labels.push((point(l.get("at"))?, text));
    }
    let arrows = list(v, "arrows")?;
    if arrows.len() > MAX_POINTS {
        return Err(format!("an overlay may have at most {MAX_POINTS} arrows"));
    }
    for a in arrows {
        out.arrows.push((point(a.get("from"))?, point(a.get("to"))?, colour(a.get("color"), white)?));
    }
    let mut triangles = 0;
    for m in list(v, "meshes")? {
        let mesh = super::commands::mesh_from_json(m).map_err(|e| format!("an overlay mesh: {e}"))?;
        triangles += mesh.t.len();
        if triangles > MAX_TRIANGLES {
            return Err(format!("an overlay's meshes may have at most {MAX_TRIANGLES} triangles"));
        }
        out.meshes.push((mesh, colour(m.get("color"), [200, 200, 200, 255])?));
    }
    Ok(out)
}

/// Reads a highlight: a list of `{"object", "faces", "tone"}`. Faces are checked against the
/// models when it is drawn.
pub fn parse_highlight(v: &Value) -> Result<Vec<Highlight>, String> {
    let list = v.as_array().ok_or("\"highlight\" must be a list or null")?;
    let mut count = 0;
    list.iter()
        .map(|h| {
            let object = h.get("object").and_then(Value::as_u64).ok_or("each highlight needs the model's \"object\" id")?;
            Ok(Highlight { object, faces: faces(h.get("faces"), &mut count, "highlight")?, tone: Tone::parse(h.get("tone"))? })
        })
        .collect()
}

/// `marks` in a support plugin's answer: faces of the model it was handed, each list with a
/// tone, like a highlight that needs no model id.
pub fn parse_marks(v: &Value) -> Result<Vec<(Vec<u32>, Tone)>, String> {
    let list = v.as_array().ok_or("\"marks\" must be a list")?;
    let mut count = 0;
    list.iter().map(|m| Ok((faces(m.get("faces"), &mut count, "mark")?, Tone::parse(m.get("tone"))?))).collect()
}

/// The face numbers of a highlight or mark, counting them against `MAX_FACES` for the answer.
fn faces(v: Option<&Value>, count: &mut usize, what: &str) -> Result<Vec<u32>, String> {
    let faces = v.and_then(Value::as_array).ok_or_else(|| format!("each {what} needs \"faces\""))?;
    *count += faces.len();
    if *count > MAX_FACES {
        return Err(format!("an answer may name at most {MAX_FACES} faces"));
    }
    faces.iter().map(|f| f.as_u64().and_then(|f| u32::try_from(f).ok())).collect::<Option<Vec<u32>>>().ok_or_else(|| "faces are numbers of a model's triangles".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn overlays_are_read_and_checked() {
        let o = parse(&json!({
            "lines": [{"points": [[0, 0, 0], [10, 0, 0], [10, 10, 0]], "color": "#ff000080", "closed": true}],
            "points": [{"at": [1, 2, 3], "size": 99}],
            "labels": [{"at": [1, 2, 3], "text": "Fin 1\n"}],
            "arrows": [{"from": [0, 0, 0], "to": [0, 0, 5], "color": "#00ff00"}],
            "meshes": [{"vertices": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "triangles": [[0, 1, 2]], "color": "#123456"}]
        }))
        .unwrap();
        assert_eq!(o.lines[0].1, [255, 0, 0, 128]);
        assert!(o.lines[0].2);
        assert_eq!(o.points[0].2, 30.0);
        assert_eq!(o.labels[0].1, "Fin 1 ");
        assert_eq!(o.arrows[0].2, [0, 255, 0, 255]);
        assert_eq!((o.meshes[0].0.t.len(), o.meshes[0].1), (1, [0x12, 0x34, 0x56, 255]));
        let none = parse(&json!({})).unwrap();
        assert!(none.lines.is_empty() && none.points.is_empty() && none.labels.is_empty() && none.arrows.is_empty() && none.meshes.is_empty());

        for bad in [
            json!([]),
            json!({"lines": [{"points": [[0, 0, 0]]}]}),
            json!({"lines": [{"points": [[0, 0, 0], [1, 1, 1e9]]}]}),
            json!({"points": [{"at": [0, 0, 0], "color": "red"}]}),
            json!({"labels": [{"at": [0, 0, 0]}]}),
            json!({"meshes": [{"vertices": [], "triangles": []}]}),
            json!({"points": "many"}),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
        let many: Vec<Value> = (0..=MAX_LABELS).map(|_| json!({"at": [0, 0, 0], "text": "x"})).collect();
        assert!(parse(&json!({ "labels": many })).unwrap_err().contains("labels"));
    }

    #[test]
    fn highlights_name_models_faces_and_a_tone() {
        let h = parse_highlight(&json!([{"object": 3, "faces": [0, 5], "tone": "bad"}, {"object": 4, "faces": []}])).unwrap();
        assert_eq!(h[0], Highlight { object: 3, faces: vec![0, 5], tone: Tone::Bad });
        assert_eq!(h[1].tone, Tone::Info);
        assert!(parse_highlight(&json!([{"object": 3, "faces": [-1]}])).is_err());
        assert!(parse_highlight(&json!([{"object": 3, "faces": [1], "tone": "pink"}])).is_err());
        assert!(parse_highlight(&json!({"object": 3})).is_err());
        let m = parse_marks(&json!([{"faces": [2], "tone": "warn"}])).unwrap();
        assert_eq!(m, vec![(vec![2], Tone::Warn)]);
        assert!(parse_marks(&json!([{"tone": "warn"}])).unwrap_err().contains("faces"));
    }
}
