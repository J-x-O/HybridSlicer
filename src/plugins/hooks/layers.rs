//! Layer plugins. An `fdm-layers` plugin gets each layer's planned lines as JSON before the
//! G-code is written and hands back the changed lines; a `resin-layers` plugin gets each resin
//! layer's figures and may change its exposure, lift and wait. Layers run side by side.

use super::super::manifest::Kind;
use super::super::sandbox::{Budget, Hooks};
use super::super::Step;
use crate::fdm::plan::{IslandPlan, ObjectLayer, Plan};
use crate::fdm::{ExPath, Feature};
use glam::DVec2;
use rayon::prelude::*;
use serde_json::{json, Map, Value};

/// The most points a layer may come back with, all paths together.
pub const MAX_POINTS: usize = 5_000_000;

/// A feature's name in the JSON: its label in lower case with dashes (`outer-wall`).
pub fn feature_name(f: Feature) -> String {
    f.label().to_lowercase().replace(' ', "-")
}

fn feature_of(name: &str) -> Option<Feature> {
    Feature::ALL.into_iter().filter(|f| *f != Feature::Travel).find(|f| feature_name(*f) == name)
}

fn path_json(p: &ExPath) -> Value {
    let pts: Vec<[f64; 2]> = p.pts.iter().map(|q| [q.x, q.y]).collect();
    json!({"feature": feature_name(p.feature), "closed": p.closed, "width": p.width, "flow": p.flow_mult, "pts": pts})
}

fn paths_json(list: &[ExPath]) -> Value {
    Value::Array(list.iter().map(path_json).collect())
}

/// One object's part of a layer as the plugin sees it.
fn object_json(ol: &ObjectLayer) -> Value {
    let islands: Vec<Value> = ol
        .islands
        .iter()
        .map(|i| json!({"walls": i.walls.iter().map(|d| paths_json(d)).collect::<Vec<_>>(), "thin": paths_json(&i.thin), "fill": paths_json(&i.fill), "ironing": paths_json(&i.ironing)}))
        .collect();
    json!({"islands": islands, "support": paths_json(&ol.support)})
}

/// Reads one path back. The per-segment extras (overhang speeds, seam paint, Z contouring) only
/// fit the old points, so they are kept when the path still has as many points and is still
/// open or closed as before, and dropped otherwise.
fn read_path(v: &Value, old: Option<&ExPath>, points: &mut usize) -> Result<Option<ExPath>, String> {
    let name = v.get("feature").and_then(Value::as_str).ok_or("every path needs a \"feature\"")?;
    let feature = feature_of(name).ok_or_else(|| format!("{name:?} isn't a feature a path can have"))?;
    let closed = v.get("closed").and_then(Value::as_bool).unwrap_or(false);
    let width = v.get("width").and_then(Value::as_f64).ok_or("every path needs a \"width\"")?;
    if !(0.01..=10.0).contains(&width) {
        return Err(format!("a line width of {width} mm can't be printed"));
    }
    let flow = v.get("flow").and_then(Value::as_f64).unwrap_or(1.0);
    if !(0.0..=10.0).contains(&flow) {
        return Err(format!("a flow of {flow} is outside 0 to 10"));
    }
    let list = v.get("pts").and_then(Value::as_array).ok_or("every path needs \"pts\"")?;
    *points += list.len();
    if *points > MAX_POINTS {
        return Err(format!("a layer may have at most {MAX_POINTS} points"));
    }
    let mut pts = Vec::with_capacity(list.len());
    for p in list {
        let x = p.get(0).and_then(Value::as_f64);
        let y = p.get(1).and_then(Value::as_f64);
        match (x, y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() && x.abs() < 1e5 && y.abs() < 1e5 => pts.push(DVec2::new(x, y)),
            _ => return Err("every point must be two numbers within 100 m".into()),
        }
    }
    // A path too short to print is left out.
    if pts.len() < if closed { 3 } else { 2 } {
        return Ok(None);
    }
    let mut out = if closed { ExPath::closed(pts, width, feature) } else { ExPath::open(pts, width, feature) };
    out.flow_mult = flow;
    if let Some(o) = old.filter(|o| o.pts.len() == out.pts.len() && o.closed == out.closed) {
        out.overhang = o.overhang.clone();
        out.tier = o.tier.clone();
        out.curl = o.curl.clone();
        out.flow_var = o.flow_var.clone();
        out.seam = o.seam.clone();
        out.dz = o.dz.clone();
    }
    Ok(Some(out))
}

