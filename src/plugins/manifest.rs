//! A plugin's manifest: what it is called, what kind of work it does, the values it takes and
//! what it adds to the window. Every plugin carries one as JSON (see `docs/plugins.md`); this
//! reads it, checks it, and checks the values a print gives a plugin against it.

use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The ABI version this host speaks (`hs_abi_version`).
pub const ABI: u32 = 1;
/// The highest plugin API level this host offers. Level 2 adds the host imports.
pub const API: u32 = 2;
/// The longest manifest the host reads.
pub const MAX_MANIFEST: usize = 64 * 1024;

/// What a plugin does, which decides when it runs and what it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Changes the finished G-code of a filament print.
    Gcode,
    /// Changes the paths of each layer of a filament print before the G-code is written.
    FdmLayers,
    /// Changes each layer's exposure and lift of a resin print.
    ResinLayers,
    /// Makes a model from its values.
    Generator,
    /// Changes the selected model.
    MeshTool,
    /// Writes the print in a file format of its own.
    Exporter,
    /// Only adds cards, menu items or toolbar buttons.
    Ui,
    /// Builds the supports of each model: a support type of its own in the Supports list.
    Support,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Gcode => "G-code post-processor",
            Kind::FdmLayers => "Filament layer modifier",
            Kind::ResinLayers => "Resin layer modifier",
            Kind::Generator => "Model generator",
            Kind::MeshTool => "Model tool",
            Kind::Exporter => "File format",
            Kind::Ui => "Window extension",
            Kind::Support => "Support type",
        }
    }

    /// Whether it runs as part of slicing, and so has a "Use" switch per print.
    pub fn runs_in_slice(self) -> bool {
        matches!(self, Kind::Gcode | Kind::FdmLayers | Kind::ResinLayers)
    }
}

/// How a G-code plugin is handed the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GcodeMode {
    /// One call per layer (and one for the start block), run side by side.
    #[default]
    Layers,
    /// One call with the whole file.
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ParamType {
    Number,
    Int,
    Bool,
    Choice,
    String,
    Color,
}

/// One value a plugin takes, shown as a settings row.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Param {
    #[serde(rename = "type")]
    pub kind: ParamType,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub tip: String,
    #[serde(default)]
    pub advanced: bool,
    /// A heading for the rows from here on; read but not drawn yet.
    #[serde(default)]
    #[allow(dead_code)]
    pub section: String,
    #[serde(default, rename = "maxLength")]
    pub max_length: Option<usize>,
}

impl Param {
    /// The value the row starts with: the manifest's default, else the plainest value of its type.
    pub fn default_value(&self) -> Value {
        if let Some(v) = &self.default {
            return v.clone();
        }
        match self.kind {
            ParamType::Number => Value::from(self.min.unwrap_or(0.0).max(0.0).min(self.max.unwrap_or(f64::MAX))),
            ParamType::Int => Value::from(self.min.unwrap_or(0.0).max(0.0).min(self.max.unwrap_or(f64::MAX)).round() as i64),
            ParamType::Bool => Value::Bool(false),
            ParamType::Choice => Value::String(self.options.first().cloned().unwrap_or_default()),
            ParamType::String => Value::String(String::new()),
            ParamType::Color => Value::String("#ffffff".into()),
        }
    }

    /// Checks one value and brings numbers into range. `None` means the value is wrong.
    pub fn check(&self, v: &Value) -> Option<Value> {
        let clamp = |x: f64| x.max(self.min.unwrap_or(f64::MIN)).min(self.max.unwrap_or(f64::MAX));
        match self.kind {
            ParamType::Number => v.as_f64().filter(|x| x.is_finite()).map(|x| Value::from(clamp(x))),
            ParamType::Int => v.as_f64().filter(|x| x.is_finite()).map(|x| Value::from(clamp(x.round()).round() as i64)),
            ParamType::Bool => v.as_bool().map(Value::Bool),
            ParamType::Choice => v.as_str().filter(|s| self.options.iter().any(|o| o == s)).map(|s| Value::String(s.into())),
            ParamType::String => v.as_str().filter(|s| self.max_length.is_none_or(|n| s.chars().count() <= n)).map(|s| Value::String(s.into())),
            ParamType::Color => v.as_str().filter(|s| is_colour(s)).map(|s| Value::String(s.to_ascii_lowercase())),
        }
    }
}

