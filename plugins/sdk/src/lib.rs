//! What a HybridSlicer plugin needs (see `docs/plugins.md`): the exports the host calls
//! (`hs_abi_version`, `hs_manifest`, `hs_alloc`, `hs_run`), the manifest in its `hs_manifest`
//! section, and easy access to the values the print gives the plugin.
//!
//! A G-code plugin is one function and one macro:
//!
//! ```ignore
//! use hybridslicer_plugin::{gcode_plugin, GcodeLayer, Params};
//!
//! gcode_plugin!(manifest = "../manifest.json", run = run);
//!
//! fn run(layer: &GcodeLayer, gcode: &str, p: &Params) -> Result<String, String> {
//!     Ok(gcode.to_owned())
//! }
//! ```
//!
//! Build it with `cargo build --release --target wasm32-unknown-unknown`. The plugin may use
//! `std`, but nothing that reaches for files, the clock or the network: HybridSlicer gives a
//! plugin none of them, and a module that imports them is refused.

pub use serde_json::{self, json, Map, Value};

/// The values the print gave the plugin, checked against its manifest, and `_context`: what
/// the host is asking for.
pub struct Params(Map<String, Value>);

impl Params {
    pub fn from_json(bytes: &[u8]) -> Result<Params, String> {
        match serde_json::from_slice(bytes) {
            Ok(Value::Object(m)) => Ok(Params(m)),
            _ => Err("the values aren't a JSON object".into()),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    pub fn number(&self, name: &str) -> Result<f64, String> {
        self.0.get(name).and_then(Value::as_f64).ok_or_else(|| format!("no number {name}"))
    }

    pub fn int(&self, name: &str) -> Result<i64, String> {
        self.number(name).map(|v| v.round() as i64)
    }

    pub fn flag(&self, name: &str) -> Result<bool, String> {
        self.0.get(name).and_then(Value::as_bool).ok_or_else(|| format!("no yes/no value {name}"))
    }

    /// A `choice`, `string` or `color` value.
    pub fn text(&self, name: &str) -> Result<&str, String> {
        self.0.get(name).and_then(Value::as_str).ok_or_else(|| format!("no text {name}"))
    }

    pub fn choice(&self, name: &str) -> Result<&str, String> {
        self.text(name)
    }

    /// What the host is asking for (`kind`, `mode`, `block`, `layer`, ...).
    pub fn context(&self) -> &Value {
        self.0.get("_context").unwrap_or(&Value::Null)
    }
}

/// Which part of the file a G-code plugin was handed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// Everything before the first layer: the header and the start G-code.
    Start,
    /// One layer.
    Layer,
    /// The end G-code.
    End,
    /// The whole file (a plugin in `whole` mode).
    Whole,
}

/// The layer a G-code plugin was handed, in millimetres.
#[derive(Clone, Copy, Debug)]
pub struct GcodeLayer {
    pub block: Block,
    /// From 0; 0 for the start, end and whole blocks.
    pub index: usize,
    /// How many layers the print has.
    pub count: usize,
    /// The height of the top of this layer.
    pub z: f64,
    pub height: f64,
    /// The `z` of the layer below; 0 for the first layer.
    pub prev_z: f64,
}

impl GcodeLayer {
    pub fn from_context(c: &Value) -> GcodeLayer {
        let block = match c.get("block").and_then(Value::as_str) {
            Some("start") => Block::Start,
            Some("end") => Block::End,
            Some("whole") => Block::Whole,
            _ => Block::Layer,
        };
        let l = c.get("layer").unwrap_or(&Value::Null);
        let n = |k: &str| l.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        GcodeLayer { block, index: n("index") as usize, count: n("count") as usize, z: n("z"), height: n("height"), prev_z: n("prev_z") }
    }

    /// Whether this is the first layer whose top is at or above `height`.
    pub fn first_at_or_above(&self, height: f64) -> bool {
        self.block == Block::Layer && self.z >= height - 1e-6 && self.prev_z < height - 1e-6
    }
}

/// A model as triangles: points in mm and, per triangle, the numbers of its three points,
/// counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// Reads the host's `HSM1` form.
    pub fn from_bytes(b: &[u8]) -> Result<Mesh, String> {
        if b.len() < 12 || &b[0..4] != b"HSM1" {
            return Err("not an HSM1 model".into());
        }
        let word = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let (nv, nt) = (word(4) as usize, word(8) as usize);
        if b.len() != 12 + nv * 12 + nt * 12 {
            return Err("the model's size doesn't match its counts".into());
        }
        let f = |at: usize| f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let vertices = (0..nv).map(|k| [f(12 + k * 12), f(16 + k * 12), f(20 + k * 12)]).collect();
        let base = 12 + nv * 12;
        let triangles = (0..nt).map(|k| [word(base + k * 12), word(base + k * 12 + 4), word(base + k * 12 + 8)]).collect();
        Ok(Mesh { vertices, triangles })
    }

