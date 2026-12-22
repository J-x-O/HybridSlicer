//! Plugins: small WebAssembly programs that add to HybridSlicer without changing it. They can
//! change the finished G-code or each layer, make or change models, write file formats of their
//! own, and add cards, menu items and toolbar buttons. Each runs in a sandbox (`sandbox.rs`)
//! with no access to files, the network or the rest of the app.
//!
//! Installed plugins live in the `plugins` folder of the settings folder. A print turns them on
//! and keeps their values in its process settings (`profiles::PluginUse`), so presets and
//! projects carry them. The contract for plugin authors is `docs/plugins.md`.

pub mod commands;
pub mod hooks;
pub mod items;
pub mod manifest;
pub mod overlay;
pub mod package;
pub mod process;
pub mod sandbox;

use manifest::{Kind, Manifest};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wasmi::{ExternType, Module, ValType};

/// Where installed plugins live.
pub fn folder() -> PathBuf {
    crate::profiles::config_dir().join("plugins")
}

static EXTRA_FOLDERS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Loads the plugins in this folder too, for this run only (`--plugins <dir>`).
pub fn add_extra_folder(dir: PathBuf) {
    EXTRA_FOLDERS.lock().unwrap_or_else(|e| e.into_inner()).push(dir);
}

/// Whether plugins are turned off for this run (`--no-plugins` or `HYBRIDSLICER_NO_PLUGINS`).
pub fn turned_off() -> bool {
    std::env::var_os("HYBRIDSLICER_NO_PLUGINS").is_some_and(|v| !v.is_empty() && v != "0")
}

/// One installed plugin, read and checked.
pub struct Plugin {
    pub manifest: Manifest,
    /// The SHA-256 of its file, in hex: a grant or a cached result belongs to these exact bytes.
    pub hash: String,
    /// The `.wasm` file, or the folder of an unpacked package.
    pub file: PathBuf,
    pub size: usize,
    runtime: Runtime,
}

/// How a plugin's code runs.
enum Runtime {
    /// A WebAssembly module, run in the sandbox.
    Wasm(Module),
    /// A program of its own, started and talked to by `process.rs`.
    Process(process::Spec),
}

impl std::fmt::Debug for Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Plugin({} {})", self.manifest.id, self.manifest.version)
    }
}

fn func_is(ty: &ExternType, params: &[ValType], results: &[ValType]) -> bool {
    ty.func().is_some_and(|f| f.params() == params && f.results() == results)
}

impl Plugin {
    /// Reads and checks a plugin file without running it, when its manifest is in an
    /// `hs_manifest` section; otherwise its `hs_manifest` export runs once, on a small budget.
    pub fn from_bytes(bytes: &[u8], file: PathBuf) -> Result<Plugin, String> {
        let module = sandbox::compile(bytes)?;
        let sections: Vec<&[u8]> = module.custom_sections().filter(|s| s.name() == "hs_manifest").map(|s| s.data()).collect();
        let text = match sections.as_slice() {
            [] => sandbox::manifest_by_call(&module)?,
            [one] => {
                let v: Value = serde_json::from_slice(one).map_err(|e| format!("The hs_manifest section can't be read: {e}"))?;
                if v.get("abi").and_then(Value::as_u64) != Some(manifest::ABI as u64) {
                    return Err(format!("The hs_manifest section must say \"abi\": {}.", manifest::ABI));
                }
                one.to_vec()
            }
            _ => return Err("The plugin has more than one hs_manifest section.".into()),
        };
        let manifest = Manifest::parse(&text)?;
        if manifest.runtime.kind != manifest::RuntimeKind::Wasm || !manifest.runtime.entry.is_null() {
            return Err("A plugin that names its runtime comes as a package (.hsplugin) with manifest.json beside its files.".into());
        }
        check_shape(&module, &manifest)?;
        let hash = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        Ok(Plugin { manifest, hash, file, size: bytes.len(), runtime: Runtime::Wasm(module) })
    }