fn is_colour(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// The params in the order the manifest lists them, which is the order of the rows.
#[derive(Clone, Debug, Default)]
pub struct Params(pub Vec<(String, Param)>);

impl Params {
    pub fn get(&self, name: &str) -> Option<&Param> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, p)| p)
    }
}

impl<'de> Deserialize<'de> for Params {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Ordered;
        impl<'de> serde::de::Visitor<'de> for Ordered {
            type Value = Params;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object of params")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Params, A::Error> {
                let mut out = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, Param>()? {
                    if out.iter().any(|(n, _): &(String, Param)| *n == k) {
                        return Err(serde::de::Error::custom(format!("the param {k} is listed twice")));
                    }
                    out.push((k, v));
                }
                Ok(Params(out))
            }
        }
        d.deserialize_map(Ordered)
    }
}

/// Where a card goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// The left panel, after the print settings.
    #[default]
    Settings,
    /// The right panel while preparing, after the model tools.
    Object,
    /// The right panel with the sliced result.
    Results,
}

/// Which kind of printer a card shows for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Printer {
    Fdm,
    Resin,
    #[default]
    Both,
}

impl Printer {
    pub fn shows(self, resin: bool) -> bool {
        match self {
            Printer::Both => true,
            Printer::Fdm => !resin,
            Printer::Resin => resin,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub id: String,
    pub title: String,
    #[serde(default, rename = "where")]
    pub place: Place,
    #[serde(default)]
    pub printer: Printer,
    /// The params it shows as rows, drawn by the host.
    #[serde(default)]
    pub params: Vec<String>,
    /// Its items come from the plugin's `hs_event`.
    #[serde(default)]
    pub dynamic: bool,
    /// A dynamic card that is also told when the selected models change.
    #[serde(default)]
    pub selection: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    /// `Plugins` (the default), `Add` or `Calibrate`.
    #[serde(default = "plugins_menu")]
    pub menu: String,
}

fn plugins_menu() -> String {
    "Plugins".into()
}

/// The names of the app's own icons a toolbar button may use.
pub const ICONS: &[&str] = &["move", "rotate", "scale", "lay-flat", "cut", "support", "drain", "measure", "paint", "arrange", "orient", "plus", "eye", "trash", "home", "layers", "close", "undo"];
/// The largest SVG drawing a toolbar button may bring.
pub const MAX_ICON_SVG: usize = 8 * 1024;

/// A button on the plate's toolbar, below the built-in ones.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolbarButton {
    pub id: String,
    /// One of [`ICONS`], or a small SVG drawing whose filled shapes are drawn as outlines.
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub tip: String,
}

/// A tool for the plate view, among the model tools. While it is on, clicks on the plate go
/// to the plugin as `pick` events, and with `drag` also `drag` events.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlateTool {
    pub id: String,
    /// One of [`ICONS`], or a small SVG drawing, as for toolbar buttons.
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub tip: String,
    #[serde(default)]
    pub drag: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contributions {
    #[serde(default)]
    pub cards: Vec<Card>,
    #[serde(default)]
    pub menu: Vec<MenuItem>,
    #[serde(default)]
    pub toolbar: Vec<ToolbarButton>,
    #[serde(default)]
    pub tools: Vec<PlateTool>,
}

/// How a plugin's code runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeKind {
    /// A WebAssembly module in the sandbox (`sandbox.rs`).
    #[default]
    Wasm,
    /// A program built for this computer, started as its own process (`process.rs`).
    Native,
    /// A Python script, run by the Python the person picked in Preferences.
    Python,
}

impl RuntimeKind {
    pub fn label(self) -> &'static str {
        match self {
            RuntimeKind::Wasm => "WebAssembly (sandboxed)",
            RuntimeKind::Native => "Program for this computer",
            RuntimeKind::Python => "Python script",
        }
    }

    /// Whether the plugin runs outside the sandbox, with the person's own rights.
    pub fn trusted(self) -> bool {
        self != RuntimeKind::Wasm
    }
}

