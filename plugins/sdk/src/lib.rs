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

/// How a piece of a support plugin's answer prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Like the model, with walls and infill, and joined to it where they touch.
    Part = 0,
    /// As support: the support pattern, with the support filament.
    Support = 1,
    /// As the dense support right under the model.
    Interface = 2,
}

/// What a support plugin is told about the print besides the model: the header of its `HSS1`
/// input. `levels` are the tops of the print's layers in mm.
pub struct SupportJob(pub Value);

impl SupportJob {
    pub fn levels(&self) -> Vec<f64> {
        self.0.get("levels").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
    }

    /// A number in the header: `layer_height`, `first_layer_height`, `nozzle`, `line_width`,
    /// `xy_gap`.
    pub fn number(&self, name: &str) -> f64 {
        self.0.get(name).and_then(Value::as_f64).unwrap_or(0.0)
    }
}

/// What a support plugin answers for one model: pieces in plate coordinates, each with its
/// role, warnings for the person, lines saying what was built (`report`, on the Support tab)
/// and faces of the model to paint on the plate (`marks`, each with a tone: "bad", "warn" or
/// "info").
#[derive(Default)]
pub struct Supports {
    pub pieces: Vec<(Mesh, Role)>,
    pub warnings: Vec<String>,
    pub report: Vec<String>,
    pub marks: Vec<(Vec<u32>, String)>,
}

impl Supports {
    pub fn add(&mut self, mesh: Mesh, role: Role) -> &mut Self {
        self.pieces.push((mesh, role));
        self
    }

    /// A line for the report on the Support tab.
    pub fn tell(&mut self, line: &str) -> &mut Self {
        self.report.push(line.to_string());
        self
    }

    /// Paints faces of the model it was handed: "bad" red, "warn" amber, "info" blue.
    pub fn mark(&mut self, faces: Vec<u32>, tone: &str) -> &mut Self {
        self.marks.push((faces, tone.to_string()));
        self
    }

    /// The host's `HSO1` form.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut whole = Mesh::default();
        let mut roles = Vec::new();
        for (m, role) in &self.pieces {
            let base = whole.vertices.len() as u32;
            whole.vertices.extend_from_slice(&m.vertices);
            whole.triangles.extend(m.triangles.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
            roles.extend(std::iter::repeat_n(*role as u8, m.triangles.len()));
        }
        let marks: Vec<Value> = self.marks.iter().map(|(faces, tone)| json!({"faces": faces, "tone": tone})).collect();
        let head = json!({"warnings": self.warnings, "report": self.report, "marks": marks}).to_string();
        let mut out = b"HSO1".to_vec();
        out.extend_from_slice(&(head.len() as u32).to_le_bytes());
        out.extend_from_slice(head.as_bytes());
        if whole.triangles.is_empty() {
            out.extend_from_slice(&0u32.to_le_bytes());
        } else {
            out.extend_from_slice(&2u32.to_le_bytes());
            for blob in [whole.to_bytes(), roles] {
                out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
                out.extend_from_slice(&blob);
            }
        }
        out
    }
}

