//! Subdivide built as a program for this computer: the same plugin as the WebAssembly module,
//! run by HybridSlicer as a program of its own from a `.hsplugin` package (see `build.sh native`).
#[path = "lib.rs"]
mod plugin;

fn main() {
    plugin::hs_main()
}