/// `runtime` in the manifest of a plugin package (`.hsplugin`): what to run, and how.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    #[serde(rename = "type", default)]
    pub kind: RuntimeKind,
    /// The file to run, relative to the package: one path, or for `native` one path per system
    /// (`linux-x86_64`, `windows-x86_64`, `macos-aarch64`, ...).
    #[serde(default)]
    pub entry: Value,
    /// For `python`: the versions it needs, like `>=3.9`.
    #[serde(default)]
    pub python: String,
}

/// The system names a native plugin lists its programs under.
pub const SYSTEMS: &[&str] = &["linux-x86_64", "linux-aarch64", "windows-x86_64", "windows-aarch64", "macos-x86_64", "macos-aarch64"];

/// This computer's name in [`SYSTEMS`].
pub fn this_system() -> String {
    let os = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };
    format!("{os}-{}", std::env::consts::ARCH)
}

/// The longest a plugin running as its own program may ask to work on one job, in seconds.
pub const MAX_TIME: u64 = 1800;

impl Runtime {
    /// The file to run on this computer, relative to the package.
    pub fn entry_here(&self) -> Result<String, String> {
        match (&self.kind, &self.entry) {
            (RuntimeKind::Native, Value::Object(m)) => {
                let here = this_system();
                m.get(&here).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| {
                    format!("The plugin has no program for this computer ({here}); it has one for {}.", m.keys().cloned().collect::<Vec<_>>().join(", "))
                })
            }
            (_, Value::String(s)) => Ok(s.clone()),
            _ => Err("The plugin's runtime needs an \"entry\": the file to run.".into()),
        }
    }

    fn check(&self) -> Result<(), String> {
        let paths: Vec<&str> = match (&self.kind, &self.entry) {
            (RuntimeKind::Native, Value::Object(m)) => {
                if m.is_empty() {
                    return Err("A native plugin's \"entry\" must name at least one program.".into());
                }
                for k in m.keys() {
                    if !SYSTEMS.contains(&k.as_str()) {
                        return Err(format!("A native plugin's \"entry\" lists {k:?}; the systems are {}.", SYSTEMS.join(", ")));
                    }
                }
                m.values().map(|v| v.as_str().ok_or("Each program in \"entry\" must be a path.".to_string())).collect::<Result<_, _>>()?
            }
            (RuntimeKind::Native, Value::String(_)) => return Err("A native plugin's \"entry\" must name its program per system, like {\"linux-x86_64\": \"bin/plugin\"}.".into()),
            (_, Value::String(s)) => vec![s.as_str()],
            (RuntimeKind::Wasm, Value::Null) => vec![],
            _ => return Err("The plugin's runtime needs an \"entry\": the file to run.".into()),
        };
        for p in paths {
            if !is_package_path(p) {
                return Err(format!("The entry {p:?} must be a path inside the package, like bin/plugin or main.py."));
            }
        }
        if self.kind == RuntimeKind::Python && !self.python.is_empty() {
            version_fits(&self.python, "3.0.0")?;
        }
        if self.kind != RuntimeKind::Python && !self.python.is_empty() {
            return Err("Only a Python plugin's runtime names a \"python\" version.".into());
        }
        Ok(())
    }
}

/// A relative path of a file in a package: parts of letters, digits, `.`, `_`, `-` and spaces,
/// joined by `/`, none of them `.` or `..`.
pub fn is_package_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 512
        && p.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ')))
}

/// What a plugin may do beyond its own work. The person agrees to these when installing it.
pub const PERMISSIONS: &[&str] = &["progress", "settings", "commands", "ui.card", "ui.menu", "ui.toolbar", "ui.tool"];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default = "one")]
    pub abi: u32,
    #[serde(default = "one")]
    pub api: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// The HybridSlicer versions it works with, like `>=0.33.0`.
    #[serde(default)]
    pub hybridslicer: String,
    pub kind: Kind,
    #[serde(default)]
    pub mode: GcodeMode,
    #[serde(default)]
    pub params: Params,
    #[serde(default)]
    pub contributes: Contributions,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default, rename = "commandAllowlist")]
    pub command_allowlist: Vec<String>,
    /// File name endings an exporter writes, without the dot.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// For an exporter: which printer's print it writes, `fdm` or `resin`. For a support plugin: `fdm`.
    #[serde(default)]
    pub printer: Printer,
    /// How its code runs. Left out: a WebAssembly module in the sandbox.
    #[serde(default)]
    pub runtime: Runtime,
    /// For a plugin that runs as its own program: the most seconds one job may take, when it
    /// needs more than the usual 300.
    #[serde(default)]
    pub time: Option<u64>,
    /// Its own text in other languages, keyed by language and then by the English text.
    #[serde(default)]
    pub translations: BTreeMap<String, BTreeMap<String, String>>,
    /// Where editors find `docs/plugin-manifest.schema.json`; the host doesn't use it.
    #[serde(default, rename = "$schema")]
    #[allow(dead_code)]
    pub schema: String,
}