/// Reads a support plugin's `HSS1` input: what it is told, and the model.
pub fn read_support_input(b: &[u8]) -> Result<(SupportJob, Mesh), String> {
    let word = |at: usize| -> Result<usize, String> { b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize).ok_or_else(|| "the input ends early".to_string()) };
    if b.len() < 8 || &b[0..4] != b"HSS1" {
        return Err("not an HSS1 input".into());
    }
    let head_len = word(4)?;
    let header: Value = serde_json::from_slice(b.get(8..8 + head_len).ok_or("the input ends early")?).map_err(|e| e.to_string())?;
    let at = 8 + head_len;
    if word(at)? < 1 {
        return Err("the input has no model".into());
    }
    let len = word(at + 4)?;
    let mesh = Mesh::from_bytes(b.get(at + 8..at + 8 + len).ok_or("the input ends early")?)?;
    Ok((SupportJob(header), mesh))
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
    /// Error codes the host shows as "it stopped with error code ...".
    pub const BAD_VALUES: i64 = -1;
    pub const NOT_TEXT: i64 = -2;
    pub const FAILED: i64 = -3;

    /// A failed call: the WebAssembly error code, and the reason a native build reports.
    pub struct Failure(pub i64, pub String);

    fn values(params: &[u8]) -> Result<super::Params, Failure> {
        super::Params::from_json(params).map_err(|e| Failure(BAD_VALUES, e))
    }

    fn failed(e: String) -> Failure {
        Failure(FAILED, e)
    }

    // The work of each kind on plain bytes; the WebAssembly exports and the native loop both
    // call these.

    pub fn event(event: &[u8], handle: fn(&serde_json::Value) -> Result<serde_json::Value, String>) -> Result<Vec<u8>, Failure> {
        let e = serde_json::from_slice::<serde_json::Value>(event).map_err(|e| Failure(BAD_VALUES, e.to_string()))?;
        handle(&e).and_then(|a| serde_json::to_vec(&a).map_err(|e| e.to_string())).map_err(failed)
    }

    pub fn json(input: &[u8], params: &[u8], run: fn(serde_json::Value, &super::Params) -> Result<serde_json::Value, String>) -> Result<Vec<u8>, Failure> {
        let p = values(params)?;
        let doc = serde_json::from_slice::<serde_json::Value>(input).map_err(|e| Failure(NOT_TEXT, e.to_string()))?;
        run(doc, &p).and_then(|a| serde_json::to_vec(&a).map_err(|e| e.to_string())).map_err(failed)
    }

    pub fn generator(_input: &[u8], params: &[u8], run: fn(&super::Params) -> Result<super::Mesh, String>) -> Result<Vec<u8>, Failure> {
        let p = values(params)?;
        run(&p).map(|m| m.to_bytes()).map_err(failed)
    }

    pub fn mesh_tool(input: &[u8], params: &[u8], run: fn(super::Mesh, &super::Params) -> Result<super::Mesh, String>) -> Result<Vec<u8>, Failure> {
        let p = values(params)?;
        let m = super::Mesh::from_bytes(input).map_err(|e| Failure(NOT_TEXT, e))?;
        run(m, &p).map(|m| m.to_bytes()).map_err(failed)
    }

    pub fn support(input: &[u8], params: &[u8], run: fn(super::Mesh, &super::SupportJob, &super::Params) -> Result<super::Supports, String>) -> Result<Vec<u8>, Failure> {
        let p = values(params)?;
        let (job, m) = super::read_support_input(input).map_err(|e| Failure(NOT_TEXT, e))?;
        run(m, &job, &p).map(|s| s.to_bytes()).map_err(failed)
    }

    pub fn bytes_run(input: &[u8], params: &[u8], run: fn(&[u8], &super::Params) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, Failure> {
        let p = values(params)?;
        run(input, &p).map_err(failed)
    }

    pub fn gcode(input: &[u8], params: &[u8], run: fn(&super::GcodeLayer, &str, &super::Params) -> Result<String, String>) -> Result<Vec<u8>, Failure> {
        let p = values(params)?;
        let text = std::str::from_utf8(input).map_err(|e| Failure(NOT_TEXT, e.to_string()))?;
        let layer = super::GcodeLayer::from_context(p.context());
        run(&layer, text, &p).map(String::into_bytes).map_err(failed)
    }

    // What a WebAssembly build needs around them.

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

    /// One `hs_run` or `hs_event` of a WebAssembly build: the bytes the host wrote in, the
    /// answer out, or the error code.
    pub fn export(answer_of: Result<Vec<u8>, Failure>) -> i64 {
        match answer_of {
            Ok(out) => answer(out),
            Err(Failure(code, _)) => code,
        }
    }
}