    /// Reads an unpacked package: `manifest.json` and the files it names. A WebAssembly entry is
    /// loaded as a `.wasm` file is (its own manifest section, if any, gives way to
    /// `manifest.json`); a native program or Python script is only checked, not started.
    pub fn from_folder(dir: &Path) -> Result<Plugin, String> {
        // The program is started in its data folder, so the package's own must be whole.
        let dir = &std::path::absolute(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let files = package::list(dir)?;
        let text = package::read_manifest(dir)?;
        let manifest = Manifest::parse(&text)?;
        let hash = package::hash(dir, &files)?;
        let size = files.iter().map(|(_, n)| *n as usize).sum();
        let entry = match (manifest.runtime.kind, &manifest.runtime.entry) {
            (manifest::RuntimeKind::Wasm, Value::Null) => return Err("A WebAssembly plugin in a package names its module in \"runtime\": {\"type\": \"wasm\", \"entry\": \"plugin.wasm\"}.".into()),
            _ => manifest.runtime.entry_here()?,
        };
        if !files.iter().any(|(p, _)| *p == entry) {
            return Err(format!("The package has no file {entry}, which its manifest runs."));
        }
        let runtime = match manifest.runtime.kind {
            manifest::RuntimeKind::Wasm => {
                let bytes = std::fs::read(dir.join(&entry)).map_err(|e| format!("{entry}: {e}"))?;
                let module = sandbox::compile(&bytes)?;
                check_shape(&module, &manifest)?;
                Runtime::Wasm(module)
            }
            kind => Runtime::Process(process::Spec {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                hash: String::clone(&hash),
                kind,
                dir: dir.to_path_buf(),
                entry: PathBuf::from(&entry),
                python: manifest.runtime.python.clone(),
                data: folder().join("data").join(&manifest.id),
                settings: manifest.has("settings").then(|| folder().join("data").join(&manifest.id)),
                progress: manifest.has("progress"),
                time: manifest.time,
            }),
        };
        Ok(Plugin { manifest, hash, file: dir.to_path_buf(), size, runtime })
    }

    /// Reads a plugin from a `.wasm` file, a `.hsplugin` package (unpacked to a folder of its
    /// own in the temporary folder for this run) or a package's folder.
    pub fn from_file(path: &Path) -> Result<Plugin, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.is_dir() {
            return Plugin::from_folder(path);
        }
        if !meta.is_file() {
            return Err(format!("{} isn't a file.", path.display()));
        }
        if package::is_package_file(path) {
            let dir = package::unpack_for_run(path)?;
            return Plugin::from_folder(&dir);
        }
        if meta.len() > sandbox::MAX_MODULE as u64 {
            return Err(format!("The file is larger than {} MiB.", sandbox::MAX_MODULE >> 20));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Plugin::from_bytes(&bytes, path.to_path_buf())
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// How its code runs.
    pub fn runtime_kind(&self) -> manifest::RuntimeKind {
        match &self.runtime {
            Runtime::Wasm(_) => manifest::RuntimeKind::Wasm,
            Runtime::Process(s) => s.kind,
        }
    }

    /// Whether it runs outside the sandbox, with the person's own rights.
    pub fn trusted(&self) -> bool {
        self.runtime_kind().trusted()
    }

    /// Ends its program, if it runs as one (it is being removed or replaced).
    pub fn stop(&self) {
        if let Runtime::Process(s) = &self.runtime {
            process::stop(&s.hash);
        }
    }

    /// Keeps what it stores in `dir` instead of the settings folder (tests).
    #[cfg(test)]
    pub fn with_data_dir(mut self, dir: &Path) -> Plugin {
        if let Runtime::Process(s) = &mut self.runtime {
            s.data = dir.to_path_buf();
            if s.settings.is_some() {
                s.settings = Some(dir.to_path_buf());
            }
        }
        self
    }

    /// For a plugin that runs as its own program: what it is started with.
    pub fn command_line(&self) -> Option<String> {
        match &self.runtime {
            Runtime::Process(s) => Some(process::command_line(s).iter().map(|w| w.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ")),
            Runtime::Wasm(_) => None,
        }
    }

    /// The folder its `hs_settings_*` values live in, when it may keep any.
    fn settings_dir(&self) -> Option<PathBuf> {
        self.manifest.has("settings").then(|| folder().join("data").join(&self.manifest.id))
    }

    /// Hands its `hs_event` one event and returns the JSON answer.
    pub fn event(&self, event: &Value, hooks: &sandbox::Hooks) -> Result<Value, String> {
        let out = match &self.runtime {
            Runtime::Wasm(module) => {
                let e = serde_json::to_vec(event).map_err(|e| e.to_string())?;
                sandbox::event(module, &self.manifest.name, self.settings_dir(), &e, hooks)?
            }
            Runtime::Process(spec) => {
                let b = sandbox::Budget::light(0);
                process::call(spec, process::Request::Event(event), b.time, b.output, hooks)?
            }
        };
        serde_json::from_slice(&out).map_err(|e| format!("The plugin {} answered with something that isn't JSON: {e}.", self.manifest.name))
    }

    /// Whether it answers events (`hs_event`).
    #[cfg(test)]
    pub fn has_events(&self) -> bool {
        match &self.runtime {
            Runtime::Wasm(module) => module.exports().any(|e| e.name() == "hs_event"),
            Runtime::Process(_) => true,
        }
    }

    /// Runs its `hs_run` with `input` and the checked `params` plus `_context`.
    pub fn run(&self, input: &[u8], params: &Map<String, Value>, context: Value, budget: sandbox::Budget, hooks: &sandbox::Hooks) -> Result<Vec<u8>, String> {
        let mut p = params.clone();
        p.insert("_context".into(), context);
        match &self.runtime {
            Runtime::Wasm(module) => {
                let p = serde_json::to_vec(&p).map_err(|e| e.to_string())?;
                sandbox::run(module, &self.manifest.name, self.settings_dir(), input, &p, budget, hooks)
            }
            Runtime::Process(spec) => process::call(spec, process::Request::Run { params: &Value::Object(p), input }, budget.time, budget.output, hooks),
        }
    }

}

/// Checks the exports and imports a plugin's kind needs.
fn check_shape(module: &Module, m: &Manifest) -> Result<(), String> {
    use ValType::{I32, I64};
    let exports: BTreeMap<String, ExternType> = module.exports().map(|e| (e.name().to_owned(), e.ty().clone())).collect();
    if !exports.get("memory").is_some_and(|t| t.memory().is_some()) {
        return Err("The plugin must export its memory as \"memory\".".into());
    }
    if !exports.get("hs_alloc").is_some_and(|t| func_is(t, &[I32], &[I32])) {
        return Err("The plugin must export hs_alloc(i32) -> i32.".into());
    }
    let has_run = exports.get("hs_run").is_some_and(|t| func_is(t, &[I32, I32, I32, I32], &[I64]));
    if m.kind != Kind::Ui && !has_run {
        return Err("The plugin must export hs_run(i32, i32, i32, i32) -> i64.".into());
    }
    let c = &m.contributes;
    let direct = matches!(m.kind, Kind::Generator | Kind::MeshTool);
    let wants_events = c.cards.iter().any(|c| c.dynamic) || (!direct && (!c.menu.is_empty() || !c.toolbar.is_empty())) || !c.tools.is_empty() || m.kind == Kind::Ui;
    if wants_events && !exports.get("hs_event").is_some_and(|t| func_is(t, &[I32, I32], &[I64])) {
        return Err("The plugin has cards, menu items, buttons or tools that talk to it, so it must export hs_event(i32, i32) -> i64.".into());
    }
    for imp in module.imports() {
        let what = format!("{}.{}", imp.module(), imp.name());
        let Some((_, permission)) = sandbox::IMPORTS.iter().find(|(n, _)| imp.module() == "env" && *n == imp.name()) else {
            return Err(format!("The plugin imports {what}, which HybridSlicer doesn't offer. Plugins can't use WASI, files or the network."));
        };
        if m.api < 2 {
            return Err(format!("The plugin imports {what}, which needs \"api\": 2 in its manifest."));
        }
        if !m.has(permission) {
            return Err(format!("The plugin imports {what}, so its permissions must list {permission:?}."));
        }
    }
    Ok(())
}

/// The installed plugins, and the files in the folder that didn't load.
#[derive(Default, Debug)]
pub struct PluginSet {
    pub plugins: Vec<Arc<Plugin>>,
    pub failed: Vec<(PathBuf, String)>,
}

impl PluginSet {
    /// Loads every `*.wasm` in the plugins folder, unless plugins are turned off.
    pub fn installed() -> PluginSet {
        if turned_off() {
            return PluginSet::default();
        }
        let mut set = PluginSet::load_folder(&folder());
        for dir in EXTRA_FOLDERS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            set.add_folder(dir);
        }
        set
    }

    /// Puts a plugin in the set for this run without installing it, replacing one with its id.
    pub fn add_for_this_run(&mut self, p: Plugin) -> Arc<Plugin> {
        self.plugins.retain(|q| q.id() != p.id());
        let p = Arc::new(p);
        self.plugins.push(Arc::clone(&p));
        p
    }

    /// Loads every plugin in a folder (see `add_folder`). A plugin whose id an earlier file
    /// already has is reported, not loaded.
    pub fn load_folder(dir: &Path) -> PluginSet {
        let mut set = PluginSet::default();
        set.add_folder(dir);
        set
    }

    /// Loads every `*.wasm` file, `.hsplugin` file and unpacked package (a folder with
    /// `manifest.json`) in a folder, and the installed packages in its `packages` folder, sorted
    /// by name. Names that start with a dot are half-installed copies.
    pub fn add_folder(&mut self, dir: &Path) {
        let list = |dir: &Path| -> Vec<PathBuf> {
            let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
            let mut files: Vec<PathBuf> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
                    !hidden && (p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wasm")) || package::is_package_file(p) || (p.is_dir() && package::is_package_folder(p)))
                })
                .collect();
            files.sort();
            files
        };
        for f in list(dir).into_iter().chain(list(&dir.join(PACKAGES))) {
            self.add_file(&f);
        }
    }

    /// Loads one file, noting why when it doesn't load.
    pub fn add_file(&mut self, f: &Path) -> Option<Arc<Plugin>> {
        match Plugin::from_file(f) {
            Ok(p) if self.get(p.id()).is_some() => {
                self.failed.push((f.to_path_buf(), format!("Another plugin with the id {} is already loaded.", p.id())));
                None
            }
            Ok(p) => {
                let p = Arc::new(p);
                self.plugins.push(Arc::clone(&p));
                Some(p)
            }
            Err(e) => {
                self.failed.push((f.to_path_buf(), e));
                None
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Plugin>> {
        self.plugins.iter().find(|p| p.id() == id)
    }

    /// Installs a plugin into the plugins folder, replacing an installed plugin with the same
    /// id: a `.wasm` file is copied as `<id>.wasm`, a package (`.hsplugin` or a folder) is
    /// unpacked to `packages/<id>`, apart from the plugins' kept values in `data`.
    pub fn install(&mut self, src: &Path) -> Result<Arc<Plugin>, String> {
        self.install_into(&folder(), src)
    }

    fn install_into(&mut self, dir: &Path, src: &Path) -> Result<Arc<Plugin>, String> {
        let package = src.is_dir() || package::is_package_file(src);
        let (plugin, wasm_bytes) = if package {
            let id = Plugin::from_file(src)?.id().to_owned();
            if id.starts_with('.') {
                return Err("A package's id can't start with a dot.".into());
            }
            let target = dir.join(PACKAGES).join(&id);
            if let Some(old) = self.get(&id) {
                old.stop();
            }
            package::place(src, &target)?;
            (Arc::new(Plugin::from_folder(&target)?), None)
        } else {
            let bytes = std::fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
            let target = dir.join(format!("{}.wasm", Plugin::from_bytes(&bytes, src.to_path_buf())?.id()));
            (Arc::new(Plugin::from_bytes(&bytes, target)?), Some(bytes))
        };
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // The new file first, so a failed write leaves the old plugin as it was.
        if let Some(bytes) = wasm_bytes {
            crate::save::write(&plugin.file, &bytes)?;
        }
        if let Some(old) = self.get(plugin.id()).cloned() {
            old.stop();
            if old.file != plugin.file && old.file.starts_with(dir) {
                let _ = if old.file.is_dir() { std::fs::remove_dir_all(&old.file) } else { std::fs::remove_file(&old.file) };
            }
        }
        self.plugins.retain(|p| p.id() != plugin.id());
        self.failed.retain(|(f, _)| *f != plugin.file);
        self.plugins.push(Arc::clone(&plugin));
        self.plugins.sort_by(|a, b| a.manifest.name.to_lowercase().cmp(&b.manifest.name.to_lowercase()));
        Ok(plugin)
    }

    /// Uninstalls a plugin: its file and the values it kept go.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        self.remove_from(&folder(), id)
    }

    fn remove_from(&mut self, dir: &Path, id: &str) -> Result<(), String> {
        let Some(p) = self.get(id).cloned() else { return Err(format!("No plugin {id} is installed.")) };
        p.stop();
        if p.file.starts_with(dir) {
            if p.file.is_dir() { std::fs::remove_dir_all(&p.file) } else { std::fs::remove_file(&p.file) }.map_err(|e| format!("{}: {e}", p.file.display()))?;
            let _ = std::fs::remove_dir_all(dir.join("data").join(id));
        }
        self.plugins.retain(|q| q.id() != id);
        Ok(())
    }
}

/// The folder inside the plugins folder that installed packages are unpacked into.
const PACKAGES: &str = "packages";

/// What `--plugin-check` prints: whether the file is a plugin this HybridSlicer can load, and
/// what it is, as JSON for people and agents alike.
pub fn check_report(path: &Path) -> (bool, Value) {
    let package = path.is_dir() || package::is_package_file(path);
    let mut report = serde_json::json!({"file": path.display().to_string()});
    let loaded = if package {
        Plugin::from_file(path)
    } else {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return (false, serde_json::json!({"ok": false, "file": path.display().to_string(), "error": e.to_string()})),
        };
        report["size"] = bytes.len().into();
        if let Ok(w) = craft_wasm::inspect(&bytes) {
            report["imports"] = w.imports.iter().map(|i| format!("{}.{} {}", i.module, i.name, i.signature)).collect();
            report["exports"] = w.exports.iter().map(|e| format!("{} ({})", e.name, e.kind)).collect();
        }
        Plugin::from_bytes(&bytes, path.to_path_buf())
    };
    match loaded {
        Ok(p) => {
            let m = &p.manifest;
            report["ok"] = true.into();
            report["size"] = p.size.into();
            report["runtime"] = serde_json::to_value(p.runtime_kind()).unwrap_or_default();
            report["trusted"] = p.trusted().into();
            if let Some(c) = p.command_line() {
                report["command"] = c.into();
            }
            if p.runtime_kind() == manifest::RuntimeKind::Python {
                match process::check_python(&m.runtime.python) {
                    Ok(v) => report["python"] = v.into(),
                    Err(e) => {
                        report["ok"] = false.into();
                        report["error"] = e.into();
                    }
                }
            }
            report["id"] = m.id.clone().into();
            report["name"] = m.name.clone().into();
            report["version"] = m.version.clone().into();
            report["kind"] = serde_json::to_value(m.kind.label()).unwrap_or_default();
            report["api"] = m.api.into();
            report["permissions"] = m.permissions.clone().into();
            report["commandAllowlist"] = m.command_allowlist.clone().into();
            report["params"] = m.params.0.iter().map(|(n, prm)| serde_json::json!({"name": n, "default": prm.default_value()})).collect();
            report["sha256"] = p.hash.clone().into();
            (report["ok"] == true, report)
        }
        Err(e) => {
            report["ok"] = false.into();
            report["error"] = e.into();
            (false, report)
        }
    }
}

/// One plugin as a slice runs it, with the values the print gave it, checked.
#[derive(Clone, Debug)]
pub struct Step {
    pub plugin: Arc<Plugin>,
    pub params: Map<String, Value>,
}

/// The plugins of `kinds` a print has turned on, in the order of their ids, with their values
/// checked. Plugins the print names but that aren't installed come back as warnings, so the
/// slice still runs and says what it left out.
pub fn steps(set: &PluginSet, uses: &BTreeMap<String, crate::profiles::PluginUse>, kinds: &[Kind]) -> Result<(Vec<Step>, Vec<String>), String> {
    let mut steps = Vec::new();
    let mut warnings = Vec::new();
    for (id, u) in uses.iter().filter(|(_, u)| u.enabled) {
        match set.get(id) {
            Some(p) if kinds.contains(&p.manifest.kind) => steps.push(Step { plugin: Arc::clone(p), params: p.manifest.resolve(&u.params)? }),
            Some(_) => {}
            None => warnings.push(format!("This print uses the plugin {id}, which isn't installed, so it was left out.")),
        }
    }
    Ok((steps, warnings))
}

/// A short fingerprint of the plugins a print runs, so a changed plugin file makes the last
/// slice out of date.
pub fn fingerprint(set: &PluginSet, uses: &BTreeMap<String, crate::profiles::PluginUse>) -> String {
    uses.iter().filter(|(_, u)| u.enabled).map(|(id, _)| set.get(id).map(|p| p.hash.as_str()).unwrap_or("missing")).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
pub mod testing {
    //! Plugins written in WebAssembly text for the tests.

    /// A module with the plugin exports around `body`, which defines `$run` (the `hs_run`
    /// body, given `input input_len params params_len` and returning the i64 answer). Memory
    /// from 64 KiB up is a bump allocator. The manifest goes in an `hs_manifest` section.
    pub fn module(manifest: &str, body: &str) -> Vec<u8> {
        module_with_imports(manifest, "", body)
    }

    /// The same with imports, which WebAssembly text wants before everything else.
    pub fn module_with_imports(manifest: &str, imports: &str, body: &str) -> Vec<u8> {
        let escaped: String = manifest.bytes().map(|b| format!("\\{b:02x}")).collect();
        let text = format!(
            r#"(module
  (@custom "hs_manifest" "{escaped}")
  {imports}
  (memory (export "memory") 2)
  (global $next (mut i32) (i32.const 65536))
  (func (export "hs_alloc") (param $size i32) (result i32)
    (local $at i32)
    (local.set $at (global.get $next))
    (global.set $next (i32.add (global.get $next) (local.get $size)))
    (block $ok
      (br_if $ok (i32.le_u (global.get $next) (i32.mul (memory.size) (i32.const 65536))))
      (drop (memory.grow (i32.add (i32.div_u (i32.sub (global.get $next) (i32.mul (memory.size) (i32.const 65536))) (i32.const 65536)) (i32.const 1)))))
    (local.get $at))
  {body}
)"#
        );
        wat::parse_str(&text).unwrap_or_else(|e| panic!("bad test module: {e}\n{text}"))
    }

    /// `hs_run` that hands its input back unchanged.
    pub const ECHO: &str = r#"(func (export "hs_run") (param $in i32) (param $len i32) (param $p i32) (param $plen i32) (result i64)
    (i64.or (i64.shl (i64.extend_i32_u (local.get $len)) (i64.const 32)) (i64.extend_i32_u (local.get $in))))"#;

    /// `hs_run` that always answers `bytes` (at most 60 KiB), whatever it is given.
    pub fn answering(bytes: &[u8]) -> String {
        assert!(bytes.len() < 60 * 1024);
        let escaped: String = bytes.iter().map(|b| format!("\\{b:02x}")).collect();
        format!(
            r#"(data (i32.const 1024) "{escaped}")
  (func (export "hs_run") (param $in i32) (param $len i32) (param $p i32) (param $plen i32) (result i64)
    (i64.const {}))"#,
            ((bytes.len() as i64) << 32) | 1024
        )
    }

    /// `hs_event` that answers with `answer`, or hands the event back when it is empty.
    pub fn event_body(answer: &str) -> String {
        if answer.is_empty() {
            return r#"(func (export "hs_event") (param $e i32) (param $len i32) (result i64)
    (i64.or (i64.shl (i64.extend_i32_u (local.get $len)) (i64.const 32)) (i64.extend_i32_u (local.get $e))))"#
                .into();
        }
        let escaped: String = answer.bytes().map(|b| format!("\\{b:02x}")).collect();
        format!(
            r#"(data (i32.const 1024) "{escaped}")
  (func (export "hs_event") (param $e i32) (param $len i32) (result i64)
    (i64.or (i64.shl (i64.const {len}) (i64.const 32)) (i64.const 1024)))"#,
            len = answer.len()
        )
    }

    pub fn manifest(id: &str, kind: &str, extra: &str) -> String {
        format!(r#"{{"abi": 1, "id": "{id}", "name": "{id}", "version": "1.0.0", "kind": "{kind}"{extra}}}"#)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use serde_json::json;

    fn plugin(manifest: &str, body: &str) -> Result<Plugin, String> {
        Plugin::from_bytes(&module(manifest, body), PathBuf::from("test.wasm"))
    }

    fn run(p: &Plugin, input: &[u8]) -> Result<Vec<u8>, String> {
        p.run(input, &Map::new(), json!({}), sandbox::Budget::light(input.len()), &sandbox::Hooks::default())
    }

    #[test]
    fn a_plugin_reads_and_echoes_its_input() {
        let p = plugin(&manifest("org.test.echo", "gcode", ""), ECHO).unwrap();
        assert_eq!(p.manifest.id, "org.test.echo");
        assert_eq!(p.hash.len(), 64);
        assert_eq!(run(&p, b"G1 X1\n").unwrap(), b"G1 X1\n");
        assert_eq!(run(&p, b"").unwrap(), b"");
    }

    #[test]
    fn missing_exports_and_foreign_imports_are_refused() {
        let no_run = plugin(&manifest("org.test.a", "gcode", ""), "").unwrap_err();
        assert!(no_run.contains("hs_run"), "{no_run}");
        let with = |m: &str, imports: &str| Plugin::from_bytes(&module_with_imports(m, imports, ECHO), PathBuf::new());
        let wasi = r#"(import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#;
        let e = with(&manifest("org.test.b", "gcode", ""), wasi).unwrap_err();
        assert!(e.contains("WASI"), "{e}");
        let log = r#"(import "env" "hs_log" (func (param i32 i32 i32) (result i32)))"#;
        let e = with(&manifest("org.test.c", "gcode", ""), log).unwrap_err();
        assert!(e.contains("api"), "{e}");
        let e = with(&manifest("org.test.c", "gcode", r#", "api": 2"#), log).unwrap_err();
        assert!(e.contains("progress"), "{e}");
        assert!(with(&manifest("org.test.c", "gcode", r#", "api": 2, "permissions": ["progress"]"#), log).is_ok());
        let e = plugin(&manifest("org.test.d", "gcode", r#", "permissions": ["ui.card"], "contributes": {"cards": [{"id": "c", "title": "C", "dynamic": true}]}"#), ECHO).unwrap_err();
        assert!(e.contains("hs_event"), "{e}");
        assert!(Plugin::from_bytes(b"not wasm", PathBuf::new()).unwrap_err().contains("isn't a WebAssembly"));
    }

    #[test]
    fn an_endless_loop_runs_out_of_budget() {
        let body = r#"(func (export "hs_run") (param i32 i32 i32 i32) (result i64) (loop $l (br $l)) (i64.const 0))"#;
        let p = plugin(&manifest("org.test.loop", "gcode", ""), body).unwrap();
        let e = p.run(b"", &Map::new(), json!({}), sandbox::Budget { fuel: 100_000_000, time: std::time::Duration::from_secs(30), ..sandbox::Budget::light(0) }, &sandbox::Hooks::default()).unwrap_err();
        assert!(e.contains("instruction budget") && e.contains("org.test.loop"), "{e}");
    }

    #[test]
    fn the_cancel_button_stops_a_long_run() {
        let body = r#"(func (export "hs_run") (param i32 i32 i32 i32) (result i64) (loop $l (br $l)) (i64.const 0))"#;
        let p = plugin(&manifest("org.test.loop", "gcode", ""), body).unwrap();
        let hooks = sandbox::Hooks { cancelled: Some(Arc::new(|| true)), progress: None };
        assert_eq!(p.run(b"", &Map::new(), json!({}), sandbox::Budget::heavy(0), &hooks).unwrap_err(), "Cancelled");
    }

    #[test]
    fn traps_bad_answers_and_greedy_memory_become_errors() {
        let trap = r#"(func (export "hs_run") (param i32 i32 i32 i32) (result i64) unreachable)"#;
        let e = run(&plugin(&manifest("org.test.trap", "gcode", ""), trap).unwrap(), b"x").unwrap_err();
        assert!(e.contains("org.test.trap failed"), "{e}");
        let code = r#"(func (export "hs_run") (param i32 i32 i32 i32) (result i64) (i64.const -7))"#;
        assert!(run(&plugin(&manifest("org.test.code", "gcode", ""), code).unwrap(), b"x").unwrap_err().contains("-7"));
        let outside = r#"(func (export "hs_run") (param i32 i32 i32 i32) (result i64) (i64.const 0x0010000010000000))"#;
        assert!(run(&plugin(&manifest("org.test.out", "gcode", ""), outside).unwrap(), b"x").unwrap_err().contains("outside"));
        // Asks for 1 GiB more memory; the grow fails and returns -1, which the plugin reports.
        let greedy = r#"(func (export "hs_run") (param i32 i32 i32 i32) (result i64)
            (if (i32.eq (memory.grow (i32.const 16384)) (i32.const -1)) (then (return (i64.const -2))))
            (i64.const 0))"#;
        assert!(run(&plugin(&manifest("org.test.greedy", "gcode", ""), greedy).unwrap(), b"x").unwrap_err().contains("-2"));
    }

    #[test]
    fn a_manifest_can_come_from_the_export_instead_of_a_section() {
        let m = manifest("org.test.export", "gcode", "");
        let data: String = m.bytes().map(|b| format!("\\{b:02x}")).collect();
        let text = format!(
            r#"(module (memory (export "memory") 1) (data (i32.const 1024) "{data}")
                (func (export "hs_abi_version") (result i32) (i32.const 1))
                (func (export "hs_manifest") (result i64) (i64.or (i64.shl (i64.const {}) (i64.const 32)) (i64.const 1024)))
                (func (export "hs_alloc") (param i32) (result i32) (i32.const 4096))
                {ECHO})"#,
            m.len()
        );
        let p = Plugin::from_bytes(&wat::parse_str(&text).unwrap(), PathBuf::new()).unwrap();
        assert_eq!(p.id(), "org.test.export");
    }

    #[test]
    fn install_and_remove_go_through_the_plugins_folder() {
        let dir = std::env::temp_dir().join(format!("hs-plugins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("downloaded.wasm.part");
        std::fs::write(&src, module(&manifest("org.test.inst", "gcode", ""), ECHO)).unwrap();
        let folder = dir.join("plugins");
        let mut set = PluginSet::default();
        let p = set.install_into(&folder, &src).unwrap();
        assert_eq!(p.file, folder.join("org.test.inst.wasm"));
        assert!(p.file.exists());
        // Installing the same id again replaces it rather than adding a second one.
        set.install_into(&folder, &src).unwrap();
        assert_eq!(set.plugins.len(), 1);
        let again = PluginSet::load_folder(&folder);
        assert_eq!(again.plugins.len(), 1);
        assert!(again.failed.is_empty());
        set.remove_from(&folder, "org.test.inst").unwrap();
        assert!(!p.file.exists());
        assert!(set.plugins.is_empty());

        // A package goes into a folder of its own, so even the id "data" leaves the values
        // other plugins kept alone, and it loads again after a restart.
        let kept = folder.join("data").join("org.other").join("k");
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        std::fs::write(&kept, b"v").unwrap();
        let pkg = dir.join("pkg");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("manifest.json"), manifest("data", "gcode", r#", "runtime": {"type": "wasm", "entry": "plugin.wasm"}"#)).unwrap();
        std::fs::write(pkg.join("plugin.wasm"), module(&manifest("data", "gcode", ""), ECHO)).unwrap();
        let p = set.install_into(&folder, &pkg).unwrap();
        assert_eq!(p.file, folder.join("packages").join("data"));
        assert!(kept.exists());
        let again = PluginSet::load_folder(&folder);
        assert_eq!((again.plugins.len(), again.failed.len()), (1, 0), "{:?}", again.failed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn steps_follow_the_print_and_report_missing_plugins() {
        use crate::profiles::PluginUse;
        let mut set = PluginSet::default();
        let m = manifest("org.test.p", "gcode", r#", "params": {"h": {"type": "number", "min": 0, "max": 5, "default": 1}}"#);
        set.plugins.push(Arc::new(plugin(&m, ECHO).unwrap()));
        let mut uses = BTreeMap::new();
        uses.insert("org.test.p".to_string(), PluginUse { enabled: true, params: json!({"h": 9}).as_object().unwrap().clone() });
        uses.insert("org.test.gone".to_string(), PluginUse { enabled: true, params: Map::new() });
        uses.insert("org.test.off".to_string(), PluginUse { enabled: false, params: Map::new() });
        let (steps, warnings) = steps(&set, &uses, &[Kind::Gcode]).unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].params["h"], json!(5.0));
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("org.test.gone"));
        assert!(super::steps(&set, &uses, &[Kind::FdmLayers]).unwrap().0.is_empty());
    }

    #[test]
    fn a_card_plugin_gets_its_events_and_answers_with_items_and_commands() {
        let m = manifest(
            "org.test.card",
            "ui",
            r#", "permissions": ["ui.card", "commands"], "commandAllowlist": ["toast"], "contributes": {"cards": [{"id": "c", "title": "C", "where": "object", "dynamic": true, "selection": true}]}"#,
        );
        // A ui plugin needs no hs_run, and the event reaches it as it was sent.
        let echo = plugin(&m, &event_body("")).unwrap();
        assert!(echo.has_events());
        let event = json!({"type": "click", "card": "c", "target": "go", "values": {"h": 5}});
        assert_eq!(echo.event(&event, &sandbox::Hooks::default()).unwrap(), event);

        let answer = r#"{"items": [{"type": "number", "id": "h", "label": "Height", "value": 12.5, "min": 0, "max": 10, "unit": "mm"}, {"type": "row", "items": [{"type": "button", "id": "go", "label": "Go"}, {"type": "bool", "id": "b"}]}], "state": {"n": 1}, "commands": [{"command": "toast", "text": "Done"}]}"#;
        let p = plugin(&m, &event_body(answer)).unwrap();
        let a = p.event(&event, &sandbox::Hooks::default()).unwrap();
        let shown = items::parse(&a["items"]);
        assert_eq!(shown.len(), 2);
        // The number is held to its range, the switch starts off.
        let values = items::values(&shown, &Map::new());
        assert_eq!(values["h"], json!(10.0));
        assert_eq!(values["b"], json!(false));
        let cmds = commands::parse(&a["commands"], &p.manifest.command_allowlist).unwrap();
        assert!(matches!(&cmds[..], [commands::Command::Toast { text, .. }] if text == "Done"));
        // The same answer from a plugin that may only start slicing runs nothing.
        assert!(commands::parse(&a["commands"], &["slice.start".to_string()]).is_err());
    }
}