fn one() -> u32 {
    1
}

impl Manifest {
    /// Reads and checks a manifest.
    pub fn parse(text: &[u8]) -> Result<Manifest, String> {
        if text.len() > MAX_MANIFEST {
            return Err(format!("The manifest is longer than {} KiB.", MAX_MANIFEST / 1024));
        }
        let m: Manifest = serde_json::from_slice(text).map_err(|e| format!("The manifest can't be read: {e}"))?;
        m.check()?;
        Ok(m)
    }

    fn check(&self) -> Result<(), String> {
        if self.abi != ABI {
            return Err(format!("The plugin is made for plugin ABI {}, and this HybridSlicer speaks ABI {ABI}.", self.abi));
        }
        if self.api == 0 || self.api > API {
            return Err(format!("The plugin needs plugin API level {}, and this HybridSlicer offers up to {API}.", self.api));
        }
        if !is_id(&self.id) {
            return Err("The plugin id must be 1 to 64 letters, digits, dots, dashes or underscores.".into());
        }
        check_label("name", &self.name)?;
        if self.version.is_empty() || self.version.len() > 32 {
            return Err("The plugin needs a version of at most 32 characters.".into());
        }
        if !self.hybridslicer.is_empty() && !version_fits(&self.hybridslicer, env!("CARGO_PKG_VERSION"))? {
            return Err(format!("The plugin needs HybridSlicer {}; this is {}.", self.hybridslicer, env!("CARGO_PKG_VERSION")));
        }
        for (name, p) in &self.params.0 {
            check_param(name, p)?;
        }
        for c in &self.contributes.cards {
            if !is_id(&c.id) {
                return Err(format!("The card id {:?} must be 1 to 64 letters, digits, dots, dashes or underscores.", c.id));
            }
            check_label("card title", &c.title)?;
            for p in &c.params {
                if self.params.get(p).is_none() {
                    return Err(format!("The card {} shows the param {p}, which the manifest doesn't list.", c.id));
                }
            }
            if c.dynamic {
                self.needs("ui.card", "a card whose items come from the plugin")?;
            }
        }
        for m in &self.contributes.menu {
            if !is_id(&m.id) {
                return Err(format!("The menu item id {:?} must be 1 to 64 letters, digits, dots, dashes or underscores.", m.id));
            }
            check_label("menu label", &m.label)?;
            if !["Plugins", "Add", "Calibrate"].contains(&m.menu.as_str()) {
                return Err(format!("The menu item {} goes into {:?}; it can go into Plugins, Add or Calibrate.", m.id, m.menu));
            }
        }
        for b in &self.contributes.toolbar {
            if !is_id(&b.id) {
                return Err(format!("The toolbar button id {:?} must be 1 to 64 letters, digits, dots, dashes or underscores.", b.id));
            }
            let svg = b.icon.trim_start().starts_with('<');
            if svg && b.icon.len() > MAX_ICON_SVG {
                return Err(format!("The icon of the toolbar button {} is larger than 8 KiB.", b.id));
            }
            if !svg && !b.icon.is_empty() && !ICONS.contains(&b.icon.as_str()) {
                return Err(format!("The toolbar button {} has the icon {:?}; use one of {} or a small SVG drawing.", b.id, b.icon, ICONS.join(", ")));
            }
        }
        for t in &self.contributes.tools {
            if !is_id(&t.id) {
                return Err(format!("The tool id {:?} must be 1 to 64 letters, digits, dots, dashes or underscores.", t.id));
            }
            let svg = t.icon.trim_start().starts_with('<');
            if svg && t.icon.len() > MAX_ICON_SVG {
                return Err(format!("The icon of the tool {} is larger than 8 KiB.", t.id));
            }
            if !svg && !t.icon.is_empty() && !ICONS.contains(&t.icon.as_str()) {
                return Err(format!("The tool {} has the icon {:?}; use one of {} or a small SVG drawing.", t.id, t.icon, ICONS.join(", ")));
            }
        }
        if !self.contributes.tools.is_empty() {
            self.needs("ui.tool", "plate tools")?;
        }
        for c in &self.contributes.cards {
            if c.selection && !c.dynamic {
                return Err(format!("The card {} asks for selection events, which only a dynamic card gets.", c.id));
            }
        }
        if !self.contributes.menu.is_empty() && !matches!(self.kind, Kind::Generator | Kind::MeshTool) {
            self.needs("ui.menu", "menu items")?;
        }
        if !self.contributes.toolbar.is_empty() && !matches!(self.kind, Kind::Generator | Kind::MeshTool) {
            self.needs("ui.toolbar", "toolbar buttons")?;
        }
        for p in &self.permissions {
            if !PERMISSIONS.contains(&p.as_str()) {
                return Err(format!("The permission {p:?} doesn't exist. Plugins may ask for: {}.", PERMISSIONS.join(", ")));
            }
        }
        if !self.command_allowlist.is_empty() {
            self.needs("commands", "running commands")?;
        }
        for c in &self.command_allowlist {
            if !super::commands::ALLOWED.contains(&c.as_str()) {
                return Err(format!("The plugin asks to run {c:?}, which plugins can't run. They may run: {}.", super::commands::ALLOWED.join(", ")));
            }
        }
        self.runtime.check()?;
        if let Some(t) = self.time {
            if !self.runtime.kind.trusted() {
                return Err("Only a plugin that runs as its own program may ask for more \"time\"; WebAssembly plugins have fixed limits.".into());
            }
            if t == 0 || t > MAX_TIME {
                return Err(format!("The plugin asks for {t} seconds; it may ask for 1 to {MAX_TIME}."));
            }
        }
        if self.kind == Kind::Support && self.printer != Printer::Fdm {
            return Err("A support plugin builds supports for filament prints, so it needs \"printer\": \"fdm\".".into());
        }
        if self.kind == Kind::Exporter {
            if self.extensions.is_empty() {
                return Err("A file format plugin must list the file name endings it writes in \"extensions\".".into());
            }
            if let Some(e) = self.extensions.iter().find(|e| e.is_empty() || e.len() > 16 || !e.chars().all(|c| c.is_ascii_alphanumeric())) {
                return Err(format!("The file name ending {e:?} must be 1 to 16 letters or digits, without the dot."));
            }
            if self.printer == Printer::Both {
                return Err("A file format plugin must say which print it writes: \"printer\": \"fdm\" or \"resin\".".into());
            }
        }
        Ok(())
    }

