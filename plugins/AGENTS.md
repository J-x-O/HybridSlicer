# Writing a HybridSlicer plugin (notes for AI agents and people)

A plugin is one `.wasm` file with its manifest inside. The full contract is
`docs/plugins.md`; this is the short way through it. Write WebAssembly unless the job really
can't be done in the sandbox: see "Python or a native program" at the end.

## Steps

1. Copy `template` to a new folder: a G-code plugin with two values and a card, the shortest
   working plugin. For another kind, start from the example that does something like it instead:
   `examples/pause-at-height` for a plugin that changes the
   G-code, `examples/feature-flow` for one that changes each layer's lines,
   `examples/big-layer-care` for one that changes resin layers, `examples/stair-steps` for one
   that makes a model, `examples/subdivide` for one that changes a model,
   `examples/numbered-gcode` or `examples/png-stack` for a file format,
   `examples/cube-maker` for one that only adds a card, menu items or buttons,
   `examples/pillars` (Python) for one that builds supports. Rename the package in `Cargo.toml`, and keep
   the path to `sdk` pointing at this folder's `sdk`.
2. Edit `manifest.json` (its `$schema` line lets an editor check it against
   `docs/plugin-manifest.schema.json`; fix the path if you moved the folder):
   - a reverse-DNS `id` of your own (`org.yourname.thing`), a `name` people understand, and
     `version` `1.0.0`;
   - the `kind`: `gcode`, `fdm-layers`, `resin-layers`, `generator`, `mesh-tool`, `exporter`,
     `support` (with `"printer": "fdm"`) or `ui`;
   - `params` for every value the person may set, each with a `label`, a `tip`, a `default`
     and a range;
   - a card in `contributes.cards` that lists those params, so they show in the print
     settings.
3. Write `run` in `src/lib.rs`. It gets one layer (or the start or end block) and its values,
   and returns the new text. Hand back the input unchanged when there is nothing to do.
   For a card, menu item or button, write `event` instead: it gets the event JSON and answers
   with `items`, `state` and `commands` ("Events" and "Commands" in `docs/plugins.md`). Every
   command it answers with must be in `commandAllowlist`, or none of them run.
   A tool for the plate (`contributes.tools`, permission `ui.tool`) gets `tool`, `pick` and
   `drag` events with what is under the pointer, and draws with `overlay` and `highlight` in
   its answers. Keep what the person made on a model with `object.data.set`; it is saved with
   the project and handed to a support plugin as `data` ("Plate tools and drawing on the
   plate" in `docs/plugins.md`). A support plugin can also answer with `report` lines and
   `marks`, shown on the plate before slicing (`tell` and `mark` in both SDKs).
4. Build, check and try it:

       cargo build --release --target wasm32-unknown-unknown
       hybridslicer --plugin-check target/wasm32-unknown-unknown/release/<name>.wasm
       hybridslicer --plugin-run target/wasm32-unknown-unknown/release/<name>.wasm \
           --plugin-params '{"height": 12}' model.stl --export /tmp/out.gcode

   `--plugin-check` prints JSON with `"ok": true` and exits 0 when the plugin loads; otherwise
   `error` says why. Then read `/tmp/out.gcode` and check that your change is there exactly
   where it should be, and nowhere else. Report what you checked.

   **From an MCP connection** (`hybridslicer --mcp`) the same loop is three tool calls:
   `plugin_check {"path": ...}`, then `slice_filament` (or `slice_resin`) with
   `"plugins": [{"path": ..., "params": {...}}]` and an `output_path`, then read that file.
   For a file format, give `output_path` the plugin's ending. "Trying a plugin from an AI
   agent" in `docs/plugins.md` has the details.

   A card or menu item can't be tried from the command line. Install the plugin in a throwaway
   settings folder (`HYBRIDSLICER_CONFIG=<dir>`, the file in `<dir>/plugins/`) and drive the
   window with `docs/automation/control.py`: `ui.menu.invoke` for menu items, `ui.click` with
   the button's label for card buttons, and `app.state` to see the models and notes.

## Rules

- No files, network, clock or randomness: the sandbox has none of them, and a module that imports
  WASI or anything but HybridSlicer's `env.hs_*` functions is refused. Take a seed as a param if
  you need one.
- Use plain words for the person who prints in labels, tips and the description. Write card
  titles in capitals like the app's own (`PAUSE AT HEIGHT`).
- Ask only for the permissions you use. Each one is shown to the person before installing.
- Keep each call small. A layer call has 50 million instructions and 60 seconds; use
  `"mode": "whole"` only when a change must see several layers at once.
- Raise `version` with every change you hand out.

## Python or a native program

A plugin may also be a Python script or a program built for each computer, packed as a
`.hsplugin` package ("Runtimes" in `docs/plugins.md`). Choose this only when the sandbox is too
small: a large engine to reuse, a library only Python has, or work too heavy for the instruction
budget. Such a plugin runs with the person's rights, and installing it always warns them.

- **Python:** copy `template-python`, put `sdk-python/hybridslicer_plugin.py` beside `main.py`
  (its `build.sh` packs that copy, or the repository's when there is none), and write the work with one of its decorators. Print nothing to standard
  output: it carries the protocol; use `hs.log`. Pack with `./build.sh`, then check and try the
  `.hsplugin` exactly as step 4 does with a `.wasm`.
- **Rust:** keep the same source; add `src/main.rs` calling `plugin::hs_main()` and build with
  `cargo build --release --bin <name>` (see `examples/subdivide/build.sh native`). Pack the
  program per system under `"runtime": {"type": "native", "entry": {"linux-x86_64": ...}}`.
- Even outside the sandbox, read and write only what the job needs, keep to the plugin's data
  folder (`HYBRIDSLICER_PLUGIN_DATA`), and say in the description what the plugin reaches for
  (files, network) beyond its input.
