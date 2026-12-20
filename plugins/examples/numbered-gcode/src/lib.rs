//! Numbered G-code: every command gets a line number in front and a checksum behind
//! (`N12 G1 X10 Y10*87`), the RepRap way of sending G-code over a serial cable. Comments and
//! empty lines are left out. An example of a filament `exporter` plugin.
use hybridslicer_plugin::{exporter_plugin, Params};

exporter_plugin!(manifest = "../manifest.json", run = run);

fn run(input: &[u8], _: &Params) -> Result<Vec<u8>, String> {
    let gcode = std::str::from_utf8(input).map_err(|_| "the G-code isn't text".to_string())?;
    // Room for the numbers up front: a big file must not grow its answer step by step, or
    // the copies would not fit in the plugin's memory.
    let mut out = Vec::with_capacity(gcode.len() + gcode.len() / 3);
    // M110 sets the line number the printer expects next.
    numbered(&mut out, 0, "M110 N0");
    let mut n = 0u64;
    for line in gcode.lines() {
        let code = line.split(';').next().unwrap_or("").trim();
        if !code.is_empty() {
            n += 1;
            numbered(&mut out, n, code);
        }
    }
    Ok(out)
}

/// One line with its number and the XOR of all its bytes as the checksum.
fn numbered(out: &mut Vec<u8>, n: u64, code: &str) {
    use std::io::Write;
    let start = out.len();
    let _ = write!(out, "N{n} {code}");
    let sum = out[start..].iter().fold(0u8, |a, b| a ^ b);
    let _ = writeln!(out, "*{sum}");
}