    fn needs(&self, permission: &str, what: &str) -> Result<(), String> {
        if self.permissions.iter().any(|p| p == permission) {
            Ok(())
        } else {
            Err(format!("The plugin has {what}, so its permissions must list {permission:?}."))
        }
    }

    pub fn has(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }

    /// The values a print gives the plugin, checked: missing ones take their default, numbers are
    /// brought into range, and a wrong type or an unknown choice is an error. Values the manifest
    /// doesn't list are left out.
    pub fn resolve(&self, given: &Map<String, Value>) -> Result<Map<String, Value>, String> {
        let mut out = Map::new();
        for (name, p) in &self.params.0 {
            let v = match given.get(name) {
                Some(v) => p.check(v).ok_or_else(|| format!("{}: the value of {} doesn't fit ({v}).", self.name, p.shown_name(name)))?,
                None => p.default_value(),
            };
            out.insert(name.clone(), v);
        }
        Ok(out)
    }

    /// The plugin's own text in the interface language, or the text as written.
    pub fn tr<'a>(&'a self, text: &'a str) -> &'a str {
        self.translations.get(crate::i18n::I18N.code(crate::i18n::lang())).and_then(|t| t.get(text)).map(|s| s.as_str()).unwrap_or(text)
    }
}

impl Param {
    pub fn shown_name<'a>(&'a self, name: &'a str) -> &'a str {
        if self.label.is_empty() { name } else { &self.label }
    }
}