/// A plugin built as a program for this computer instead of a WebAssembly module: the same
/// source, run by HybridSlicer as a program of its own (`"runtime": {"type": "native"}` in a
/// `.hsplugin` package). It talks to the host over its standard input and output with the
/// frames of protocol `hs-stdio/1` (see "Runtimes" in docs/plugins.md). The macros call
/// [`native::serve`] from the `hs_main` they write; a plugin's `src/main.rs` is
///
/// ```ignore
/// #[path = "lib.rs"]
/// mod plugin;
/// fn main() {
///     plugin::hs_main()
/// }
/// ```
#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use serde_json::{json, Value};
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::sync::{Mutex, OnceLock};

    pub type RunFn = fn(&[u8], &[u8]) -> Result<Vec<u8>, super::rt::Failure>;
    pub type EventFn = fn(&[u8]) -> Result<Vec<u8>, super::rt::Failure>;

    /// Set by `event_handler!` on the plugin's marker type.
    pub trait HasEvents {
        fn handler() -> EventFn;
    }
    /// Finds the event handler, if the plugin has one (`(&Marker::<P>::new()).events()`).
    pub struct Marker<T>(std::marker::PhantomData<T>);
    impl<T> Marker<T> {
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Marker(std::marker::PhantomData)
        }
    }
    pub trait WithEvents {
        fn events(&self) -> Option<EventFn>;
    }
    impl<T: HasEvents> WithEvents for Marker<T> {
        fn events(&self) -> Option<EventFn> {
            Some(T::handler())
        }
    }
    pub trait WithoutEvents {
        fn events(&self) -> Option<EventFn>;
    }
    impl<T> WithoutEvents for &Marker<T> {
        fn events(&self) -> Option<EventFn> {
            None
        }
    }

    const PROTOCOL: &str = "hs-stdio/1";
    static OUT: Mutex<()> = Mutex::new(());
    static CURRENT: AtomicU64 = AtomicU64::new(0);
    static CANCELLED: AtomicBool = AtomicBool::new(false);

    fn write(header: &Value, payload: &[u8]) {
        let _hold = OUT.lock().unwrap_or_else(|e| e.into_inner());
        let h = serde_json::to_vec(header).unwrap_or_default();
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(&(h.len() as u32).to_le_bytes());
        let _ = out.write_all(&h);
        let _ = out.write_all(payload);
        let _ = out.flush();
    }

    fn read(r: &mut impl Read) -> Option<(Value, Vec<u8>)> {
        let mut len = [0u8; 4];
        r.read_exact(&mut len).ok()?;
        let mut h = vec![0; u32::from_le_bytes(len) as usize];
        r.read_exact(&mut h).ok()?;
        let header: Value = serde_json::from_slice(&h).ok()?;
        let mut payload = vec![0; header["len"].as_u64().unwrap_or(0) as usize];
        r.read_exact(&mut payload).ok()?;
        Some((header, payload))
    }

    /// Says how far the work is (needs the `progress` permission).
    pub fn progress(done: i64, total: i64) {
        write(&json!({"type": "progress", "id": CURRENT.load(Ordering::Relaxed), "done": done, "total": total}), &[]);
    }

    /// Writes a line to HybridSlicer's log: 0 error, 1 warning, 2 info, 3 debug.
    pub fn log(level: u8, text: &str) {
        write(&json!({"type": "log", "level": level.min(3), "text": text}), &[]);
    }

    /// True once the person pressed Cancel for the call being worked on.
    pub fn cancelled() -> bool {
        CANCELLED.load(Ordering::Relaxed)
    }

    fn settings_replies() -> &'static Mutex<mpsc::Receiver<(Value, Vec<u8>)>> {
        static R: OnceLock<Mutex<mpsc::Receiver<(Value, Vec<u8>)>>> = OnceLock::new();
        R.get_or_init(|| Mutex::new(mpsc::channel().1))
    }

    fn setting(kind: &str, key: &str, value: &[u8]) -> Result<Option<Vec<u8>>, String> {
        static REQ: AtomicU64 = AtomicU64::new(1);
        let req = REQ.fetch_add(1, Ordering::Relaxed);
        let rx = settings_replies().lock().unwrap_or_else(|e| e.into_inner());
        write(&json!({"type": kind, "req": req, "key": key, "len": value.len()}), value);
        loop {
            let (h, payload) = rx.recv().map_err(|_| "the host closed the conversation".to_string())?;
            if h["req"].as_u64() != Some(req) {
                continue;
            }
            if h["ok"] != true {
                return Err(h["message"].as_str().unwrap_or("the setting couldn't be used").to_owned());
            }
            return Ok(if h["found"] == false { None } else { Some(payload) });
        }
    }

    /// The value kept under `key`, if any (needs the `settings` permission).
    pub fn settings_get(key: &str) -> Result<Option<Vec<u8>>, String> {
        setting("settings.get", key, &[])
    }

    pub fn settings_set(key: &str, value: &[u8]) -> Result<(), String> {
        setting("settings.set", key, value).map(|_| ())
    }

    pub fn settings_delete(key: &str) -> Result<(), String> {
        setting("settings.delete", key, &[]).map(|_| ())
    }

    /// Talks to HybridSlicer until it closes the conversation.
    pub fn serve(run: Option<RunFn>, event: Option<EventFn>) {
        let (calls_tx, calls) = mpsc::channel::<(Value, Vec<u8>)>();
        let (replies_tx, replies_rx) = mpsc::channel();
        *settings_replies().lock().unwrap_or_else(|e| e.into_inner()) = replies_rx;
        // Cancels and settings replies arrive while a call is being worked on, so a reader
        // of their own takes them.
        std::thread::spawn(move || {
            let mut input = std::io::stdin().lock();
            while let Some((h, payload)) = read(&mut input) {
                match h["type"].as_str() {
                    Some("cancel") if h["id"].as_u64() == Some(CURRENT.load(Ordering::Relaxed)) => CANCELLED.store(true, Ordering::Relaxed),
                    Some("cancel") => {}
                    Some("settings.reply") => {
                        let _ = replies_tx.send((h, payload));
                    }
                    _ => {
                        if calls_tx.send((h, payload)).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        while let Ok((h, payload)) = calls.recv() {
            let id = h["id"].as_u64().unwrap_or(0);
            let answer = match h["type"].as_str() {
                Some("hello") => {
                    write(&json!({"type": "ready", "protocol": PROTOCOL}), &[]);
                    continue;
                }
                Some("shutdown") => return,
                Some("run") => {
                    CURRENT.store(id, Ordering::Relaxed);
                    CANCELLED.store(false, Ordering::Relaxed);
                    let params = serde_json::to_vec(&h["params"]).unwrap_or_default();
                    match run {
                        Some(f) => f(&payload, &params),
                        None => Err(super::rt::Failure(-3, "the plugin has no work for hs_run".into())),
                    }
                }
                Some("event") => {
                    CURRENT.store(id, Ordering::Relaxed);
                    CANCELLED.store(false, Ordering::Relaxed);
                    let e = serde_json::to_vec(&h["event"]).unwrap_or_default();
                    match event {
                        Some(f) => f(&e),
                        None => Err(super::rt::Failure(-3, "the plugin doesn't answer events".into())),
                    }
                }
                _ => continue,
            };
            match answer {
                Ok(out) => write(&json!({"type": "result", "id": id, "len": out.len()}), &out),
                Err(super::rt::Failure(code, why)) => write(&json!({"type": "error", "id": id, "message": if why.is_empty() { format!("error code {code}") } else { why }}), &[]),
            }
        }
    }
}

/// Answers the window's events with `event`: it gets the event JSON and returns the answer JSON
/// (see "Events" in docs/plugins.md). Use it beside `gcode_plugin!` for a plugin with a card,
/// menu items or buttons; a plugin of kind `ui` uses `ui_plugin!` instead.
#[macro_export]
macro_rules! event_handler {
    ($event:path) => {
        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn hs_event(event: i32, event_len: i32) -> i64 {
            $crate::rt::export($crate::rt::event(unsafe { $crate::rt::bytes(event, event_len) }, $event))
        }

        #[cfg(not(target_arch = "wasm32"))]
        impl $crate::native::HasEvents for HsPlugin {
            fn handler() -> $crate::native::EventFn {
                |e| $crate::rt::event(e, $event)
            }
        }
    };
}

/// Makes a plugin of kind `ui`, which only adds cards, menu items or toolbar buttons.
#[macro_export]
macro_rules! ui_plugin {
    (manifest = $path:literal, event = $event:path) => {
        $crate::plugin_exports!($path, None);
        $crate::event_handler!($event);
    };
}

/// The `hs_run` export (WebAssembly) and the work the native loop calls, for one kind.
#[doc(hidden)]
#[macro_export]
macro_rules! plugin_run {
    ($manifest:literal, $adapter:path, $run:path) => {
        $crate::plugin_exports!($manifest, Some(|i: &[u8], p: &[u8]| $adapter(i, p, $run)));

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn hs_run(input: i32, input_len: i32, params: i32, params_len: i32) -> i64 {
            let (i, p) = unsafe { ($crate::rt::bytes(input, input_len), $crate::rt::bytes(params, params_len)) };
            $crate::rt::export($adapter(i, p, $run))
        }
    };
}

/// Makes a plugin whose input and answer are JSON: kinds `fdm-layers` and `resin-layers`.
/// `run` gets the input (one layer) and the values, and returns the answer.
#[macro_export]
macro_rules! json_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_run!($path, $crate::rt::json, $run);
    };
}

/// Makes a plugin of kind `generator`: `run` gets the values and returns the model.
#[macro_export]
macro_rules! generator_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_run!($path, $crate::rt::generator, $run);
    };
}