    /// The host's `HSM1` form.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + (self.vertices.len() + self.triangles.len()) * 12);
        out.extend_from_slice(b"HSM1");
        out.extend_from_slice(&(self.vertices.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.triangles.len() as u32).to_le_bytes());
        for v in &self.vertices {
            for c in v {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        for t in &self.triangles {
            for i in t {
                out.extend_from_slice(&i.to_le_bytes());
            }
        }
        out
    }
}

/// The input of a resin file format's `file` phase: the header (with `layer_sizes`, the size of
/// each layer as the `layer` phase encoded it) and one blob, the thumbnail's RGB pixels (empty
/// without one).
pub struct ExportFile<'a> {
    pub header: Value,
    pub blobs: Vec<&'a [u8]>,
}

impl<'a> ExportFile<'a> {
    pub fn from_bytes(b: &'a [u8]) -> Result<ExportFile<'a>, String> {
        if b.len() < 8 || &b[0..4] != b"HSF1" {
            return Err("not an HSF1 file input".into());
        }
        let word = |at: usize| -> Result<usize, String> { b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize).ok_or_else(|| "the input ends early".to_string()) };
        let n = word(4)?;
        let header = serde_json::from_slice(b.get(8..8 + n).ok_or("the input ends early")?).map_err(|e| e.to_string())?;
        let mut at = 8 + n;
        let count = word(at)?;
        at += 4;
        let mut blobs = Vec::with_capacity(count);
        for _ in 0..count {
            let len = word(at)?;
            blobs.push(b.get(at + 4..at + 4 + len).ok_or("the input ends early")?);
            at += 4 + len;
        }
        Ok(ExportFile { header, blobs })
    }
}

/// The answer of a resin file format's `file` phase: the file as parts, each either bytes of
/// the plugin's own or an encoded layer, which the host puts in.
#[derive(Default)]
pub struct Recipe {
    parts: u32,
    out: Vec<u8>,
}

impl Recipe {
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        if !b.is_empty() {
            self.parts += 1;
            self.out.push(0);
            self.out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            self.out.extend_from_slice(b);
        }
        self
    }

    /// The layer with this number (from 0), as the `layer` phase encoded it.
    pub fn layer(&mut self, index: usize) -> &mut Self {
        self.parts += 1;
        self.out.push(1);
        self.out.extend_from_slice(&(index as u32).to_le_bytes());
        self
    }

    pub fn finish(&self) -> Vec<u8> {
        let mut b = b"HSR1".to_vec();
        b.extend_from_slice(&self.parts.to_le_bytes());
        b.extend_from_slice(&self.out);
        b
    }
}

/// The plumbing the macros expand to. Not for plugins to call.
#[doc(hidden)]
pub mod rt {
    /// A block the host writes into. Never freed: each call gets a fresh instance.
    pub fn alloc(size: i32) -> i32 {
        let mut v: Vec<u8> = Vec::with_capacity(size.max(1) as usize);
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p as usize as i32
    }

    /// # Safety
    /// `ptr` and `len` must be a block the host wrote, as `hs_run` hands them over.
    pub unsafe fn bytes<'a>(ptr: i32, len: i32) -> &'a [u8] {
        if len <= 0 {
            return &[];
        }
        std::slice::from_raw_parts(ptr as usize as *const u8, len as usize)
    }

    /// `(len << 32) | ptr` of an answer, which stays in memory for the host to read.
    pub fn answer(bytes: Vec<u8>) -> i64 {
        let b = bytes.into_boxed_slice();
        let (ptr, len) = (b.as_ptr() as usize as i64, b.len() as i64);
        std::mem::forget(b);
        (len << 32) | ptr
    }

    pub fn answer_static(bytes: &'static [u8]) -> i64 {
        ((bytes.len() as i64) << 32) | bytes.as_ptr() as usize as i64
    }