pub fn is_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn check_label(what: &str, s: &str) -> Result<(), String> {
    let n = s.chars().count();
    if s.trim().is_empty() || n > 64 {
        return Err(format!("The {what} must be 1 to 64 characters."));
    }
    if s.chars().any(|c| c.is_control() || matches!(c, '\u{200b}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{ad}')) {
        return Err(format!("The {what} {s:?} holds invisible or control characters."));
    }
    Ok(())
}

fn check_param(name: &str, p: &Param) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 || name.starts_with('_') || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("The param name {name:?} must be letters, digits and underscores, not starting with one."));
    }
    if let (Some(lo), Some(hi)) = (p.min, p.max) {
        if lo > hi {
            return Err(format!("The param {name} has a min above its max."));
        }
    }
    if p.kind == ParamType::Choice && p.options.is_empty() {
        return Err(format!("The param {name} is a choice with no options."));
    }
    if let Some(d) = &p.default {
        let same_number = matches!(p.kind, ParamType::Number | ParamType::Int) && p.check(d).is_some_and(|c| c.as_f64() == d.as_f64());
        if p.check(d).as_ref() != Some(d) && !same_number {
            return Err(format!("The default of the param {name} doesn't fit its type or range."));
        }
    }
    if !p.label.is_empty() {
        check_label("param label", &p.label)?;
    }
    Ok(())
}