/// Makes a plugin of kind `mesh-tool`: `run` gets the selected model and the values, and
/// returns the changed model.
#[macro_export]
macro_rules! mesh_tool_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_run!($path, $crate::rt::mesh_tool, $run);
    };
}

/// Makes a plugin of kind `support`: `run` gets one model where it prints, what the print is
/// like (`SupportJob`) and the values, and returns the `Supports` it built.
#[macro_export]
macro_rules! support_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_run!($path, $crate::rt::support, $run);
    };
}

/// Makes a plugin of kind `exporter`: `run` gets the input bytes and the values (with
/// `_context`, whose `phase` is `file`, or `layer` for each layer of a resin print) and returns
/// the bytes to write.
#[macro_export]
macro_rules! exporter_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_run!($path, $crate::rt::bytes_run, $run);
    };
}

/// Makes a G-code plugin: `manifest` is the path of its manifest JSON (as `include_bytes!`
/// takes it, relative to the file the macro is in), `run` its function.
#[macro_export]
macro_rules! gcode_plugin {
    (manifest = $path:literal, run = $run:path) => {
        $crate::plugin_run!($path, $crate::rt::gcode, $run);
    };
}

/// What every plugin has. As WebAssembly: its manifest (as a section the host reads without
/// running anything, and as `hs_manifest`), `hs_abi_version` and `hs_alloc`. As a native
/// program: `hs_main`, which serves the host's calls (its `src/main.rs` calls it).
#[macro_export]
macro_rules! plugin_exports {
    ($path:literal) => {
        $crate::plugin_exports!($path, None);
    };
    ($path:literal, $run:expr) => {
        #[cfg(target_arch = "wasm32")]
        #[link_section = "hs_manifest"]
        #[used]
        static HS_MANIFEST: [u8; include_bytes!($path).len()] = *include_bytes!($path);

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn hs_abi_version() -> i32 {
            1
        }

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn hs_manifest() -> i64 {
            $crate::rt::answer_static(&HS_MANIFEST)
        }

        #[cfg(target_arch = "wasm32")]
        #[no_mangle]
        pub extern "C" fn hs_alloc(size: i32) -> i32 {
            $crate::rt::alloc(size)
        }

        /// The plugin, as the native build's event lookup names it.
        #[cfg(not(target_arch = "wasm32"))]
        #[doc(hidden)]
        pub struct HsPlugin;

        /// Serves HybridSlicer's calls when the plugin is built as a program of its own.
        #[cfg(not(target_arch = "wasm32"))]
        #[allow(dead_code)]
        pub fn hs_main() {
            #[allow(unused_imports)]
            use $crate::native::{WithEvents, WithoutEvents};
            let run: Option<$crate::native::RunFn> = $run;
            $crate::native::serve(run, (&$crate::native::Marker::<HsPlugin>::new()).events());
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

    /// A support plugin's answer has the host's form: the pieces as one model, one role byte
    /// per triangle, and no parts at all when there are no supports.
    #[test]
    fn supports_answer_in_the_host_form() {
        let tri = Mesh { vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], triangles: vec![[0, 1, 2]] };
        let mut s = Supports::default();
        s.add(tri.clone(), Role::Support).add(tri.clone(), Role::Part).tell("2 pieces").mark(vec![4, 7], "bad");
        let b = s.to_bytes();
        assert_eq!(&b[0..4], b"HSO1");
        let head = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
        let header: Value = serde_json::from_slice(&b[8..8 + head]).unwrap();
        assert_eq!(header["report"], json!(["2 pieces"]));
        assert_eq!(header["marks"], json!([{"faces": [4, 7], "tone": "bad"}]));
        let mut at = 8 + head;
        assert_eq!(u32::from_le_bytes(b[at..at + 4].try_into().unwrap()), 2);
        at += 4;
        let len = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
        let m = Mesh::from_bytes(&b[at + 4..at + 4 + len]).unwrap();
        assert_eq!(m.triangles, vec![[0, 1, 2], [3, 4, 5]]);
        at += 4 + len;
        assert_eq!(&b[at..], &[2, 0, 0, 0, 1, 0]);
        let empty = Supports::default().to_bytes();
        assert_eq!(&empty[empty.len() - 4..], &[0, 0, 0, 0]);

        // And its input comes apart again.
        let model = tri.to_bytes();
        let head = br#"{"levels":[0.2,0.4]}"#;
        let mut input = b"HSS1".to_vec();
        input.extend_from_slice(&(head.len() as u32).to_le_bytes());
        input.extend_from_slice(head);
        input.extend_from_slice(&1u32.to_le_bytes());
        input.extend_from_slice(&(model.len() as u32).to_le_bytes());
        input.extend_from_slice(&model);
        let (job, m) = read_support_input(&input).unwrap();
        assert_eq!((job.levels(), m), (vec![0.2, 0.4], tri));
    }
}