fn read_paths(v: Option<&Value>, old: &[ExPath], points: &mut usize) -> Result<Vec<ExPath>, String> {
    let Some(v) = v else { return Ok(old.to_vec()) };
    let list = v.as_array().ok_or("a list of paths must be a list")?;
    // Extras are matched by place, so only when no path was added or taken away.
    let same = list.len() == old.len();
    let mut out = Vec::with_capacity(list.len());
    for (k, p) in list.iter().enumerate() {
        if let Some(p) = read_path(p, if same { old.get(k) } else { None }, points)? {
            out.push(p);
        }
    }
    Ok(out)
}

/// Reads an object's layer back into `ol`. Islands keep their place: their count must not
/// change, but every list of paths inside may.
fn read_object(v: &Value, ol: &ObjectLayer) -> Result<(Vec<IslandParts>, Vec<ExPath>), String> {
    let mut points = 0;
    let islands = v.get("islands").and_then(Value::as_array).ok_or("every object needs its \"islands\"")?;
    if islands.len() != ol.islands.len() {
        return Err(format!("an object had {} islands and came back with {}; change the paths inside them instead", ol.islands.len(), islands.len()));
    }
    let mut out = Vec::with_capacity(islands.len());
    for (iv, old) in islands.iter().zip(&ol.islands) {
        let walls = match iv.get("walls") {
            None => old.walls.clone(),
            Some(w) => {
                let w = w.as_array().ok_or("\"walls\" must be a list of lists of paths")?;
                let mut depths = Vec::with_capacity(w.len());
                for (d, list) in w.iter().enumerate() {
                    depths.push(read_paths(Some(list), old.walls.get(d).map(Vec::as_slice).unwrap_or(&[]), &mut points)?);
                }
                depths
            }
        };
        let thin = read_paths(iv.get("thin"), &old.thin, &mut points)?;
        let fill = read_paths(iv.get("fill"), &old.fill, &mut points)?;
        let ironing = read_paths(iv.get("ironing"), &old.ironing, &mut points)?;
        out.push(IslandParts { walls, thin, fill, ironing });
    }
    let support = read_paths(v.get("support"), &ol.support, &mut points)?;
    Ok((out, support))
}

struct IslandParts {
    walls: Vec<Vec<ExPath>>,
    thin: Vec<ExPath>,
    fill: Vec<ExPath>,
    ironing: Vec<ExPath>,
}

impl IslandParts {
    fn put(self, i: &mut IslandPlan) {
        i.walls = self.walls;
        i.thin = self.thin;
        i.fill = self.fill;
        i.ironing = self.ironing;
    }
}

/// Runs every `fdm-layers` plugin among `steps` over the plan's layers. Raft, skirt and brim
/// are not given to plugins.
pub fn apply_fdm(plan: &mut Plan, steps: &[Step], hooks: &Hooks) -> Result<(), String> {
    let steps: Vec<&Step> = steps.iter().filter(|s| s.plugin.manifest.kind == Kind::FdmLayers).collect();
    if steps.is_empty() {
        return Ok(());
    }
    let count = plan.layers.len();
    let objects = plan.objects.len();
    // Each layer goes through the plugins in turn; the answers are read in parallel and put in
    // place after, as the plan keeps layers per object.
    let answers: Result<Vec<Vec<Option<(Vec<IslandParts>, Vec<ExPath>)>>>, String> = (0..count)
        .into_par_iter()
        .map(|li| {
            let layer = &plan.layers[li];
            let prev_z = if li == 0 { 0.0 } else { plan.layers[li - 1].z };
            let present: Vec<usize> = (0..objects).filter(|&o| plan.objects[o].get(li).is_some()).collect();
            let mut doc = json!({
                "index": li, "count": count, "z": layer.z, "height": layer.height,
                "objects": present.iter().map(|&o| object_json(&plan.objects[o][li])).collect::<Vec<_>>(),
            });
            let context = json!({"kind": "fdm-layers", "layer": {"index": li, "count": count, "z": layer.z, "height": layer.height, "prev_z": prev_z}});
            for step in &steps {
                let input = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
                let out = step.plugin.run(&input, &step.params, context.clone(), Budget::light(input.len()), hooks)?;
                let name = &step.plugin.manifest.name;
                doc = serde_json::from_slice(&out).map_err(|e| format!("The plugin {name} answered layer {} with something that isn't JSON: {e}.", li + 1))?;
            }
            let name = steps.iter().map(|s| s.plugin.manifest.name.as_str()).collect::<Vec<_>>().join(", ");
            let list = doc.get("objects").and_then(Value::as_array).ok_or_else(|| format!("The plugin {name} answered layer {} without its \"objects\".", li + 1))?;
            if list.len() != present.len() {
                return Err(format!("The plugin {name} answered layer {} with {} objects instead of {}.", li + 1, list.len(), present.len()));
            }
            let mut row: Vec<Option<_>> = (0..objects).map(|_| None).collect();
            for (v, &o) in list.iter().zip(&present) {
                row[o] = Some(read_object(v, &plan.objects[o][li]).map_err(|e| format!("The plugin {name} answered layer {} wrongly: {e}.", li + 1))?);
            }
            Ok(row)
        })
        .collect();
    for (li, row) in answers?.into_iter().enumerate() {
        for (o, parts) in row.into_iter().enumerate() {
            let Some((islands, support)) = parts else { continue };
            let ol = &mut plan.objects[o][li];
            for (i, p) in ol.islands.iter_mut().zip(islands) {
                p.put(i);
            }
            ol.support = support;
        }
    }
    Ok(())
}