/// Whether `version` meets a requirement like `>=0.33.0`, `0.33` or `>=0.33.0, <0.40`.
pub fn version_fits(req: &str, version: &str) -> Result<bool, String> {
    let parse = |s: &str| -> Option<(u32, u32, u32)> {
        let mut it = s.trim().split('.').map(|p| p.parse::<u32>().ok());
        Some((it.next()??, it.next().unwrap_or(Some(0))?, it.next().unwrap_or(Some(0))?))
    };
    let have = parse(version).ok_or("bad own version")?;
    for part in req.split(',') {
        let part = part.trim();
        let (op, rest) = ["<=", ">=", "<", ">", "="].iter().find_map(|op| part.strip_prefix(op).map(|r| (*op, r))).unwrap_or(("=", part));
        let want = parse(rest).ok_or_else(|| format!("The version requirement {req:?} can't be read; write it like \">=0.33.0\"."))?;
        let ok = match op {
            "<=" => have <= want,
            ">=" => have >= want,
            "<" => have < want,
            ">" => have > want,
            _ => have == want,
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The JSON schema agents and editors check manifests with must offer what this host offers.
    #[test]
    fn the_manifest_schema_lists_what_the_host_accepts() {
        let schema: Value = serde_json::from_str(include_str!("../../docs/plugin-manifest.schema.json")).unwrap();
        let list = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_owned()).collect() };
        let props = &schema["properties"];
        let kinds = [Kind::Gcode, Kind::FdmLayers, Kind::ResinLayers, Kind::Generator, Kind::MeshTool, Kind::Exporter, Kind::Ui, Kind::Support];
        let names: Vec<String> = kinds.iter().map(|k| serde_json::to_value(k).unwrap().as_str().unwrap().to_owned()).collect();
        assert_eq!(list(&props["kind"]["enum"]), names);
        assert_eq!(list(&props["permissions"]["items"]["enum"]), PERMISSIONS);
        assert_eq!(list(&props["commandAllowlist"]["items"]["enum"]), super::super::commands::ALLOWED);
        assert_eq!(list(&schema["$defs"]["toolbarButton"]["properties"]["icon"]["anyOf"][0]["enum"]), ICONS);
        let runtimes: Vec<String> = [RuntimeKind::Wasm, RuntimeKind::Native, RuntimeKind::Python].iter().map(|k| serde_json::to_value(k).unwrap().as_str().unwrap().to_owned()).collect();
        assert_eq!(list(&props["runtime"]["properties"]["type"]["enum"]), runtimes);
        let systems: Vec<&String> = props["runtime"]["properties"]["entry"]["anyOf"][1]["properties"].as_object().unwrap().keys().collect();
        let mut ours = SYSTEMS.to_vec();
        ours.sort();
        assert_eq!(systems, ours);
        assert_eq!(props["time"]["maximum"].as_u64(), Some(MAX_TIME));
        // Every field the schema names is one the host reads, and the other way round for the
        // example manifests: each of them parses and uses only fields the schema knows.
        let fields: Vec<&String> = props.as_object().unwrap().keys().collect();
        let manifest = serde_json::json!({"$schema": "x", "id": "a.b", "name": "A", "version": "1", "kind": "ui"});
        assert!(Manifest::parse(manifest.to_string().as_bytes()).is_ok());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("plugins");
        let mut seen = 0;
        for sub in ["examples", "template", "template-python"] {
            let Ok(entries) = std::fs::read_dir(dir.join(sub)) else { continue };
            for e in entries.flatten() {
                let f = if sub.starts_with("template") { dir.join(sub).join("manifest.json") } else { e.path().join("manifest.json") };
                let Ok(text) = std::fs::read(&f) else { continue };
                Manifest::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                let v: Value = serde_json::from_slice(&text).unwrap();
                for k in v.as_object().unwrap().keys() {
                    assert!(fields.contains(&k), "{}: the schema doesn't know {k}", f.display());
                }
                seen += 1;
            }
        }
        assert!(seen >= 5, "found {seen} example manifests");
    }
    use serde_json::json;

    fn manifest(extra: Value) -> Result<Manifest, String> {
        let mut m = json!({"id": "org.example.test", "name": "Test", "version": "1.0.0", "kind": "gcode"});
        for (k, v) in extra.as_object().unwrap() {
            m[k] = v.clone();
        }
        Manifest::parse(m.to_string().as_bytes())
    }

    #[test]
    fn a_plain_manifest_reads() {
        let m = manifest(json!({})).unwrap();
        assert_eq!(m.kind, Kind::Gcode);
        assert_eq!(m.mode, GcodeMode::Layers);
        assert_eq!((m.abi, m.api), (1, 1));
    }

    #[test]
    fn bad_ids_kinds_and_commands_are_refused() {
        assert!(manifest(json!({"id": "has space"})).unwrap_err().contains("id"));
        assert!(manifest(json!({"id": ""})).is_err());
        assert!(manifest(json!({"kind": "teleporter"})).unwrap_err().contains("can't be read"));
        assert!(manifest(json!({"permissions": ["network"]})).unwrap_err().contains("doesn't exist"));
        assert!(manifest(json!({"commandAllowlist": ["slice.start"]})).unwrap_err().contains("\"commands\""));
        assert!(manifest(json!({"permissions": ["commands"], "commandAllowlist": ["file.delete"]})).unwrap_err().contains("can't run"));
        assert!(manifest(json!({"permissions": ["commands"], "commandAllowlist": ["slice.start"]})).is_ok());
        assert!(manifest(json!({"abi": 2})).unwrap_err().contains("ABI"));
        assert!(manifest(json!({"api": 3})).unwrap_err().contains("API"));
        assert!(manifest(json!({"name": "Bad\u{202e}name"})).unwrap_err().contains("invisible"));
        assert!(manifest(json!({"hybridslicer": ">=99.0.0"})).unwrap_err().contains("needs HybridSlicer"));
        assert!(manifest(json!({"kind": "exporter"})).unwrap_err().contains("extensions"));
    }

    #[test]
    fn params_keep_their_order_and_resolve_against_the_schema() {
        // Written out as text: `json!` would sort the keys before the manifest saw them.
        let text = r#"{"id": "org.example.test", "name": "Test", "version": "1.0.0", "kind": "gcode", "params": {
            "zeta": {"type": "number", "min": 0, "max": 10, "default": 5},
            "alpha": {"type": "choice", "options": ["a", "b"], "default": "b"},
            "count": {"type": "int", "min": 1, "max": 4}
        }}"#;
        let m = Manifest::parse(text.as_bytes()).unwrap();
        let names: Vec<&str> = m.params.0.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["zeta", "alpha", "count"]);
        let given = json!({"zeta": 50, "count": 2.6, "stranger": 1});
        let r = m.resolve(given.as_object().unwrap()).unwrap();
        assert_eq!(r["zeta"], json!(10.0), "numbers are brought into range");
        assert_eq!(r["alpha"], json!("b"), "missing values take their default");
        assert_eq!(r["count"], json!(3), "whole numbers are rounded");
        assert!(!r.contains_key("stranger"));
        assert!(m.resolve(json!({"alpha": "c"}).as_object().unwrap()).is_err());
        assert!(m.resolve(json!({"zeta": "five"}).as_object().unwrap()).is_err());
    }

    #[test]
    fn param_schemas_are_checked() {
        assert!(manifest(json!({"params": {"_x": {"type": "bool"}}})).is_err());
        assert!(manifest(json!({"params": {"x": {"type": "number", "min": 5, "max": 1}}})).is_err());
        assert!(manifest(json!({"params": {"x": {"type": "choice"}}})).is_err());
        assert!(manifest(json!({"params": {"x": {"type": "number", "max": 1, "default": 3}}})).is_err());
        assert!(manifest(json!({"params": {"x": {"type": "bool", "colour": true}}})).is_err());
        assert!(manifest(json!({"contributes": {"cards": [{"id": "c", "title": "C", "params": ["nope"]}]}})).unwrap_err().contains("nope"));
        assert!(manifest(json!({"contributes": {"cards": [{"id": "c", "title": "C", "dynamic": true}]}})).unwrap_err().contains("ui.card"));
    }

    #[test]
    fn version_requirements() {
        assert!(version_fits(">=0.33.0", "0.33.0").unwrap());
        assert!(!version_fits(">=0.33.0", "0.32.9").unwrap());
        assert!(version_fits(">=0.30, <0.40", "0.33.1").unwrap());
        assert!(!version_fits(">=0.30, <0.40", "0.40.0").unwrap());
        assert!(version_fits("0.33", "0.33.0").unwrap());
        assert!(version_fits("x", "0.33.0").is_err());
    }

    #[test]
    fn support_plugins_are_for_filament_prints() {
        let m = |printer: &str| Manifest::parse(format!(r#"{{"id": "a.b", "name": "A", "version": "1", "kind": "support"{printer}}}"#).as_bytes());
        assert_eq!(m(r#", "printer": "fdm""#).unwrap().kind, Kind::Support);
        for wrong in ["", r#", "printer": "resin""#, r#", "printer": "both""#] {
            assert!(m(wrong).unwrap_err().contains("\"printer\": \"fdm\""), "{wrong}");
        }
    }

    #[test]
    fn runtimes_are_checked() {
        let m = |extra: &str| Manifest::parse(format!(r#"{{"id": "a.b", "name": "A", "version": "1", "kind": "ui"{extra}}}"#).as_bytes());
        assert!(m("").is_ok_and(|m| m.runtime.kind == RuntimeKind::Wasm));
        let py = m(r#", "runtime": {"type": "python", "entry": "main.py", "python": ">=3.9"}, "time": 900"#).unwrap();
        assert_eq!((py.runtime.kind, py.runtime.entry_here().unwrap(), py.time), (RuntimeKind::Python, "main.py".to_string(), Some(900)));
        let native = m(r#", "runtime": {"type": "native", "entry": {"linux-x86_64": "bin/a", "windows-x86_64": "bin/a.exe", "macos-aarch64": "bin/a-mac", "linux-aarch64": "bin/a-arm", "macos-x86_64": "bin/a-macx", "windows-aarch64": "bin/a-arm.exe"}}"#).unwrap();
        assert!(native.runtime.entry_here().unwrap().starts_with("bin/a"));
        let only_other = m(r#", "runtime": {"type": "native", "entry": {"windows-aarch64": "x.exe"}}"#).unwrap();
        if this_system() != "windows-aarch64" {
            assert!(only_other.runtime.entry_here().unwrap_err().contains("no program for this computer"));
        }
        for bad in [
            r#", "runtime": {"type": "python", "entry": "../main.py"}"#,
            r#", "runtime": {"type": "python", "entry": "/etc/main.py"}"#,
            r#", "runtime": {"type": "python"}"#,
            r#", "runtime": {"type": "native", "entry": "bin/a"}"#,
            r#", "runtime": {"type": "native", "entry": {"amiga-68k": "a"}}"#,
            r#", "runtime": {"type": "native", "entry": {"linux-x86_64": "a"}, "python": ">=3"}"#,
            r#", "runtime": {"type": "python", "entry": "m.py", "python": "three"}"#,
            r#", "runtime": {"type": "lua", "entry": "m.lua"}"#,
            r#", "time": 60"#,
            r#", "runtime": {"type": "python", "entry": "m.py"}, "time": 99999"#,
        ] {
            assert!(m(bad).is_err(), "{bad} should be refused");
        }
    }
}
