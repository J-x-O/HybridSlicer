# Writing a HybridSlicer plugin (notes for AI agents and people)

A plugin is one `.wasm` file with its manifest inside. The full contract is
`docs/plugins.md`; this is the short way through it.

## Steps

1. Copy `examples/pause-at-height` to a new folder. Rename the package in `Cargo.toml`, and keep
   the path to `sdk` pointing at this folder's `sdk`.
2. Edit `manifest.json`:
   - a reverse-DNS `id` of your own (`org.yourname.thing`), a `name` people understand, and
     `version` `1.0.0`;
   - the `kind`: today only `gcode` runs, the other kinds are planned;
   - `params` for every value the person may set, each with a `label`, a `tip`, a `default`
     and a range;
   - a card in `contributes.cards` that lists those params, so they show in the print
     settings.
3. Write `run` in `src/lib.rs`. It gets one layer (or the start or end block) and its values,
   and returns the new text. Hand back the input unchanged when there is nothing to do.
4. Build, check and try it:

       cargo build --release --target wasm32-unknown-unknown
       hybridslicer --plugin-check target/wasm32-unknown-unknown/release/<name>.wasm
       hybridslicer --plugin-run target/wasm32-unknown-unknown/release/<name>.wasm \
           --plugin-params '{"height": 12}' model.stl --export /tmp/out.gcode

   `--plugin-check` prints JSON with `"ok": true` and exits 0 when the plugin loads; otherwise
   `error` says why. Then read `/tmp/out.gcode` and check that your change is there exactly
   where it should be, and nowhere else. Report what you checked.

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
