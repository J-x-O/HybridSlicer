# Plugins: the WebAssembly plugin interface (ABI 1)

A HybridSlicer plugin is usually one `.wasm` file: a small WebAssembly program with a manifest
inside it. The same file works on Linux, Windows and macOS. HybridSlicer runs it in a sandbox,
so a plugin can't read or change files, use the network, see the clock or reach the rest of the
program. It gets what HybridSlicer hands it and gives back an answer.

A plugin can also be a program built for each computer, or a Python script, packed as a
`.hsplugin` package. Those run outside the sandbox, with the person's rights; see
[Runtimes](#runtimes-webassembly-native-programs-and-python).

PhotoCraft and VectorCraft, the other Craft apps, use the same model (wasmi, a JSON manifest,
values checked by the host, cards the host draws). This page is HybridSlicer's own contract.

## What works today, and what is coming

| Kind | What it does | State |
|---|---|---|
| `gcode` | Changes the finished G-code of a filament print | **works** |
| `fdm-layers` | Changes each layer's paths before the G-code is written | **works** |
| `resin-layers` | Changes each resin layer's exposure and lift | **works** |
| `generator` | Makes a model from its values | **works** |
| `mesh-tool` | Changes the selected model | **works** |
| `exporter` | Writes the print in a file format of its own | **works** |
| `ui` | Only adds cards, menu items or toolbar buttons | **works** |
| `support` | Builds the supports of a filament print, as a support type of its own | **works** |

Cards, menu items, toolbar buttons and commands **work** for every kind: cards drawn from a
plugin's values (`params`), cards the plugin fills itself (`dynamic`), and the events and
commands below. A menu item or button of a `generator` or `mesh-tool` plugin runs the plugin
itself instead of sending an event.

## Using plugins

- **Plugins › Install plugin…** picks a `.wasm` file, or drop the file on the window. A plugin
  that asks for permissions shows what it may do first and is installed only when you agree.
- **Plugins › Manage plugins…** lists what is installed, removes a plugin, and lists files that
  didn't load with the reason.
- **Plugins › Reload plugins** reads the plugins folder again.
- Installed plugins live in the `plugins` folder of the settings folder (`HYBRIDSLICER_CONFIG`
  moves it). Removing a plugin deletes its file and the values it kept.
- A plugin's values and whether a print uses it are part of the print settings (the process
  preset), so saving a preset or a project keeps them. A print that uses a plugin that isn't
  installed slices without it and says so under WORTH CHECKING.
- Changing a plugin's values, or installing another version of it, makes the last slice out of
  date.

Command line:

| Option | What it does |
|---|---|
| `--no-plugins` | Start without any plugins (also `HYBRIDSLICER_NO_PLUGINS=1`) |
| `--plugins <dir>` | Also load the plugins in this folder, for this run only |
| `--plugin-check <file.wasm>` | No window: check a plugin and print a JSON report; exit code 0 when it loads |
| `--plugin-run <file.wasm>` | Use this plugin for this run without installing it, turned on for the print |
| `--plugin-params <json>` | The values for `--plugin-run`, like `'{"height": 12}'` |

For example, to slice a model with a plugin and save the G-code:

```sh
hybridslicer --plugin-run pause_at_height.wasm --plugin-params '{"height": 12}' model.stl --export out.gcode
```

## The sandbox

