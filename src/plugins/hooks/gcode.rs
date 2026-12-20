//! G-code plugins: they get the finished printer instructions of a filament print and hand back
//! the changed text. By default each layer goes to its own call (with the start and end blocks
//! as calls of their own) and the calls run side by side; a plugin in `whole` mode gets the
//! whole file in one call.

use super::super::manifest::{GcodeMode, Kind};
use super::super::sandbox::{Budget, Hooks};
use super::super::Step;
use rayon::prelude::*;
use serde_json::{json, Value};

/// One piece of the file as a plugin sees it.
struct Block<'a> {
    text: &'a str,
    context: Value,
}

/// The line the writer puts before the end G-code (`fdm/gcode.rs`).
const END_MARK: &str = "M73 P100 R0\n";
const LAYER_MARK: &str = ";LAYER_CHANGE\n";

fn number_after(text: &str, key: &str) -> Option<f64> {
    text.lines().take(4).find_map(|l| l.strip_prefix(key)).and_then(|v| v.trim().parse().ok())
}

/// Splits the file into the start block, one block per layer and the end block.
fn blocks(gcode: &str) -> Vec<Block<'_>> {
    let mut starts: Vec<usize> = gcode.match_indices(LAYER_MARK).map(|(i, _)| i).filter(|&i| i == 0 || gcode.as_bytes()[i - 1] == b'\n').collect();
    let end = gcode.rfind(END_MARK).filter(|&i| (i == 0 || gcode.as_bytes()[i - 1] == b'\n') && starts.last().is_none_or(|&s| i > s));
    let count = starts.len();
    let mut out = Vec::with_capacity(count + 2);
    let first = starts.first().copied().unwrap_or(end.unwrap_or(gcode.len()));
    out.push(Block { text: &gcode[..first], context: json!({"block": "start", "layer": null}) });
    starts.push(end.unwrap_or(gcode.len()));
    let mut prev_z = 0.0;
    for (i, w) in starts.windows(2).enumerate() {
        let text = &gcode[w[0]..w[1]];
        let z = number_after(text, ";Z:").unwrap_or(prev_z);
        let height = number_after(text, ";HEIGHT:").unwrap_or(z - prev_z);
        out.push(Block { text, context: json!({"block": "layer", "layer": {"index": i, "count": count, "z": z, "height": height, "prev_z": prev_z}}) });
        prev_z = z;
    }
    if let Some(e) = end {
        out.push(Block { text: &gcode[e..], context: json!({"block": "end", "layer": null}) });
    }
    out
}

fn text_of(bytes: Vec<u8>, name: &str) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| format!("The plugin {name} answered with G-code that isn't UTF-8 text."))
}

/// Runs every G-code plugin among `steps` over the file, one after another.
pub fn apply(mut gcode: String, steps: &[Step], hooks: &Hooks) -> Result<String, String> {
    for step in steps.iter().filter(|s| s.plugin.manifest.kind == Kind::Gcode) {
        let p = &step.plugin;
        let name = p.manifest.name.as_str();
        gcode = match p.manifest.mode {
            GcodeMode::Whole => {
                let context = json!({"kind": "gcode", "mode": "whole", "block": "whole", "layer": null});
                text_of(p.run(gcode.as_bytes(), &step.params, context, Budget::heavy(gcode.len()), hooks)?, name)?
            }
            GcodeMode::Layers => {
                let parts: Result<Vec<String>, String> = blocks(&gcode)
                    .into_par_iter()
                    .map(|b| {
                        let mut context = b.context;
                        context["kind"] = json!("gcode");
                        context["mode"] = json!("layers");
                        text_of(p.run(b.text.as_bytes(), &step.params, context, Budget::light(b.text.len()), hooks)?, name)
                    })
                    .collect();
                parts?.concat()
            }
        };
    }
    Ok(gcode)
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::*;
    use super::super::super::{Plugin, Step};
    use super::*;
    use std::sync::Arc;

    const FILE: &str = "; header\nG28\n;LAYER_CHANGE\n;Z:0.200\n;HEIGHT:0.200\nG1 X1\nM73 P50 R1\n;LAYER_CHANGE\n;Z:0.400\n;HEIGHT:0.200\nG1 X2\nM73 P100 R0\nM104 S0\n";

    #[test]
    fn the_file_splits_into_start_layers_and_end() {
        let b = blocks(FILE);
        assert_eq!(b.len(), 4);
        assert_eq!(b.iter().map(|b| b.text).collect::<String>(), FILE, "the blocks put together are the file");
        assert_eq!(b[0].text, "; header\nG28\n");
        assert_eq!(b[0].context["block"], "start");
        assert_eq!(b[1].context["layer"]["z"], 0.2);
        assert_eq!(b[2].context["layer"]["prev_z"], 0.2);
        assert_eq!(b[2].context["layer"]["count"], 2);
        assert_eq!(b[3].text, "M73 P100 R0\nM104 S0\n");
        assert_eq!(b[3].context["block"], "end");
        // A file without layers is one start block.
        assert_eq!(blocks("G28\n").len(), 1);
    }

    #[test]
    fn an_echo_plugin_leaves_the_file_as_it_was() {
        let p = Arc::new(Plugin::from_bytes(&module(&manifest("org.test.echo", "gcode", ""), ECHO), Default::default()).unwrap());
        let step = Step { plugin: p, params: Default::default() };
        assert_eq!(apply(FILE.to_string(), &[step], &Hooks::default()).unwrap(), FILE);
    }

    /// `hs_run` that puts its params JSON in front of its input, so the test can see the context
    /// each block was given.
    const PREFIX_PARAMS: &str = r#"(func (export "hs_run") (param $in i32) (param $len i32) (param $p i32) (param $plen i32) (result i64)
        (local $out i32)
        (local.set $out (call $alloc (i32.add (i32.add (local.get $plen) (i32.const 1)) (local.get $len))))
        (memory.copy (local.get $out) (local.get $p) (local.get $plen))
        (i32.store8 (i32.add (local.get $out) (local.get $plen)) (i32.const 10))
        (memory.copy (i32.add (i32.add (local.get $out) (local.get $plen)) (i32.const 1)) (local.get $in) (local.get $len))
        (i64.or (i64.shl (i64.extend_i32_u (i32.add (i32.add (local.get $plen) (i32.const 1)) (local.get $len))) (i64.const 32)) (i64.extend_i32_u (local.get $out))))"#;

    #[test]
    fn each_block_is_given_its_layer_and_the_values() {
        // The test module's allocator is exported, not callable by name; give it one.
        let body = PREFIX_PARAMS.replace("(call $alloc", "(call 0");
        let m = manifest("org.test.ctx", "gcode", r#", "params": {"h": {"type": "number", "default": 3}}"#);
        let p = Arc::new(Plugin::from_bytes(&module(&m, &body), Default::default()).unwrap());
        let params = p.manifest.resolve(&Default::default()).unwrap();
        let out = apply(FILE.to_string(), &[Step { plugin: p, params }], &Hooks::default()).unwrap();
        let contexts: Vec<Value> = out.lines().filter(|l| l.starts_with('{')).map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(contexts.len(), 4);
        assert!(contexts.iter().all(|c| c["h"] == 3.0 && c["_context"]["kind"] == "gcode"));
        assert_eq!(contexts[2]["_context"]["layer"]["index"], 1);
        assert_eq!(contexts[2]["_context"]["layer"]["z"], 0.4);
        assert_eq!(contexts[3]["_context"]["block"], "end");
    }
}