    /// Error codes the host shows as "it stopped with error code ...".
    pub const BAD_VALUES: i64 = -1;
    pub const NOT_TEXT: i64 = -2;
    pub const FAILED: i64 = -3;

    pub fn run_event(event: i32, event_len: i32, handle: fn(&serde_json::Value) -> Result<serde_json::Value, String>) -> i64 {
        let Ok(e) = serde_json::from_slice::<serde_json::Value>(unsafe { bytes(event, event_len) }) else { return BAD_VALUES };
        match handle(&e).and_then(|a| serde_json::to_vec(&a).map_err(|e| e.to_string())) {
            Ok(out) => answer(out),
            Err(_) => FAILED,
        }
    }

    pub fn run_json(input: i32, input_len: i32, params: i32, params_len: i32, run: fn(serde_json::Value, &super::Params) -> Result<serde_json::Value, String>) -> i64 {
        let p = match super::Params::from_json(unsafe { bytes(params, params_len) }) {
            Ok(p) => p,
            Err(_) => return BAD_VALUES,
        };
        let Ok(doc) = serde_json::from_slice::<serde_json::Value>(unsafe { bytes(input, input_len) }) else { return NOT_TEXT };
        match run(doc, &p).and_then(|a| serde_json::to_vec(&a).map_err(|e| e.to_string())) {
            Ok(out) => answer(out),
            Err(_) => FAILED,
        }
    }

    pub fn run_generator(params: i32, params_len: i32, run: fn(&super::Params) -> Result<super::Mesh, String>) -> i64 {
        let p = match super::Params::from_json(unsafe { bytes(params, params_len) }) {
            Ok(p) => p,
            Err(_) => return BAD_VALUES,
        };
        match run(&p) {
            Ok(m) => answer(m.to_bytes()),
            Err(_) => FAILED,
        }
    }

    pub fn run_mesh_tool(input: i32, input_len: i32, params: i32, params_len: i32, run: fn(super::Mesh, &super::Params) -> Result<super::Mesh, String>) -> i64 {
        let p = match super::Params::from_json(unsafe { bytes(params, params_len) }) {
            Ok(p) => p,
            Err(_) => return BAD_VALUES,
        };
        let Ok(m) = super::Mesh::from_bytes(unsafe { bytes(input, input_len) }) else { return NOT_TEXT };
        match run(m, &p) {
            Ok(m) => answer(m.to_bytes()),
            Err(_) => FAILED,
        }
    }

    pub fn run_bytes(input: i32, input_len: i32, params: i32, params_len: i32, run: fn(&[u8], &super::Params) -> Result<Vec<u8>, String>) -> i64 {
        let p = match super::Params::from_json(unsafe { bytes(params, params_len) }) {
            Ok(p) => p,
            Err(_) => return BAD_VALUES,
        };
        match run(unsafe { bytes(input, input_len) }, &p) {
            Ok(out) => answer(out),
            Err(_) => FAILED,
        }
    }

    pub fn run_gcode(input: i32, input_len: i32, params: i32, params_len: i32, run: fn(&super::GcodeLayer, &str, &super::Params) -> Result<String, String>) -> i64 {
        let p = match super::Params::from_json(unsafe { bytes(params, params_len) }) {
            Ok(p) => p,
            Err(_) => return BAD_VALUES,
        };
        let Ok(text) = std::str::from_utf8(unsafe { bytes(input, input_len) }) else { return NOT_TEXT };
        let layer = super::GcodeLayer::from_context(p.context());
        match run(&layer, text, &p) {
            Ok(out) => answer(out.into_bytes()),
            Err(_) => FAILED,
        }
    }
}

/// Answers the window's events with `event`: it gets the event JSON and returns the answer JSON
/// (see "Events" in docs/plugins.md). Use it beside `gcode_plugin!` for a plugin with a card,
/// menu items or buttons; a plugin of kind `ui` uses `ui_plugin!` instead.
#[macro_export]
macro_rules! event_handler {
    ($event:path) => {
        #[no_mangle]
        pub extern "C" fn hs_event(event: i32, event_len: i32) -> i64 {
            $crate::rt::run_event(event, event_len, $event)
        }
    };
}

/// Makes a plugin of kind `ui`, which only adds cards, menu items or toolbar buttons.
#[macro_export]
macro_rules! ui_plugin {
    (manifest = $path:literal, event = $event:path) => {
        $crate::plugin_exports!($path);
        $crate::event_handler!($event);
    };
}