/// A resin layer's figures for a plugin, and what it may change.
pub struct ResinLayer {
    pub index: usize,
    pub z: f32,
    pub area_mm2: f32,
    pub islands: usize,
    pub bottom: bool,
    pub exposure: f32,
    pub lift_mm: f32,
    pub lift_speed: f32,
    pub wait_s: f32,
}

/// What a resin plugin changed on one layer; `None` keeps the slicer's value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResinChange {
    pub exposure: Option<f32>,
    pub lift_mm: Option<f32>,
    pub lift_speed: Option<f32>,
    pub wait_s: Option<f32>,
}

fn number(m: &Map<String, Value>, key: &str, range: std::ops::RangeInclusive<f64>, what: &str) -> Result<Option<f32>, String> {
    match m.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_f64() {
            Some(x) if range.contains(&x) => Ok(Some(x as f32)),
            _ => Err(format!("{key} must be a number from {} to {} {what}", range.start(), range.end())),
        },
    }
}

/// Runs every `resin-layers` plugin among `steps` over the layers. Each plugin sees the values
/// the ones before it left.
pub fn apply_resin(layers: &[ResinLayer], steps: &[Step], hooks: &Hooks) -> Result<Vec<ResinChange>, String> {
    let steps: Vec<&Step> = steps.iter().filter(|s| s.plugin.manifest.kind == Kind::ResinLayers).collect();
    let count = layers.len();
    layers
        .par_iter()
        .map(|l| {
            let mut change = ResinChange::default();
            for step in &steps {
                let name = &step.plugin.manifest.name;
                let doc = json!({
                    "index": l.index, "count": count, "z": l.z, "area_mm2": l.area_mm2, "islands": l.islands, "bottom": l.bottom,
                    "exposure_s": change.exposure.unwrap_or(l.exposure), "lift_mm": change.lift_mm.unwrap_or(l.lift_mm),
                    "lift_speed": change.lift_speed.unwrap_or(l.lift_speed), "wait_s": change.wait_s.unwrap_or(l.wait_s),
                });
                let input = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
                let context = json!({"kind": "resin-layers", "layer": {"index": l.index, "count": count, "z": l.z}});
                let out = step.plugin.run(&input, &step.params, context, Budget::light(input.len()), hooks)?;
                let answer: Value = serde_json::from_slice(&out).map_err(|e| format!("The plugin {name} answered layer {} with something that isn't JSON: {e}.", l.index + 1))?;
                let m = answer.as_object().ok_or_else(|| format!("The plugin {name} must answer layer {} with a JSON object.", l.index + 1))?;
                let bad = |e: String| format!("The plugin {name} answered layer {} wrongly: {e}.", l.index + 1);
                change.exposure = number(m, "exposure_s", 0.0..=600.0, "seconds").map_err(bad)?.or(change.exposure);
                change.lift_mm = number(m, "lift_mm", 0.0..=100.0, "mm").map_err(bad)?.or(change.lift_mm);
                change.lift_speed = number(m, "lift_speed", 1.0..=2000.0, "mm/min").map_err(bad)?.or(change.lift_speed);
                change.wait_s = number(m, "wait_s", 0.0..=600.0, "seconds").map_err(bad)?.or(change.wait_s);
            }
            // A value handed back as it was is no change.
            let keep = |v: Option<f32>, was: f32| v.filter(|x| (x - was).abs() > 1e-6);
            Ok(ResinChange { exposure: keep(change.exposure, l.exposure), lift_mm: keep(change.lift_mm, l.lift_mm), lift_speed: keep(change.lift_speed, l.lift_speed), wait_s: keep(change.wait_s, l.wait_s) })
        })
        .collect()
}