The host is [wasmi](https://github.com/wasmi-labs/wasmi) (MIT OR Apache-2.0), a WebAssembly
interpreter written in Rust. Each call gets a fresh instance: nothing survives from one call
to the next except what a plugin with the `settings` permission stores.

| Limit | Default | When it is crossed |
|---|---|---|
| Imports | none at `api: 1`; at `api: 2` only the host imports below, each needing its permission | refused when installed, naming the import |
| File size | 32 MiB | refused |
| Memory | 512 MiB per instance; 2 GiB for a whole job (a whole-file G-code run, a model plugin, a file format) | `memory.grow` returns -1 |
| Input | half the memory | the call fails |
| Instructions | 50 million per call + 4,000 per input byte; a whole job 10 billion + 4,000 per byte | the call fails: "it ran out of its instruction budget" |
| Time | 60 s per call, 300 s for a whole job (checked every 20 million instructions) | the call fails |
| Answer | 256 MiB; 1 GiB for a whole job | the call fails |
| WebAssembly features | the standard ones and bulk memory, reference types, tail calls; no SIMD, no 64-bit memory, no threads | refused |

A failed call (a trap, a spent budget, an answer outside the plugin's memory, a negative return
code) stops the slice with an error that names the plugin. The slice never quietly goes on
without it. The Cancel button stops a running plugin.

## Runtimes: WebAssembly, native programs and Python

Most plugins are one `.wasm` file, run in the sandbox above. A plugin may instead run as a
**program of its own**: a program built for each computer (`native`, written in Rust or any
other language) or a Python script (`python`). Such a plugin is faster (no interpreter, no
instruction budget), can use any library, and can reuse code written for other programs.
It gets the same input and values and gives the same answers as a WebAssembly plugin, so
every kind, card, event and command works the same way.

**It is not in the sandbox.** It runs with the person's own rights: it can read and change
their files and use the network, like any program they start. So installing one always asks
first, with a warning, even when it lists no permissions. The answer belongs to the package's
exact files (their SHA-256): a changed package asks again. Write such a plugin only when the
sandbox is really too small for the job, and never do more than the job needs.

### Packages (`.hsplugin`)

A plugin that names its runtime comes as a **package**: a zip file ending in `.hsplugin`
(or, for trying it, the unpacked folder) with `manifest.json` at the top and the files it
needs. Zipping the folder itself is fine too; one folder around everything is left out.
Installing unpacks it to `plugins/packages/<id>/` in the settings folder; an id may not start with a dot. Hidden files and
`__pycache__` folders are left out; links are refused. At most 20,000 files and 2 GiB.

The manifest gains `runtime`, and may ask for more `time`:

```json
"runtime": {"type": "python", "entry": "main.py", "python": ">=3.9"},
"time": 900
```

```json
"runtime": {"type": "native", "entry": {"linux-x86_64": "bin/plugin", "windows-x86_64": "bin/plugin.exe", "macos-aarch64": "bin/plugin-mac"}}
```

| Field | Meaning |
|---|---|
| `runtime.type` | `wasm` (the module named by `entry` runs in the sandbox, as a `.wasm` file does), `native` or `python`. |
| `runtime.entry` | The file to run, relative to the package. For `native`, one program per system: `linux-x86_64`, `linux-aarch64`, `windows-x86_64`, `windows-aarch64`, `macos-x86_64`, `macos-aarch64`. A package with no program for the computer it is installed on is refused, naming the systems it has. |
| `runtime.python` | For `python`: the versions it needs, like `>=3.9`. |
| `time` | For `native` and `python`: the most seconds one whole job may take, 1 to 1800, when it needs more than the usual 300. The install question shows it. |

**Python** plugins run with the Python chosen under **File › Preferences › Plugins** (a command
such as `python3` or a full path; empty means `python3`, or `py -3` on Windows). Installing
checks its version against `runtime.python`. The script runs with `-u -B`, so it writes no
`__pycache__` into the package.

The program starts the first time the plugin is needed and keeps running until HybridSlicer
closes, so it starts up once, not on every event. Calls reach it one at a time. Its working
folder is the plugin's own data folder (`plugins/data/<id>/`), and it gets the environment
variables `HYBRIDSLICER_PLUGIN_DIR` (the package), `HYBRIDSLICER_PLUGIN_DATA` (the data folder)
and `HYBRIDSLICER_VERSION`. Whatever it writes to its error output goes to the log, at most
200 lines a call.

Limits that stay: the time per call (60 s for an event or one layer, 300 s or `time` for a
whole job), the size of the answer, and the Cancel button. A call that fails because the
program reported an error leaves it running. One that crashes, runs out of time, ignores
Cancel for 2 s or sends something that isn't a frame ends the program, and the next call
starts it again.

### Protocol `hs-stdio/1`

The host and the program talk over the program's standard input and output in **frames**: a
header length (u32, little-endian), the header as UTF-8 JSON (at most 1 MiB) with a `type`,
then `len` bytes of payload when the header has a `len`. Nothing else may be written to
standard output.

| From | `type` | Fields | Payload |
|---|---|---|---|
| host | `hello` | `protocol`, `abi`, `app` (HybridSlicer's version), `language`, `plugin` (`id`, `version`) | |
| program | `ready` | `protocol`: `"hs-stdio/1"` | |
| host | `run` | `id`, `params` (the values with `_context`, as `hs_run` gets them), `len` | the input |
| host | `event` | `id`, `event` (as `hs_event` gets it) | |
| program | `result` | `id`, `len` | the answer |
| program | `error` | `id`, `message` | |
| host | `cancel` | `id` | |
| program | `progress` | `done`, `total` (needs `progress`) | |
| program | `log` | `level` (0 error, 1 warning, 2 info, 3 debug), `text` | |
| program | `settings.get` / `settings.set` / `settings.delete` | `req`, `key`, `len` for `set` (needs `settings`) | the value for `set` |
| host | `settings.reply` | `req`, `ok`, `found: false` when there is no value, `message` when not `ok`, `len` | the value for `get` |
| host | `shutdown` | | |

The program answers `hello` with `ready` within 60 s, then each `run` and `event` with one
`result` or `error` carrying its `id`. While it works it may send `progress`, `log` and settings
requests; the host answers settings requests at once. `cancel` asks it to stop the call with
that `id` (answer with `error`). When its standard input closes, HybridSlicer has gone: exit.

HybridSlicer starts a plugin's program when it is first needed and keeps it running. It
starts **two copies**: one gets the `run` calls, the other the `event`s, so a card or a plate
tool answers at once while a long run (supports built in the background) keeps the first
busy. They share nothing but the plugin's settings: keep what an event must know in the
event's `state` or on the model (`object.data.set`), not in the program's memory.

### Writing one

- **Python:** copy `plugins/template-python/` and `plugins/sdk-python/hybridslicer_plugin.py`
  (one file, put next to `main.py`; nothing to install). Decorate the work with `@hs.gcode`,
  `@hs.json_run`, `@hs.generator`, `@hs.mesh_tool`, `@hs.support` or `@hs.run`, and events with `@hs.event`;
  `hs.progress`, `hs.log`, `hs.cancelled()` and `hs.settings_*` talk to the host. Its
  `build.sh` packs the `.hsplugin`.
- **Rust:** the same SDK and source as for WebAssembly. The macros also write `hs_main` for
  a build that isn't `wasm32`; add a `src/main.rs` that calls it, build with
  `cargo build --release --bin <name>`, and pack the program with a manifest naming it.
  `plugins/examples/subdivide` does this with `./build.sh native`; its native and WebAssembly
  builds give the same answer, byte for byte. `hybridslicer_plugin::native` has `progress`,
  `log`, `cancelled` and `settings_*` for a native build.
- **Anything else** that can read and write its standard input and output: follow the protocol.

`--plugin-check`, `--plugin-run`, `--plugins <dir>` and the MCP tools take `.hsplugin` files and
package folders as they take `.wasm` files. `--plugin-check` says how a package would run
(`runtime`, `trusted`, `command`) and, for Python, which version it found.

## ABI 1

A plugin is a core WebAssembly module (`wasm32-unknown-unknown`). Integers are `i32` unless
noted; pointers are offsets in the plugin's memory.

| Export | Signature | Meaning |
|---|---|---|
| `memory` | memory | The plugin's memory. |
| `hs_alloc` | `(size) -> ptr` | A block of `size` bytes the host may write, or 0 when there is no room. Never freed: the instance is thrown away after the call. |
| `hs_run` | `(input, input_len, params, params_len) -> i64` | Does the work. Returns `(len << 32) \| ptr` of the answer, or a negative error code. |
| `hs_event` | `(event, event_len) -> i64` | Only for plugins with dynamic cards, menu items or buttons. Answers an event with JSON, as `hs_run` does; see [Events](#events-hs_event). |
| `hs_abi_version` | `() -> i32` | Returns `1`. Needed only without an `hs_manifest` section. |
| `hs_manifest` | `() -> i64` | `(len << 32) \| ptr` of the manifest JSON. Needed only without an `hs_manifest` section. |

The manifest should be in a custom section named `hs_manifest`, holding the manifest JSON with
`"abi": 1`. The host then reads it without running any of the plugin's code. A module without
the section is started once with a small budget to call `hs_abi_version` and `hs_manifest`.

`params` is always UTF-8 JSON: the plugin's values, checked against its manifest, plus
`_context`, which says what the host is asking for. The `input` depends on the kind.

### Host imports (`api: 2`)

A plugin whose manifest says `"api": 2` may import these from module `env`, each with the
permission named:

| Import | Signature | Permission | Meaning |
|---|---|---|---|
| `hs_progress` | `(done: i64, total: i64)` | `progress` | How far it is. |
| `hs_cancelled` | `() -> i32` | `progress` | 1 once the person cancelled or the time ran out. |
| `hs_log` | `(level, ptr, len) -> i32` | `progress` | Writes a line to the log (0 error, 1 warning, 2 info, 3 debug); at most 200 lines a call. |
| `hs_settings_get` | `(key, key_len, out, out_cap) -> i32` | `settings` | The stored value's length (copied to `out` when it fits), or -1 when there is none. |
| `hs_settings_set` | `(key, key_len, value, value_len) -> i32` | `settings` | Stores a value (key at most 256 bytes, value at most 1 MiB). 0 when stored. |
| `hs_settings_delete` | `(key, key_len) -> i32` | `settings` | Forgets a value. |

Any other import, WASI included, is refused when the plugin is installed.

## The manifest

`docs/plugin-manifest.schema.json` is a JSON Schema for the manifest. Put
`"$schema": "<path to it>"` at the top of `manifest.json` and an editor checks the fields as you
type (the host ignores `$schema`). `--plugin-check` runs the host's own checks, including the
ones a schema can't make, such as a card naming a param the manifest doesn't list.

```json
{
  "abi": 1,
  "api": 1,
  "id": "org.example.pause-at-height",
  "name": "Pause at height",
  "version": "1.0.0",
  "author": "Example",
  "description": "Stops the print at a height so you can swap filament or drop in a magnet.",
  "hybridslicer": ">=0.33.0",
  "kind": "gcode",
  "mode": "layers",
  "params": {
    "height": {"type": "number", "min": 0, "max": 1000, "default": 10, "unit": "mm", "label": "Pause height", "tip": "The first layer at or above this height starts with the pause."},
    "command": {"type": "choice", "options": ["M600", "M0", "M601"], "default": "M600", "label": "Pause command"}
  },
  "contributes": {
    "cards": [{"id": "main", "title": "PAUSE AT HEIGHT", "where": "settings", "printer": "fdm", "params": ["height", "command"]}]
  },
  "permissions": [],
  "commandAllowlist": [],
  "translations": {"de": {"Pause height": "Pausenhöhe"}}
}
```

| Field | Meaning |
|---|---|
| `abi` | `1`. |
| `api` | `1` (no imports) or `2` (the host imports). |
| `id` | 1 to 64 characters from `A-Z a-z 0-9 . _ -`; reverse-DNS is best. Installing another file with the same id replaces it. |
| `name` | The name people see, 1 to 64 characters, no invisible or control characters. |
| `version` | Any text up to 32 characters. Raise it with every change. |
| `author`, `description` | Shown in Manage plugins and the install question. |
| `hybridslicer` | Optional: the versions it works with, like `>=0.33.0` or `>=0.33, <0.40`. |
| `kind` | See the table at the top. |
| `mode` | For `gcode`: `layers` (default) or `whole`. |
| `params` | The values it takes, in the order the rows show. |
| `contributes` | Cards, menu items and toolbar buttons. |
| `permissions` | What it may do beyond its own work: `progress`, `settings`, `commands`, `ui.card`, `ui.menu`, `ui.toolbar`, `ui.tool`. |
| `commandAllowlist` | The app commands it may run (needs `commands`): `setting.set`, `plugin.params.set`, `object.add`, `object.select`, `object.data.set`, `object.rotate`, `plate.arrange`, `slice.start`, `toast`, `ui.open`. |
| `extensions` | For `exporter`: the file name endings it writes, without the dot (letters and digits). |
| `printer` | For `exporter`: `fdm` or `resin`, the print it writes. For `support`: `fdm`. |
| `translations` | Its own text in `de`, `fr` and `es`, keyed by the English text. |

### Params

Each param has a `type`: `number`, `int`, `bool`, `choice` (with `options`), `string` (optional
`maxLength`) or `color` (`#rrggbb`). Optional fields are `default`, `min`, `max`, `unit`, `label`,
`tip` and `advanced` (shown only with Advanced on). A param name is letters, digits and
underscores, and doesn't start with `_`.

Before every call the host checks the values:
- a missing value takes its default;
- numbers are brought within `min`..`max`, and `int` values are rounded;
- a wrong type or an unknown choice stops the slice with an error;
- values the manifest doesn't list are left out.

### Cards

`contributes.cards` entries:

| Field | Meaning |
|---|---|
| `id` | 1 to 64 characters, as for the plugin id. |
| `title` | The heading, in capitals like the app's own (`PAUSE AT HEIGHT`). |
| `where` | `settings`: the Plugins tab of the print settings, which shows when any plugin has a card. `object`: the right panel while preparing, after the model cards, as a card the person can fold and drag to another place or panel like the app's own; where it goes is remembered. `results`: the right panel with the sliced result. |
| `printer` | `fdm`, `resin` or `both`. |
| `params` | The params it shows as rows. They look and behave like the built-in settings: search, Advanced, and back to the preset's value. |
| `dynamic` | Its items come from `hs_event` (needs `ui.card`). |
| `selection` | For a dynamic card: it is also told when the selected models change. |

A plugin that runs while slicing gets a **Use** switch at the top of its card. It is off until
the person turns it on. The values of a `params` card belong to the print wherever the card is,
so presets and projects keep them.

### Menu items and toolbar buttons

`contributes.menu` entries (need `ui.menu`):

| Field | Meaning |
|---|---|
| `id` | 1 to 64 characters, as for the plugin id. Sent as the event's `target`. |
| `label` | The menu text. |
| `menu` | `Plugins` (default: under the plugin's name in the Plugins menu), `Add` or `Calibrate`. |

`contributes.toolbar` entries (need `ui.toolbar`) go below the plate's own toolbar buttons:

| Field | Meaning |
|---|---|
| `id` | As for a menu item. |
| `icon` | One of the app's icons: `move`, `rotate`, `scale`, `lay-flat`, `cut`, `support`, `drain`, `measure`, `paint`, `arrange`, `orient`, `plus`, `eye`, `trash`, `home`, `layers`, `close`, `undo`. Or a small SVG drawing (at most 8 KiB, starting with `<`); its filled shapes are drawn as outlines. |
| `tip` | The text shown when the pointer rests on the button. |

### Plate tools

`contributes.tools` entries (need `ui.tool`) are tools for the plate, like Move or Paint: a
button below the plate's own tools, and while it is on, the plugin hears what the person does
on the plate (see [Plate tools and drawing on the plate](#plate-tools-and-drawing-on-the-plate)).

| Field | Meaning |
|---|---|
| `id`, `icon`, `tip` | As for a toolbar button. |
| `drag` | `true` to get `drag` events while the primary button is held. The view then doesn't turn while dragging on a model, so the plugin can draw with it. Default `false`. |

## Events (`hs_event`)

A dynamic card, a menu item and a toolbar button talk to the plugin through `hs_event`. Each
event starts a fresh instance, as `hs_run` does, with the light budget. It runs while the window
waits, so answer quickly. The event is JSON:

```json
{"type": "change", "card": "main", "target": "height", "value": 12.5,
 "values": {"height": 12.5, "twice": false}, "state": {"count": 3},
 "params": {"height": 10, "command": "M600"},
 "context": {"printer": "fdm", "stage": "prepare", "objects": 2, "sliced": false,
             "selection": [{"id": 7, "name": "Cube", "size": [20, 20, 20]}]}}
```

| Field | Meaning |
|---|---|
| `type` | `open` (a dynamic card is shown for the first time), `click` (a button, menu item or toolbar button), `change` (a field of the card), `selection` (the selected models changed, for cards with `"selection": true`), `tool`, `pick` and `drag` (a plate tool, see below). |
| `card` | The card's id, or `null` for a menu item or toolbar button. |
| `target` | The id of the button, field, menu item or toolbar button. |
| `value` | The field's new value for `change`. |
| `values` | Every field of the card as the person left it. |
| `state` | What the card's last answer asked to keep (`null` at first). |
| `params` | The plugin's values in the current print, checked. |
| `context` | What is on the plate: printer kind, `prepare` or `preview`, the selected models with their size in mm, `pose` (see plate tools) and `data` (what this plugin keeps on each, see `object.data.set`), the number of models, and whether there is a sliced result. |

The answer is JSON; every field is optional:

```json
{"items": [...], "state": {"count": 4}, "message": "Saved.", "commands": [...],
 "overlay": {...}, "highlight": [...]}
```

- `items`: what the card shows now (see below). Without it, the card keeps its items.
- `state`: kept for the card and given back with its next event, at most 4 MiB.
- `message`: a line below the card's items; after a menu item or button, a short note.
- `commands`: app commands to run (see [Commands](#commands)).
- `overlay` and `highlight`: what the plugin draws on the plate (see
  [Plate tools and drawing on the plate](#plate-tools-and-drawing-on-the-plate)).

A failed event shows its error at the top of the card (or as a note, for a menu item), and the
card keeps its items.

### Items

| `type` | Fields | Shows |
|---|---|---|
| `heading` | `text` | A line in bold. |
| `text` | `text` | Plain text that wraps. |
| `separator` | | A thin line. |
| `button` | `id`, `label`, `enabled` | A button; a click sends `click`. |
| `number`, `int` | `id`, `label`, `value`, `min`, `max`, `step`, `unit` | A number to drag or type; sends `change` when the person lets go. |
| `bool` | `id`, `label`, `value` | A switch. |
| `choice` | `id`, `label`, `options`, `value` | A list to pick from. |
| `string` | `id`, `label`, `value`, `multiline` | A text field; sends `change` when the person leaves it. |
| `row` | `items` | Its items side by side. |
| `group` | `label`, `items`, `open` | Its items under a heading that folds. |

A field without `value` keeps what the person left in it. At most 500 items and 6 levels of
`row` and `group`; items of another type, or without the `id` they need, are left out. The text
of items goes through the plugin's `translations`.

### Plate tools and drawing on the plate

While a plugin's plate tool is on (the person clicked its button), the plate view sends it:

| `type` | When | `value` |
|---|---|---|
| `tool` | The tool was turned on, or left (another tool or Escape) | `true` or `false` |
| `pick` | A click on the plate | what is under the pointer, below |
| `drag` | The primary button held and moved, for a tool with `"drag": true`; `phase` is `start`, `move` (at most 30 a second) or `end` | what is under the pointer, with `phase` |

`target` is the tool's id and `card` is `null`. What is under the pointer:

```json
{"object": 7, "point": [112.5, 98.2, 14.0], "normal": [0, 0, -1], "face": 1203,
 "ray": {"from": [...], "dir": [...]}, "button": "primary",
 "modifiers": {"shift": false, "ctrl": false, "alt": false}, "phase": "move"}
```

`pose` is the model's placement, 16 numbers column by column (its own coordinates to the
plate's), and `data` what the plugin keeps on it (`object.data.set`): with them a tool can
store points in the model's own coordinates, so they move with it. `point` and `normal` are in
mm on the plate, Z up. `face` is the number of the model's
triangle that was hit, counted in the model as loaded, so it stays the same when the model is
moved or turned. A tool's `state` is kept like a card's while it is on, and starts as `null`
each time it is turned on. Off the models, `object`, `normal`, `face`, `pose` and `data` are `null` and `point` is where
the pointer meets the plate (or `null` above the horizon). `ctrl` is Cmd on a Mac.

Any answer may draw on the plate. What it draws stays until the plugin's next `overlay` or
`highlight` replaces it; `null` clears it. Both are checked, and anything wrong refuses that
part of the answer and shows why in a note.

`overlay`, in mm on the plate; colours are `#rrggbb` or `#rrggbbaa`:

| Field | Each entry | Limit |
|---|---|---|
| `lines` | `points` (at least two), `color`, `closed` | 200,000 points in all |
| `points` | `at`, `color`, `size` (screen pixels, 1 to 30, default 5) | 10,000 |
| `labels` | `at`, `text` (one line, up to 200 characters) | 200 |
| `arrows` | `from`, `to`, `color` | 10,000 |
| `meshes` | `vertices`, `triangles` (as for `object.add`), `color` (see-through when its alpha is below `ff`) | 100,000 triangles in all |

`highlight` paints faces of models: `[{"object": 7, "faces": [12, 13, 14], "tone": "bad"}]`.
`tone` is `bad` (red), `warn` (amber) or `info` (blue, the default); faces the model doesn't
have are left out, at most 2 million in all. A highlight goes away when its model is changed
into another shape (cut, simplified, replaced), but follows it when it is moved or turned.
Nothing is drawn in the sliced preview.

## Commands

An answer's `commands` run in order, and only those in the manifest's `commandAllowlist` (which
needs the `commands` permission). The person sees the list when installing the plugin. If one
command is wrong or not allowed, none run. The commands of one answer that change the plate are
one step of Undo. An answer to a `selection` event may not hold commands.

| Command | Fields | Does |
|---|---|---|
| `setting.set` | `key`, `value` | Sets one print setting of the current print, by its saved name (as in a preset file: `layer_height`, `infill_density`, ...). The value must have the setting's type. |
| `plugin.params.set` | `values` | Sets some of the plugin's own values in the print. |
| `object.add` | `name`, `mesh` | Adds a model to the plate: `{"vertices": [[x, y, z], ...], "triangles": [[a, b, c], ...]}` in mm, up to 2 million triangles. |
| `object.select` | `ids` | Selects these models (ids from `context.selection`). |
| `object.data.set` | `id`, `data` | Keeps `data` (any JSON, at most 1 MiB) on the model for this plugin; `null` takes it away. It is saved in projects, comes back in `context.selection` and goes to a support plugin with the model. Undo takes it back. |
| `object.rotate` | `id`, `quat` | Turns the model by the rotation `[x, y, z, w]` (a quaternion; it is normalised) and sets it down on the plate again. |
| `plate.arrange` | | Arranges the plate. |
| `slice.start` | | Slices the plate when nothing else is running. |
| `toast` | `text`, `kind` | Shows a note: `kind` is `info` (default), `warn` or `bad`. |
| `ui.open` | `what` | Opens a window: `printer`, `material`, `note`, `mixes`, `lists`, `shortcuts`, `about` or `plugins`. |

At most 64 commands in one answer. No command reads or writes a file, changes the person's
preferences or touches another plugin.

## Kind `gcode`

The host runs it after the G-code is written, before the file is saved or sent. The preview
and the print time come from the slicer, not from the changed file.

**`layers` mode** (the default) cuts the file into blocks, and the blocks run side by side:
- the **start** block: the header and the start G-code;
- one block per **layer**, each beginning with the writer's `;LAYER_CHANGE`;
- the **end** block: from `M73 P100 R0` on, with the end G-code.

The answers are put back together in order. Each call gets the block's text as `input` and
this `_context`:

```json
{"kind": "gcode", "mode": "layers", "block": "layer",
 "layer": {"index": 41, "count": 250, "z": 8.4, "height": 0.2, "prev_z": 8.2}}
```

For the start and end blocks, `block` is `"start"` or `"end"` and `layer` is `null`.

**`whole` mode** gets the whole file in one call (`"block": "whole"`), with the larger budget.
Use it only when a change needs to see more than one layer at a time.

The answer is the new text, UTF-8. A plugin that hands its input back unchanged leaves the file
exactly as it was.

## Kind `fdm-layers`

The host runs it after the layers are planned (and after Z contouring), before the G-code is
written: once per layer, the layers side by side. The `input` is the layer's lines as JSON:

```json
{"index": 41, "count": 250, "z": 8.4, "height": 0.2,
 "objects": [
   {"islands": [{"walls": [[{"feature": "outer-wall", "closed": true, "width": 0.42, "flow": 1.0,
                             "pts": [[100.0, 100.0], [120.0, 100.0], [120.0, 120.0]]}],
                           [...]],
                 "thin": [...], "fill": [...], "ironing": [...]}],
    "support": [...]}]}
```

- `objects` holds the models on that layer, `islands` the separate parts of a model's layer.
  `walls` is a list per depth: the outer wall first, then each wall further in.
- A path's `feature` is one of `outer-wall`, `inner-wall`, `overhang-wall`, `gap-fill`,
  `sparse-infill`, `solid-infill`, `top-surface`, `bottom-surface`, `bridge`, `ironing`,
  `support`, `support-interface`. `width` is the line width in mm, `flow` multiplies the
  plastic (1 is as planned), `pts` are the points in mm on the plate.
- `_context` is `{"kind": "fdm-layers", "layer": {"index", "count", "z", "height", "prev_z"}}`.

The answer has the same shape. Paths may be changed, added, taken away or moved between lists,
but the number of objects and of islands must stay as it was (an island carries more than its
lines). A list left out of the answer stays as it was. The slicer's own marks on a path
(slower speeds over overhangs, painted seams, Z contouring) stay when the path keeps its number
of points; otherwise they are dropped. A path with fewer than 2 points (3 when closed) is left
out; a width outside 0.01 to 10 mm, a flow outside 0 to 10 or more than 5 million points in a
layer stops the slice with an error. Raft, skirt and brim are not given to plugins.

The preview shows the changed lines, and the print time follows them.

## Kind `resin-layers`

The host runs it after a resin print is sliced, once per layer, the layers side by side. The
`input` is the layer's figures:

```json
{"index": 12, "count": 400, "z": 0.65, "area_mm2": 1820.5, "islands": 0, "bottom": false,
 "exposure_s": 2.5, "lift_mm": 5.0, "lift_speed": 60.0, "wait_s": 0.5}
```

`islands` counts the parts that start in mid-air on that layer, `bottom` says whether it is
one of the bottom layers. `lift_mm` and `lift_speed` (mm/min) are the first part of the lift,
`wait_s` the rest before the light comes on. The answer is a JSON object with any of
`exposure_s` (0 to 600 s), `lift_mm` (0 to 100), `lift_speed` (1 to 2000) and `wait_s` (0 to
600); a value left out stays as it was. Several plugins run in turn, each seeing what the one
before it left.

The exposure goes into every file format that stores one per layer (`.ctb`, `.goo`, Anycubic,
the PNG zip's manifest). The rest goes into `.ctb` and `.goo`, the lift into `.goo` and Anycubic
files; other formats use the print's own values, and the slice says so under WORTH CHECKING.
The print time follows the changes.

## Kinds `generator` and `mesh-tool`

A **generator** makes a model: its `hs_run` gets an empty `input` and its values, and answers
with a model. A **mesh tool** changes the selected model: its `input` is that model, and it
answers with the changed one, in the same coordinates (the model's own, before it is moved or
turned on the plate).

Models go both ways in a small binary form, all numbers little-endian:

```text
"HSM1"                       4 bytes
vertex count, triangle count u32 each
the vertices                 f32 x, y, z each, in mm
the triangles                u32 a, b, c each: numbers of vertices, counter-clockwise seen from outside
```

The host checks every number: at most 6 million vertices and 4 million triangles, every
vertex within 100 m, every triangle naming vertices that exist. A model that isn't closed is
still used; the MODEL card then shows what is wrong, and Repair is there.

Where they show:
- A generator is in the **Add** menu under its name (`Name…` when it has values), unless it
  lists menu items of its own. A mesh tool is in the right-click menu of a model and in the
  **Plugins** menu; when it lists menu items, they all show in the right-click menu too.
- A plugin with values asks for them in a small dialog first, and remembers them for the rest
  of the session.
- It runs in the background, like slicing, with the larger budget. The new model is placed on
  the plate like an imported one; the changed model keeps its place. Either is one step of Undo.
- `_context` is `{"kind": "generator" or "mesh-tool", "target": "<menu item or button id, or run>",
  "printer": "fdm" or "resin", "bed": [x, y, height]}`, so one plugin can offer several models
  through its menu items.

`--plugin-run` with a generator adds its model before anything else happens, and with a mesh
tool changes every model on the plate, so both can be tried without the window:
`hybridslicer --empty --plugin-run stair_steps.wasm --plugin-params '{"steps": 3}' --export out.gcode`.

## Kind `exporter`

A file format. The host writes the file the plugin describes; the plugin never opens one.

**Filament** (`"printer": "fdm"`): one call gets the finished G-code as `input` and answers
with the file's bytes. `_context` is `{"kind": "exporter", "printer": "fdm", "phase": "file",
"name": "<model name>"}`. In the window its formats are offered in **Save G-code…**: a name
ending in one of its `extensions` saves in that format.

**Resin** (`"printer": "resin"`) works in two phases, so a print with thousands of large
layers never has to pass through one call:

1. **`layer`**, once per layer, side by side: `input` is the layer's picture, 8-bit grey,
   `width × height` bytes, row by row from the top, as the printer's screen shows it (mirroring
   already done). `_context` holds `phase: "layer"`, `width`, `height`, `count` and `layer`:
   `{"index", "z", "area_mm2", "exposure_s", "lift_mm", "lift_speed", "wait_s", "bottom"}`. The
   answer is the encoded layer, in whatever form the format wants.
2. **`file`**, once: `input` is `"HSF1"`, a u32 length and the header JSON, then a u32 count
   (1) and the thumbnail blob (u32 length, then RGB bytes; empty without a thumbnail). All
   numbers are little-endian. The header holds the print: `name`, `printer` (`name`, `width`,
   `height`, `size_mm`, `height_mm`, `mirror`), `anti_alias`, `layer_height`, `bottom_layers`,
   `exposure_s`, `bottom_exposure_s`, `total_time_s`, `volume_ml`, `thumbnail` (`width`,
   `height` or `null`), `layers` (each as in the layer phase) and `layer_sizes`, the size of
   each encoded layer. The answer is a **recipe** for the file:

   ```text
   "HSR1", u32 count of parts, then each part:
     u8 0, u32 n, n bytes     bytes of the plugin's own
     u8 1, u32 k              the encoded layer k (from 0)
   ```

   With the sizes known, a format can write layer tables and offsets before the layers. The
   host checks the recipe and writes the file.

In the window, resin formats are in the list under SAVE IT, after the built-in ones. On the
command line, `--export file.<ending>` uses an installed plugin (or the one given to
`--plugin-run`) when its `extensions` hold that ending:
`hybridslicer --resin --plugin-run png_stack.wasm model.stl --export print.tar`.

## Kind `support`

A support type of its own: the plugin builds the supports of each model, and HybridSlicer
prints them. Installed, it shows in **Support type** (the Support tab) under its name; picking
it sets `support` to `Plugin` and `support_plugin` to its id in the print settings. Its
cards with `"where": "settings"` show on the Support tab while it is picked, and its values
are kept with the print like any plugin's. A support plugin needs `"printer": "fdm"`: resin
prints place their supports differently and don't take support plugins yet.

It is called once per model, before the layers are planned. `input` is:

```text
"HSS1", u32 header length, the header JSON, u32 count (1),
then the model: u32 length, then the model as HSM1          (all little-endian)
```

The model is where it prints, in mm on the plate, Z up, standing on Z 0. The header holds
`object` (`index`, `name`, `triangles`), `printer` (`"fdm"`), `bed` (`[x, y, height]`),
`levels` (the top of every layer of the print, from the first up, so supports can follow
them), `layer_height`, `first_layer_height`, `nozzle` (of the support's tool), `line_width`,
`plate_only`, `xy_gap` (mm) and `z_gap_layers` (the print's support settings, for a plugin
that wants to follow them), `data`: what the plugin keeps on this model with
`object.data.set` (fins drawn by hand, for example), or `null`, and `pose`: where the model is,
16 numbers column by column from its own coordinates to the plate's (the model handed in is
already placed; `pose` puts points kept in its own coordinates where they now are). `_context` is `{"kind": "support"}`.

The answer is:

```text
"HSO1", u32 header length, the header JSON, u32 count (0 or 2), then each part with its
u32 length first: the supports as HSM1, and one role byte per support triangle
```

No parts means no supports for this model. Each triangle's role says how its piece prints:

| Role | Prints | For |
|---|---|---|
| 0, part | Like the model, with walls and infill, joined to it where they touch | fins, ribs, anything meant to stay fused to the part until cut off |
| 1, support | With the support pattern at the support spacing, in the support filament | towers, pillars, blocks |
| 2, interface | Dense, with the interface pattern and filament | the layers just under the model |

Support and interface pieces are cut away where the model is, and interface wins where the
two overlap. A support piece only a line or two wide gets few lines or none, since it is
filled with the support pattern; make thin pieces part pieces. Pieces of each role are cut
into layers like a model, so each must be closed. The header may hold:

| Key | What | Shown |
|---|---|---|
| `warnings` | Up to 50 texts | Under WORTH CHECKING after slicing, and on the Support tab, with the model's name in front |
| `report` | Up to 50 texts saying what was built ("12 fins, 3 overhangs not reached") | On the Support tab |
| `marks` | Faces of the model handed in, each list with a tone: `[{"faces": [..], "tone": "warn"}]` | Painted on the model on the plate, as for `highlight` |

Other keys are ignored, so later versions can add to it.

**Before slicing**, while the plugin is the support type, HybridSlicer runs it in the
background for every model and shows its supports on the plate in the colour of their role,
with the marks and the report. It runs again when a model, the print settings or the plugin's
values change, once the person lets go of a model, and the supports already shown go away
until the new ones are there. Slicing afterwards uses the same answers.

The last 16 answers are kept for the session, by the plugin file, its values and the whole
input, so slicing again after changing something else doesn't run the plugin again. Built-in
supports are off while a plugin builds them; painted support enforcers still get built-in
supports. The SDKs build both forms: `@hs.support` in Python (`fn(mesh, job, params)` returning
`hs.Supports()` with `.add(mesh, hs.SUPPORT)`, `.warn(text)`, `.tell(text)` for the report and
`.mark(faces, "warn")`), and `support_plugin!` in Rust (`fn(Mesh, &SupportJob, &Params) ->
Result<Supports, String>`, with the same `add`, `tell` and `mark`).
`plugins/examples/pillars` is a small one in Python: square pillars under every overhang.
`plugins/support-fins` is a full one: it runs Support Fins' JavaScript engine in V8 from
Python, shows a report and marks before slicing, and has a plate tool that draws walls by hand
and keeps them on the model (`pose`, `object.data.set`).
`--plugin-run` with a support plugin picks it as the support type:
`hybridslicer --plugin-run pillars.hsplugin model.stl --export out.gcode`.

## Writing a plugin in Rust

`plugins/template` is the place to start: a G-code plugin with two values and a card, ready to
copy, rename and build with its `build.sh`. `plugins/sdk` is the `hybridslicer-plugin` crate.
It writes the exports and the manifest section for you. `plugins/examples/pause-at-height` is a
complete plugin:

```rust
//! Pause at height: puts a pause command in front of the first layer at or above a height.
use hybridslicer_plugin::{gcode_plugin, GcodeLayer, Params};

gcode_plugin!(manifest = "../manifest.json", run = run);

fn run(layer: &GcodeLayer, gcode: &str, p: &Params) -> Result<String, String> {
    let height = p.number("height")?;
    if layer.first_at_or_above(height) {
        let command = p.choice("command")?;
        return Ok(format!("; Pause at {height:.2} mm (Pause at height plugin)\n{command}\n{gcode}"));
    }
    Ok(gcode.to_owned())
}
```

Build and check it:

```sh
rustup target add wasm32-unknown-unknown
cd plugins/examples/pause-at-height
cargo build --release --target wasm32-unknown-unknown
hybridslicer --plugin-check target/wasm32-unknown-unknown/release/pause_at_height.wasm
```

When a cargo or rustc other than rustup's comes first on the PATH (a system package), the build
says it can't find `core` for the target. Then name rustup's compiler:
`RUSTC=~/.rustup/toolchains/<toolchain>/bin/rustc cargo build ...`, for the toolchain the target
was added to.

The example's `build.sh` builds it and copies it to `tests/fixtures/plugins`, where a slicer
test checks that it pauses once, at the right layer, and changes nothing else.

`std` is fine on `wasm32-unknown-unknown` as long as the plugin never reaches for files, the
clock or the network. Any language that builds a core WebAssembly module works (C, Zig,
AssemblyScript, WebAssembly text), as long as it exports what ABI 1 asks for.

`run` returning `Err` makes `hs_run` return -3, and the slice stops with "it stopped with error
code -3". With `api: 2` and `progress`, write the reason to the log with `hs_log` first.

For the JSON kinds (`fdm-layers`, `resin-layers`), `json_plugin!(manifest = ..., run = run)`
gives `run` the input as a `serde_json::Value` and sends back the `Value` it returns. See
`plugins/examples/feature-flow` (more or less plastic for one kind of line) and
`plugins/examples/big-layer-care` (slower lifts after big resin layers); both are built into
`tests/fixtures/plugins` by their `build.sh` and tested by the slicer.

For models, `generator_plugin!(manifest = ..., run = run)` gives `run` the values and takes a
`Mesh` back, and `mesh_tool_plugin!(manifest = ..., run = run)` gives `run` the model and the
values. `Mesh` holds `vertices` and `triangles` and reads and writes the `HSM1` form. See
`plugins/examples/stair-steps` and `plugins/examples/subdivide`.

For file formats, `exporter_plugin!(manifest = ..., run = run)` gives `run` the input bytes
and the values with `_context`. For resin, `ExportFile::from_bytes` reads the `file` phase's
input and `Recipe` builds its answer (`bytes`, `layer`, `finish`). See
`plugins/examples/numbered-gcode` (line numbers and checksums for serial printing) and
`plugins/examples/png-stack` (each layer a PNG in a tar file).

For cards, menu items and buttons, `ui_plugin!(manifest = ..., event = event)` makes a plugin
of kind `ui`, and `event_handler!(event)` adds `hs_event` to a G-code plugin. `event` gets the
event JSON and returns the answer JSON. `plugins/examples/cube-maker` is a complete `ui` plugin:
a card beside the model with a size and an **Add cube** button, which lists the selected models,
and an item in the Add menu. Each adds a cube with `object.add`.

## Trying a plugin from an AI agent (MCP)

`hybridslicer --mcp` (see "Use with AI agents" in the manual) offers an agent three ways in:

| Tool | Does |
|---|---|
| `plugin_check {path}` | checks a `.wasm` file, `.hsplugin` package or package folder without installing it; the same report as `--plugin-check` |
| `plugins_list` | the installed plugins, with each one's values, defaults and ranges, and the files that failed to load |
| `slice_filament` / `slice_resin` with `plugins` | slices with the listed plugins, without installing them |

`plugins` is a list of `{"path": "plugin.wasm"}` (or a `.hsplugin` package) or `{"id": "an.installed.plugin"}`, each with
optional `"params"`; missing values take their defaults. G-code and layer plugins change the
print. A file format plugin writes the file when `output_path` ends in one of its `extensions`
(without an `output_path` the file gets the first of them). The answer lists the plugins that
ran, with the values they were given. A plugin of a kind that doesn't fit the slice (a model
tool, a resin plugin in a filament slice) is refused with the reason, and so is an `id` that
isn't installed.

So an agent can write a plugin, build it, check it, slice a model with it and read the file
back, all in one loop:

```json
{"name": "slice_filament", "arguments": {
  "models": ["cube.stl"], "output_path": "/tmp/cube.gcode",
  "plugins": [{"path": "target/wasm32-unknown-unknown/release/pause_at_height.wasm", "params": {"height": 10}}]}}
```

Generators, model tools and `ui` plugins can't be run over MCP; try them with `--plugin-run`
and the window.

## For the people working on HybridSlicer

The host is `src/plugins/`:
- `manifest.rs`: reading and checking manifests and values;
- `sandbox.rs`: wasmi, the limits and the host imports;
- `process.rs`: plugins that run as programs of their own (protocol `hs-stdio/1`), and the
  Python they run with;
- `package.rs`: `.hsplugin` packages: listing, hashing, unpacking and placing them;
- `mod.rs`: loading, installing, removing, and choosing the plugins a print runs;
- `hooks/`: where plugins step into the slicers: `gcode.rs`, `layers.rs` (both layer kinds),
  `mesh.rs` (generators and model tools) and `export.rs` (file formats);
- `commands.rs`: what plugins may run.

The window side is `src/app/plugins.rs` and the Plugins tab in `src/app/settings.rs`; the MCP
tools are in `src/mcp/tools.rs`. Tests build their plugins from WebAssembly text
(`plugins::testing`), or use the examples built into `tests/fixtures/plugins`. A test in
`manifest.rs` keeps the schema's lists (kinds, permissions, commands, icons) in step with the
host and parses every example manifest and the templates'. The tests in `process.rs` start
real Python plugins (skipped when there is no `python3`); `cargo test -- --ignored native_sdk`
builds `plugins/examples/subdivide` as a program and checks it answers like its `.wasm`.