/// Makes a plugin whose input and answer are JSON: kinds `fdm-layers` and `resin-layers`.
/// `run` gets the input (one layer) and the values, and returns the answer.
#[macro_export]
macro_rules! json_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_exports!($path);

        #[no_mangle]
        pub extern "C" fn hs_run(input: i32, input_len: i32, params: i32, params_len: i32) -> i64 {
            $crate::rt::run_json(input, input_len, params, params_len, $run)
        }
    };
}

/// Makes a plugin of kind `generator`: `run` gets the values and returns the model.
#[macro_export]
macro_rules! generator_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_exports!($path);

        #[no_mangle]
        pub extern "C" fn hs_run(_input: i32, _input_len: i32, params: i32, params_len: i32) -> i64 {
            $crate::rt::run_generator(params, params_len, $run)
        }
    };
}

/// Makes a plugin of kind `mesh-tool`: `run` gets the selected model and the values, and
/// returns the changed model.
#[macro_export]
macro_rules! mesh_tool_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_exports!($path);

        #[no_mangle]
        pub extern "C" fn hs_run(input: i32, input_len: i32, params: i32, params_len: i32) -> i64 {
            $crate::rt::run_mesh_tool(input, input_len, params, params_len, $run)
        }
    };
}

/// Makes a plugin of kind `exporter`: `run` gets the input bytes and the values (with
/// `_context`, whose `phase` is `file`, or `layer` for each layer of a resin print) and returns
/// the bytes to write.
#[macro_export]
macro_rules! exporter_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_exports!($path);

        #[no_mangle]
        pub extern "C" fn hs_run(input: i32, input_len: i32, params: i32, params_len: i32) -> i64 {
            $crate::rt::run_bytes(input, input_len, params, params_len, $run)
        }
    };
}

/// Makes a G-code plugin: `manifest` is the path of its manifest JSON (as `include_bytes!`
/// takes it, relative to the file the macro is in), `run` its function.
#[macro_export]
macro_rules! gcode_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_exports!($path);

        #[no_mangle]
        pub extern "C" fn hs_run(input: i32, input_len: i32, params: i32, params_len: i32) -> i64 {
            $crate::rt::run_gcode(input, input_len, params, params_len, $run)
        }
    };
}

/// The exports every plugin has: its manifest (as a section the host reads without running
/// anything, and as `hs_manifest`), `hs_abi_version` and `hs_alloc`.
#[macro_export]
macro_rules! plugin_exports {
    ($path:literal) => {
        #[cfg_attr(target_arch = "wasm32", link_section = "hs_manifest")]
        #[used]
        static HS_MANIFEST: [u8; include_bytes!($path).len()] = *include_bytes!($path);

        #[no_mangle]
        pub extern "C" fn hs_abi_version() -> i32 {
            1
        }

        #[no_mangle]
        pub extern "C" fn hs_manifest() -> i64 {
            $crate::rt::answer_static(&HS_MANIFEST)
        }

        #[no_mangle]
        pub extern "C" fn hs_alloc(size: i32) -> i32 {
            $crate::rt::alloc(size)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_read_from_the_context() {
        let c = json!({"block": "layer", "layer": {"index": 3, "count": 10, "z": 1.0, "height": 0.2, "prev_z": 0.8}});
        let l = GcodeLayer::from_context(&c);
        assert_eq!((l.block, l.index, l.count), (Block::Layer, 3, 10));
        assert!(l.first_at_or_above(0.9));
        assert!(l.first_at_or_above(1.0));
        assert!(!l.first_at_or_above(0.8));
        assert!(!GcodeLayer::from_context(&json!({"block": "start", "layer": null})).first_at_or_above(0.0));
    }

    #[test]
    fn models_go_both_ways() {
        let m = Mesh { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5]], triangles: vec![[0, 1, 2]] };
        assert_eq!(Mesh::from_bytes(&m.to_bytes()).unwrap(), m);
        assert!(Mesh::from_bytes(b"HSM1").is_err());
    }

    #[test]
    fn values_read_by_type() {
        let p = Params::from_json(br#"{"h": 2.5, "n": 2.6, "on": true, "cmd": "M600"}"#).unwrap();
        assert_eq!(p.number("h").unwrap(), 2.5);
        assert_eq!(p.int("n").unwrap(), 3);
        assert!(p.flag("on").unwrap());
        assert_eq!(p.choice("cmd").unwrap(), "M600");
        assert!(p.number("cmd").is_err());
    }
}
