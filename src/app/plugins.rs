//! Plugins in the window: the Plugins menu, the Manage plugins window, installing a plugin (from
//! the menu or by dropping its `.wasm` file on the window) and asking the person first when the
//! plugin wants to do more than its own work, and what plugins add to the window: their cards,
//! menu items and toolbar buttons, the events these send to the plugin and the commands it
//! answers with. The plugins themselves are `crate::plugins`.

use super::theme::*;
use super::{App, ToastKind};
use crate::i18n;
use crate::plugins::commands::{self, Command, Tone};
use crate::plugins::items::{self, Item as CardItem};
use crate::plugins::manifest::{Card, Kind, Place, ToolbarButton};
use crate::plugins::{Plugin, PluginSet};
use craft_dialogs::FileDialog;
use craft_menu::{CommandRef, Item, Node};
use egui::{Color32, Pos2, RichText, Vec2};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// What a plugin's card with its own items shows now, kept between frames.
#[derive(Default)]
pub struct CardState {
    items: Vec<CardItem>,
    /// The value of every field, as the person left it.
    values: Map<String, Value>,
    /// What the plugin asked to keep, given back with each event.
    state: Value,
    message: String,
    opened: bool,
    /// The selected models the card was last told about.
    seen: Option<Vec<u64>>,
    /// Why the last event failed; shown above the items.
    failed: Option<String>,
}

/// The cards' states, by plugin id and card id.
pub type CardStates = HashMap<(String, String), CardState>;

/// An SVG toolbar icon as outlines in a -1..1 square, or none when it can't be read.
pub type IconCache = HashMap<String, Option<Vec<Vec<Vec2>>>>;

/// A model plugin waiting for the person to set its values before it runs.
pub struct ModelRun {
    pub plugin: Arc<Plugin>,
    pub target: String,
    pub values: Map<String, Value>,
}

/// What the person did in a card this frame, sent to the plugin after drawing.
struct CardEvent {
    kind: &'static str,
    target: String,
    value: Value,
}

/// A plugin that asked for permissions, waiting for the person to agree before it is installed.
pub struct PendingInstall {
    pub file: PathBuf,
    pub plugin: Arc<Plugin>,
}

fn item(id: &str, label: &str) -> Item {
    Item::new(CommandRef::new(id), i18n::tr(label)).english(label)
}

/// What a permission lets a plugin do, in plain words.
fn permission_words(p: &str) -> &'static str {
    match p {
        "progress" => "Show how far it is and write notes to the log",
        "settings" => "Keep values of its own between sessions",
        "commands" => "Run these commands in HybridSlicer:",
        "ui.card" => "Add a card that it fills in itself",
        "ui.menu" => "Add menu items",
        "ui.toolbar" => "Add toolbar buttons",
        _ => "Something unknown",
    }
}

/// A file size in plain words.
fn size_words(bytes: usize) -> String {
    if bytes < 1024 * 1024 { format!("{} KB", bytes.div_ceil(1024)) } else { format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0)) }
}

impl App {
    /// The Plugins menu, then each plugin's own items under its name.
    pub(super) fn plugins_menu(&self) -> Vec<Node> {
        let mut out: Vec<Node> = vec![item("plugins.manage", "Manage plugins…").into(), item("plugins.install", "Install plugin…").into(), item("plugins.reload", "Reload plugins").into()];
        let mut first = true;
        for p in &self.plugins.plugins {
            let items = plugin_items(p, "Plugins");
            if items.is_empty() {
                continue;
            }
            if first {
                out.push(Node::Separator);
                first = false;
            }
            out.push(Node::submenu(p.manifest.name.clone(), items).english(&p.manifest.name));
        }
        out
    }

    /// The items plugins add to the Add or the Calibrate menu, after a line.
    pub(super) fn plugin_menu_items(&self, menu: &str) -> Vec<Node> {
        let mut out: Vec<Node> = self.plugins.plugins.iter().flat_map(|p| plugin_items(p, menu)).collect();
        if !out.is_empty() {
            out.insert(0, Node::Separator);
        }
        out
    }

    /// Runs a plugin's menu item, `<plugin id>/<item id>` (the part of the command after
    /// `plugin/`; ids may hold dots, so a slash separates them).
    pub(super) fn run_plugin_item(&mut self, ctx: &egui::Context, what: &str) {
        let Some((id, target)) = what.split_once('/') else { return };
        let Some(p) = self.plugins.get(id).cloned() else { return };
        self.plugin_click(ctx, &p, target);
    }

    /// A menu item or toolbar button of a plugin was clicked. A model plugin makes or changes a
    /// model, after asking for its values when it has any; other plugins are sent the click.
    fn plugin_click(&mut self, ctx: &egui::Context, p: &Arc<Plugin>, target: &str) {
        if !matches!(p.manifest.kind, Kind::Generator | Kind::MeshTool) {
            self.plugin_event(ctx, p, None, "click", target, Value::Null);
            return;
        }
        if p.manifest.kind == Kind::MeshTool && self.selected().is_none() {
            self.toast(ctx, ToastKind::Info, i18n::tr("Select a model first."));
            return;
        }
        let values = self.plugin_values.get(p.id()).cloned().unwrap_or_default();
        if p.manifest.params.0.is_empty() {
            self.run_model_plugin(ctx, Arc::clone(p), target.to_owned(), values);
        } else {
            let values = p.manifest.resolve(&values).unwrap_or_else(|_| p.manifest.resolve(&Map::new()).unwrap_or_default());
            self.model_run = Some(ModelRun { plugin: Arc::clone(p), target: target.to_owned(), values });
        }
    }

    /// Runs a generator or a mesh tool in the background; the new or changed model is one step
    /// of Undo.
    fn run_model_plugin(&mut self, ctx: &egui::Context, p: Arc<Plugin>, target: String, values: Map<String, Value>) {
        use crate::plugins::hooks::mesh;
        let params = match p.manifest.resolve(&values) {
            Ok(v) => v,
            Err(e) => {
                self.toast(ctx, ToastKind::Bad, e);
                return;
            }
        };
        self.plugin_values.insert(p.id().to_owned(), values);
        let (bx, by) = self.bed();
        let context = mesh::context(p.manifest.kind, &target, if self.resin() { "resin" } else { "fdm" }, [bx, by, self.build_height()]);
        let name = p.manifest.name.clone();
        let label = i18n::tr("Running {name}").replace("{name}", &name);
        if p.manifest.kind == Kind::Generator {
            self.spawn_job(&label, move |progress| {
                let m = mesh::generate(&p, &params, context, &progress.plugin_hooks())?;
                Ok(super::JobOutcome::Imported(vec![(name, m, Vec::new())], Vec::new()))
            });
        } else {
            let Some(o) = self.selected() else { return };
            let (object, model) = (o.id, Arc::clone(&o.mesh));
            self.spawn_job(&label, move |progress| {
                let m = mesh::transform(&p, &model, &params, context, &progress.plugin_hooks())?;
                let note = format!("{name}: {} → {} triangles.", model.t.len(), m.t.len());
                Ok(super::JobOutcome::Remeshed { object, mesh: m, note })
            });
        }
    }

    /// Runs a Plugins menu command; false when `id` isn't one.
    pub(super) fn run_plugin_menu(&mut self, ctx: &egui::Context, id: &str) -> bool {
        match id {
            "plugins.manage" => self.show_plugins = true,
            "plugins.install" => self.install_plugin_dialog(),
            "plugins.reload" => self.reload_plugins(ctx),
            _ => return false,
        }
        true
    }

    pub fn install_plugin_dialog(&mut self) {
        let dialog = FileDialog::open_many().filter("HybridSlicer plugins", &["wasm", crate::plugins::package::EXTENSION]).title("Install plugin");
        self.dialogs.ask(dialog, super::dialogs::Pick::InstallPlugin);
    }

    pub fn reload_plugins(&mut self, ctx: &egui::Context) {
        self.plugins = PluginSet::installed();
        self.plugin_cards.clear();
        let text = i18n::tr("{count} plugins loaded.").replace("{count}", &self.plugins.plugins.len().to_string());
        let kind = if self.plugins.failed.is_empty() { ToastKind::Info } else { ToastKind::Bad };
        self.toast(ctx, kind, text);
    }

    /// Checks plugin files and installs them. One that asks for permissions waits for the person
    /// to agree in the install dialog.
    pub fn install_plugins_from(&mut self, ctx: &egui::Context, files: &[PathBuf]) {
        if crate::plugins::turned_off() {
            self.toast(ctx, ToastKind::Bad, i18n::tr("Plugins are turned off for this run."));
            return;
        }
        for f in files {
            match Plugin::from_file(f) {
                Err(e) => {
                    let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.toast(ctx, ToastKind::Bad, format!("{name}: {e}"));
                }
                Ok(p) if p.runtime_kind() == crate::plugins::manifest::RuntimeKind::Python && crate::plugins::process::check_python(&p.manifest.runtime.python).is_err() => {
                    let why = crate::plugins::process::check_python(&p.manifest.runtime.python).err().unwrap_or_default();
                    self.toast(ctx, ToastKind::Bad, format!("{}: {why}", p.manifest.name));
                }
                // A plugin that runs as a program of its own always asks first.
                Ok(p) if p.manifest.permissions.is_empty() && !p.trusted() => self.install_plugin_now(ctx, f),
                Ok(p) => self.pending_installs.push(PendingInstall { file: f.clone(), plugin: Arc::new(p) }),
            }
        }
    }

    fn install_plugin_now(&mut self, ctx: &egui::Context, file: &std::path::Path) {
        match self.plugins.install(file) {
            Ok(p) => {
                let id = p.id().to_owned();
                self.plugin_cards.retain(|k, _| k.0 != id);
                let text = i18n::tr("Installed the plugin {name}.").replace("{name}", &p.manifest.name);
                self.toast(ctx, ToastKind::Info, text);
            }
            Err(e) => self.toast(ctx, ToastKind::Bad, e),
        }
    }

    /// The Manage plugins window and the install question.
    pub fn plugin_windows(&mut self, ui: &mut egui::Ui) {
        use craft_ui::sections::DialogRole;
        let ctx = ui.ctx().clone();

        let mut open = self.show_plugins;
        let mut remove = None;
        let plugins = self.plugins.plugins.clone();
        let failed = self.plugins.failed.clone();
        let answer = dialog(ui, "Plugins", &mut open, 520.0, vec![button("Install plugin…", DialogRole::Accept, true).stays_open(true)], |ui| {
            if crate::plugins::turned_off() {
                ui.label(RichText::new(i18n::tr("Plugins are turned off for this run.")).color(ui_dim()));
            } else if plugins.is_empty() {
                ui.label(i18n::tr("No plugins are installed. A plugin is a .wasm or .hsplugin file: install it here, or drop it on the window."));
            }
            for p in &plugins {
                let m = &p.manifest;
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&m.name).strong().color(ui_strong()));
                    ui.label(RichText::new(&m.version).color(ui_dim()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(i18n::tr("Remove")).clicked() {
                            remove = Some(m.id.clone());
                        }
                    });
                });
                let by = if m.author.is_empty() { String::new() } else { format!(" · {}", m.author) };
                let runs = if p.trusted() { format!(" · {}", i18n::tr(p.runtime_kind().label())) } else { String::new() };
                ui.label(RichText::new(format!("{}{by} · {}{runs}", i18n::tr(m.kind.label()), size_words(p.size))).small().color(ui_dim()));
                if !m.description.is_empty() {
                    ui.label(m.tr(&m.description));
                }
            }
            if !failed.is_empty() {
                section(ui, i18n::tr("DIDN'T LOAD"));
                for (file, why) in &failed {
                    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    ui.label(RichText::new(name).strong());
                    ui.label(RichText::new(why).small().color(ui_dim()));
                }
            }
            ui.add_space(8.0);
            ui.label(RichText::new(format!("{} {}", i18n::tr("Plugins folder:"), crate::plugins::folder().display())).small().color(ui_faint()));
        });
        self.show_plugins = open;
        if answer == Answer::Picked(0) {
            self.install_plugin_dialog();
        }
        if let Some(id) = remove {
            self.plugin_cards.retain(|k, _| k.0 != id);
            match self.plugins.remove(&id) {
                Ok(()) => self.toast(&ctx, ToastKind::Info, i18n::tr("Removed the plugin.")),
                Err(e) => self.toast(&ctx, ToastKind::Bad, e),
            }
        }

        if let Some(mut run) = self.model_run.take() {
            let mut open = true;
            let what = if run.plugin.manifest.kind == Kind::Generator { "Add" } else { "Apply" };
            let m = Arc::clone(&run.plugin);
            let answer = dialog(ui, &m.manifest.name, &mut open, 420.0, vec![button(what, DialogRole::Accept, true)], |ui| {
                if !m.manifest.description.is_empty() {
                    ui.label(RichText::new(m.manifest.tr(&m.manifest.description)).color(ui_dim()));
                    ui.add_space(4.0);
                }
                param_rows(ui, &m.manifest, &mut run.values);
            });
            if answer == Answer::Picked(0) {
                self.run_model_plugin(&ctx, run.plugin, run.target, run.values);
            } else if answer == Answer::Open && open {
                self.model_run = Some(run);
            }
        }

        let Some(pending) = self.pending_installs.first() else { return };
        let plugin = Arc::clone(&pending.plugin);
        let file = pending.file.clone();
        let mut open = true;
        let replaces = self.plugins.get(plugin.id()).map(|old| old.manifest.version.clone());
        let answer = dialog(ui, "Install plugin?", &mut open, 460.0, vec![button("Install", DialogRole::Accept, true)], |ui| {
            let m = &plugin.manifest;
            ui.horizontal(|ui| {
                ui.label(RichText::new(&m.name).strong().color(ui_strong()));
                ui.label(RichText::new(&m.version).color(ui_dim()));
            });
            if !m.author.is_empty() {
                ui.label(RichText::new(format!("{} {}", i18n::tr("By"), m.author)).color(ui_dim()));
            }
            if !m.description.is_empty() {
                ui.label(m.tr(&m.description));
            }
            if let Some(v) = &replaces {
                ui.label(i18n::tr("It replaces the installed version {version}.").replace("{version}", v));
            }
            if plugin.trusted() {
                ui.add_space(6.0);
                ui.label(RichText::new(i18n::tr("This plugin runs as a program on your computer ({runtime}). Like any program you start, it can read and change your files and use the network. Install it only if you trust where it comes from.").replace("{runtime}", i18n::tr(plugin.runtime_kind().label()))).color(ui_yellow()));
                if let Some(c) = plugin.command_line() {
                    // Where the package lies now is a temporary copy: show the file inside it.
                    let shown = c.replace(&format!("{}{}", plugin.file.display(), std::path::MAIN_SEPARATOR), "");
                    ui.label(RichText::new(shown).monospace().small().color(ui_dim()));
                }
                if let Some(t) = m.time {
                    ui.label(i18n::tr("It may work up to {seconds} seconds on one job.").replace("{seconds}", &t.to_string()));
                }
            }
            ui.add_space(6.0);
            if !m.permissions.is_empty() {
                ui.label(RichText::new(i18n::tr("This plugin may:")).strong());
            }
            for p in &m.permissions {
                ui.label(format!("• {}", i18n::tr(permission_words(p))));
                if p == "commands" {
                    for c in &m.command_allowlist {
                        ui.label(RichText::new(format!("    {c}")).monospace().small());
                    }
                }
            }
            if !plugin.trusted() {
                ui.add_space(6.0);
                ui.label(RichText::new(i18n::tr("Plugins can't read or change your files or use the network.")).small().color(ui_dim()));
            }
        });
        if answer != Answer::Open || !open {
            self.pending_installs.remove(0);
        }
        if answer == Answer::Picked(0) {
            self.install_plugin_now(&ctx, &file);
        }
    }

    /// What a plugin is told about the window with each event.
    fn plugin_context(&self) -> Value {
        let objects = &self.plate().objects;
        let round = |x: f32| (x as f64 * 1000.0).round() / 1000.0;
        let selection: Vec<Value> = objects
            .iter()
            .filter(|o| self.selection.contains(&o.id))
            .map(|o| {
                let (a, b) = o.world_bounds();
                json!({"id": o.id, "name": o.name, "size": [round(b.x - a.x), round(b.y - a.y), round(b.z - a.z)]})
            })
            .collect();
        let sliced = if self.resin() { self.resin_result.is_some() } else { self.fdm_result.is_some() };
        let stage = if self.stage == super::Stage::Preview { "preview" } else { "prepare" };
        json!({"printer": if self.resin() { "resin" } else { "fdm" }, "stage": stage, "selection": selection, "objects": objects.len(), "sliced": sliced})
    }

    fn plugin_uses(&self) -> &std::collections::BTreeMap<String, crate::profiles::PluginUse> {
        if self.resin() { &self.resin_process.plugins } else { &self.fdm_process.plugins }
    }

    /// Sends an event to a plugin's `hs_event` and does what it answers.
    fn plugin_event(&mut self, ctx: &egui::Context, p: &Arc<Plugin>, card: Option<&str>, kind: &str, target: &str, value: Value) {
        let key = card.map(|c| (p.id().to_owned(), c.to_owned()));
        let (values, state) = key.as_ref().and_then(|k| self.plugin_cards.get(k)).map(|s| (s.values.clone(), s.state.clone())).unwrap_or_default();
        let given = self.plugin_uses().get(p.id()).map(|u| u.params.clone()).unwrap_or_default();
        let params = p.manifest.resolve(&given).unwrap_or_else(|_| p.manifest.resolve(&Map::new()).unwrap_or_default());
        let event = json!({"type": kind, "card": card, "target": target, "value": value, "values": values, "state": state, "params": params, "context": self.plugin_context()});
        match p.event(&event, &Default::default()) {
            Ok(answer) => self.plugin_answer(ctx, p, key, &answer, kind != "selection"),
            Err(e) => match key {
                Some(k) => self.plugin_cards.entry(k).or_default().failed = Some(e),
                None => self.toast(ctx, ToastKind::Bad, e),
            },
        }
    }

    /// Takes in a plugin's answer: new items, kept state, a message and commands to run.
    fn plugin_answer(&mut self, ctx: &egui::Context, p: &Arc<Plugin>, key: Option<(String, String)>, answer: &Value, may_run: bool) {
        let name = p.manifest.name.clone();
        let message = answer.get("message").and_then(Value::as_str).map(|m| m.chars().take(2000).collect::<String>());
        match key {
            Some(k) => {
                let s = self.plugin_cards.entry(k).or_default();
                s.failed = None;
                if let Some(list) = answer.get("items") {
                    s.items = items::parse(list);
                    s.values = items::values(&s.items, &s.values);
                }
                if let Some(st) = answer.get("state") {
                    if serde_json::to_vec(st).map_or(usize::MAX, |b| b.len()) <= items::MAX_STATE {
                        s.state = st.clone();
                    } else {
                        s.failed = Some(format!("The plugin {name} wanted to keep more than {} MiB.", items::MAX_STATE >> 20));
                    }
                }
                if let Some(m) = message {
                    s.message = m;
                }
            }
            None => {
                if let Some(m) = message.filter(|m| !m.is_empty()) {
                    self.toast(ctx, ToastKind::Info, m);
                }
            }
        }
        let Some(list) = answer.get("commands") else { return };
        if list.as_array().is_some_and(|l| l.is_empty()) {
            return;
        }
        let refused = if !may_run {
            Some("it can't run commands when the selection changes".to_string())
        } else if !p.manifest.has("commands") {
            Some("it didn't ask for the permission to run commands".to_string())
        } else {
            None
        };
        let run = match refused {
            Some(why) => Err(why),
            None => commands::parse(list, &p.manifest.command_allowlist),
        };
        match run.and_then(|cmds| self.run_plugin_commands(ctx, p, cmds)) {
            Ok(()) => {}
            Err(e) => self.toast(ctx, ToastKind::Bad, format!("{name}: {e}")),
        }
    }

    /// Runs the commands of one answer. Settings are checked first, so a wrong one stops them
    /// all; changes to the plate are one undo step.
    fn run_plugin_commands(&mut self, ctx: &egui::Context, p: &Arc<Plugin>, cmds: Vec<Command>) -> Result<(), String> {
        let (mut fdm, mut resin) = (self.fdm_process.clone(), self.resin_process.clone());
        for c in &cmds {
            if let Command::SettingSet { key, value } = c {
                if self.resin() {
                    resin = commands::set_field(&resin, key, value)?;
                } else {
                    fdm = commands::set_field(&fdm, key, value)?;
                }
            }
        }
        let undo = std::mem::take(&mut self.undo);
        let before = (self.plates.clone(), self.active);
        let mut plate_changed = false;
        let mut slice = false;
        for c in cmds {
            plate_changed |= c.changes_plate();
            match c {
                Command::SettingSet { .. } => {}
                Command::ParamsSet(values) => {
                    let uses = if self.resin() { &mut self.resin_process.plugins } else { &mut self.fdm_process.plugins };
                    let u = uses.entry(p.id().to_owned()).or_default();
                    for (k, v) in values {
                        if let Some(v) = p.manifest.params.get(&k).and_then(|param| param.check(&v)) {
                            u.params.insert(k, v);
                        }
                    }
                }
                Command::ObjectAdd { name, mesh } => self.add_shape(&name, mesh),
                Command::ObjectSelect(ids) => {
                    let ids: Vec<u64> = ids.into_iter().filter(|id| self.plate().objects.iter().any(|o| o.id == *id)).collect();
                    self.selection = ids;
                }
                Command::PlateArrange => self.arrange_now(ctx),
                Command::SliceStart => slice = true,
                Command::Toast { text, tone } => {
                    let kind = match tone {
                        Tone::Info => ToastKind::Info,
                        Tone::Warn => ToastKind::Warn,
                        Tone::Bad => ToastKind::Bad,
                    };
                    self.toast(ctx, kind, text);
                }
                Command::UiOpen(what) => {
                    self.open_window(&what);
                }
            }
        }
        // The settings go in after the rest, so a plugin's own params set above stay.
        let plugins = (std::mem::take(&mut self.fdm_process.plugins), std::mem::take(&mut self.resin_process.plugins));
        self.fdm_process = fdm;
        self.resin_process = resin;
        self.fdm_process.plugins = plugins.0;
        self.resin_process.plugins = plugins.1;
        self.undo = undo;
        if plate_changed {
            self.undo.push(before);
            if self.undo.len() > 60 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        if slice && self.job.is_none() {
            self.start_slice();
        }
        Ok(())
    }

    /// Puts every card a plugin adds next to the model tools into the side panels, at the end
    /// of the right one, so it can be folded and moved like the app's own cards.
    pub(super) fn dock_plugin_cards(&mut self) {
        for p in &self.plugins.plugins {
            for c in p.manifest.contributes.cards.iter().filter(|c| c.place == Place::Object) {
                let sec = super::dock::Section::plugin(p.id(), &c.id);
                if !self.layout.left.contains(&sec) && !self.layout.right.contains(&sec) {
                    self.layout.right.push(sec);
                }
            }
        }
    }

    /// The plugin and its card behind a docked card, if that plugin is on and the card shows
    /// for this kind of printer.
    pub(super) fn docked_plugin_card(&self, sec: &super::dock::Section) -> Option<(Arc<Plugin>, Card)> {
        let resin = self.resin();
        self.plugins.plugins.iter().find_map(|p| {
            let c = p.manifest.contributes.cards.iter().find(|c| c.place == Place::Object && c.printer.shows(resin) && super::dock::Section::plugin(p.id(), &c.id) == *sec)?;
            Some((Arc::clone(p), c.clone()))
        })
    }

    /// What a docked plugin card holds; its title is on the card's own bar.
    pub(super) fn plugin_card_body(&mut self, ui: &mut egui::Ui, sec: &super::dock::Section) {
        let Some((p, c)) = self.docked_plugin_card(sec) else { return };
        if c.dynamic {
            self.dynamic_card(ui, &p, &c, false);
        } else {
            self.plugin_param_card(ui, &p, &c, false);
        }
    }

    /// The cards plugins add at `place` for this kind of printer, `width` wide in the right
    /// panel. Cards in the print settings that only show params are drawn by the Plugins tab.
    pub(super) fn plugin_cards_at(&mut self, ui: &mut egui::Ui, place: Place, width: f32) -> usize {
        let resin = self.resin();
        let cards: Vec<(Arc<Plugin>, Card)> = self
            .plugins
            .plugins
            .iter()
            .flat_map(|p| p.manifest.contributes.cards.iter().filter(|c| c.place == place && c.printer.shows(resin)).map(move |c| (Arc::clone(p), c.clone())))
            .filter(|(_, c)| c.dynamic || place != Place::Settings)
            .collect();
        for (p, c) in &cards {
            if place == Place::Settings {
                self.dynamic_card(ui, p, c, true);
                continue;
            }
            // In the right panel a card gets the same frame as the cards around it.
            ui.add_space(8.0);
            let frame = egui::Frame::new().fill(ui_card()).stroke(egui::Stroke::new(1.0, ui_card_line())).corner_radius(6.0).inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 8 });
            let inner = (width - 18.0).max(60.0);
            frame.show(ui, |ui| {
                ui.set_min_width(inner);
                ui.set_max_width(inner);
                if c.dynamic {
                    self.dynamic_card(ui, p, c, true);
                } else {
                    self.plugin_param_card(ui, p, c, true);
                }
            });
        }
        cards.len()
    }

    /// A card whose items come from the plugin, under its title when `heading` is set.
    fn dynamic_card(&mut self, ui: &mut egui::Ui, p: &Arc<Plugin>, c: &Card, heading: bool) {
        let key = (p.id().to_owned(), c.id.clone());
        let m = &p.manifest;
        if heading {
            section(ui, m.tr(&c.title));
        }
        let mut s = self.plugin_cards.remove(&key).unwrap_or_default();
        let mut events = Vec::new();
        if !s.opened {
            s.opened = true;
            events.push(CardEvent { kind: "open", target: String::new(), value: Value::Null });
        }
        // Only models still on the plate count: Undo can leave a removed one's id selected.
        let selected: Vec<u64> = self.selection.iter().copied().filter(|id| self.plate().objects.iter().any(|o| o.id == *id)).collect();
        if c.selection && s.seen.as_ref() != Some(&selected) {
            if s.seen.is_some() {
                events.push(CardEvent { kind: "selection", target: String::new(), value: Value::Null });
            }
            s.seen = Some(selected);
        }
        if let Some(e) = &s.failed {
            ui.label(RichText::new(e).small().color(Color32::from_rgb(230, 110, 100)));
        }
        let salt = egui::Id::NULL.with(("plugin_card", &key));
        draw_items(ui, &s.items, &mut s.values, &mut events, m, salt);
        if !s.message.is_empty() {
            ui.label(RichText::new(m.tr(&s.message)).small().color(ui_dim()));
        }
        self.plugin_cards.insert(key, s);
        let ctx = ui.ctx().clone();
        for e in events {
            self.plugin_event(&ctx, p, Some(&c.id), e.kind, &e.target, e.value);
        }
    }

    /// The toolbar buttons plugins add, below the built-in ones.
    pub(super) fn plugin_toolbar(&self) -> Vec<(Arc<Plugin>, ToolbarButton)> {
        self.plugins.plugins.iter().flat_map(|p| p.manifest.contributes.toolbar.iter().map(move |b| (Arc::clone(p), b.clone()))).collect()
    }

    /// Draws one plugin toolbar button and runs it when clicked.
    pub(super) fn plugin_tool_button(&mut self, ui: &mut egui::Ui, p: &Arc<Plugin>, b: &ToolbarButton) {
        let accent = self.accent();
        let tip = if b.tip.is_empty() { p.manifest.name.clone() } else { p.manifest.tr(&b.tip).to_string() };
        let clicked = match named_icon(&b.icon) {
            Some(icon) => icon_button(ui, icon, false, accent, &tip).clicked(),
            None => {
                let outline = self.plugin_icons.entry(b.icon.clone()).or_insert_with(|| svg_outline(&b.icon)).clone();
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
                let resp = resp.on_hover_text(&tip);
                let painter = ui.painter();
                if resp.hovered() {
                    painter.rect_filled(rect, 5.0, Color32::from_rgb(52, 58, 70));
                }
                let color = if resp.hovered() { Color32::WHITE } else { CANVAS_DIM };
                let inner = rect.shrink(7.0);
                match outline {
                    Some(loops) => {
                        for l in loops {
                            let pts: Vec<Pos2> = l.iter().map(|v| inner.center() + *v * (inner.width() * 0.5)).collect();
                            painter.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.3, color)));
                        }
                    }
                    None => draw_icon(painter, inner, Icon::Plus, color),
                }
                resp.clicked()
            }
        };
        if clicked {
            let ctx = ui.ctx().clone();
            self.plugin_click(&ctx, p, &b.id);
        }
    }
}

/// A plugin's items for one menu, with command ids `plugin/<plugin id>/<item id>`. A
/// generator without menu items of its own is in the Add menu, and a mesh tool's items are all
/// in the right-click menu of a model (`Model`); a mesh tool without items has one of its name
/// there and in the Plugins menu.
fn plugin_items(p: &Plugin, menu: &str) -> Vec<Node> {
    let m = &p.manifest;
    let entry = |id: &str, label: &str| -> Node { Item::new(CommandRef::new(format!("plugin/{}/{id}", m.id)), m.tr(label)).english(label).into() };
    let tool = m.kind == Kind::MeshTool && menu == "Model";
    let mut out: Vec<Node> = m.contributes.menu.iter().filter(|i| i.menu == menu || tool).map(|i| entry(&i.id, &i.label)).collect();
    let auto = matches!((m.kind, menu), (Kind::Generator, "Add") | (Kind::MeshTool, "Model" | "Plugins"));
    if auto && m.contributes.menu.is_empty() {
        let label = if m.params.0.is_empty() { m.name.clone() } else { format!("{}…", m.name) };
        out.push(entry("run", &label));
    }
    out
}

/// Rows for a plugin's values, as the model plugins ask for them before they run.
fn param_rows(ui: &mut egui::Ui, m: &crate::plugins::manifest::Manifest, values: &mut Map<String, Value>) {
    use crate::plugins::manifest::ParamType;
    egui::Grid::new(("plugin_values", &m.id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        for (name, p) in &m.params.0 {
            let label = ui.label(m.tr(p.shown_name(name)));
            if !p.tip.is_empty() {
                label.on_hover_text(m.tr(&p.tip));
            }
            let v = values.get(name).cloned().unwrap_or_else(|| p.default_value());
            let new = match p.kind {
                ParamType::Number | ParamType::Int => {
                    let mut x = v.as_f64().unwrap_or(0.0);
                    let mut drag = egui::DragValue::new(&mut x).range(p.min.unwrap_or(-1e6)..=p.max.unwrap_or(1e6)).speed(if p.kind == ParamType::Int { 1.0 } else { 0.1 });
                    if p.kind == ParamType::Int {
                        drag = drag.max_decimals(0);
                    }
                    if !p.unit.is_empty() {
                        drag = drag.suffix(format!(" {}", m.tr(&p.unit)));
                    }
                    ui.add(drag);
                    if p.kind == ParamType::Int { Value::from(x.round() as i64) } else { Value::from(x) }
                }
                ParamType::Bool => {
                    let mut b = v.as_bool().unwrap_or(false);
                    ui.checkbox(&mut b, "");
                    Value::Bool(b)
                }
                ParamType::Choice => {
                    let mut c = v.as_str().unwrap_or_default().to_string();
                    egui::ComboBox::from_id_salt(("plugin_value", &m.id, name)).selected_text(m.tr(&c)).show_ui(ui, |ui| {
                        for o in &p.options {
                            ui.selectable_value(&mut c, o.clone(), m.tr(o));
                        }
                    });
                    Value::String(c)
                }
                ParamType::String | ParamType::Color => {
                    let mut t = v.as_str().unwrap_or_default().to_string();
                    ui.text_edit_singleline(&mut t);
                    Value::String(t)
                }
            };
            if let Some(ok) = p.check(&new) {
                values.insert(name.clone(), ok);
            }
            ui.end_row();
        }
    });
}

/// The app's icon a toolbar button names, if it names one.
fn named_icon(name: &str) -> Option<Icon> {
    Some(match name {
        "move" => Icon::Move,
        "rotate" => Icon::Rotate,
        "scale" => Icon::Scale,
        "lay-flat" => Icon::LayFlat,
        "cut" => Icon::Cut,
        "support" => Icon::Support,
        "drain" => Icon::Drain,
        "measure" => Icon::Measure,
        "paint" => Icon::Paint,
        "arrange" => Icon::Arrange,
        "orient" => Icon::Orient,
        "plus" => Icon::Plus,
        "eye" => Icon::Eye,
        "trash" => Icon::Trash,
        "home" => Icon::Home,
        "layers" => Icon::Layers,
        "close" => Icon::Close,
        "undo" => Icon::Undo,
        _ => return None,
    })
}

/// The filled shapes of a small SVG as outlines that fit a -1..1 square, y down as on screen.
fn svg_outline(svg: &str) -> Option<Vec<Vec<Vec2>>> {
    let region = crate::meshops::svg_region(svg, 0.0).ok()?;
    let (lo, hi) = crate::geom::bbox(&region)?;
    let size = (hi.x - lo.x).max(hi.y - lo.y);
    if size <= 1e-9 {
        return None;
    }
    let mid = (lo + hi) * 0.5;
    let loops = region
        .iter()
        .map(|l| {
            l.iter()
                .map(|q| {
                    let v = (crate::geom::from_pt(q) - mid) * (2.0 / size);
                    Vec2::new(v.x as f32, -v.y as f32)
                })
                .collect()
        })
        .collect();
    Some(loops)
}

/// Draws a card's items. A change goes into `values` at once; it is sent to the plugin when the
/// person lets go of a slider or leaves a text field, not on every frame.
fn draw_items(ui: &mut egui::Ui, list: &[CardItem], values: &mut Map<String, Value>, events: &mut Vec<CardEvent>, m: &crate::plugins::manifest::Manifest, salt: egui::Id) {
    for (n, item) in list.iter().enumerate() {
        let salt = salt.with(n);
        match item {
            CardItem::Heading(t) => {
                ui.add_space(4.0);
                ui.label(RichText::new(m.tr(t)).strong().color(ui_strong()));
            }
            CardItem::Text(t) => {
                ui.label(m.tr(t));
            }
            CardItem::Separator => {
                ui.separator();
            }
            CardItem::Button { id, label, enabled } => {
                if ui.add_enabled(*enabled, egui::Button::new(m.tr(label))).clicked() {
                    events.push(CardEvent { kind: "click", target: id.clone(), value: Value::Null });
                }
            }
            CardItem::Number { id, label, min, max, step, unit, whole, .. } => {
                let mut v = values.get(id).and_then(Value::as_f64).unwrap_or(0.0);
                ui.horizontal(|ui| {
                    ui.label(m.tr(label));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut drag = egui::DragValue::new(&mut v).range(*min..=*max).speed(*step);
                        if *whole {
                            drag = drag.max_decimals(0);
                        }
                        if !unit.is_empty() {
                            drag = drag.suffix(format!(" {}", m.tr(unit)));
                        }
                        let r = ui.add(drag);
                        if r.changed() {
                            let shown = if *whole { Value::from(v.round() as i64) } else { Value::from(v) };
                            values.insert(id.clone(), shown);
                        }
                        if (r.changed() && !r.dragged()) || r.drag_stopped() {
                            events.push(CardEvent { kind: "change", target: id.clone(), value: values.get(id).cloned().unwrap_or_default() });
                        }
                    });
                });
            }
            CardItem::Bool { id, label, .. } => {
                let mut v = values.get(id).and_then(Value::as_bool).unwrap_or(false);
                if ui.checkbox(&mut v, m.tr(label)).changed() {
                    values.insert(id.clone(), Value::Bool(v));
                    events.push(CardEvent { kind: "change", target: id.clone(), value: Value::Bool(v) });
                }
            }
            CardItem::Choice { id, label, options, .. } => {
                let mut v = values.get(id).and_then(Value::as_str).unwrap_or_default().to_string();
                let before = v.clone();
                ui.horizontal(|ui| {
                    ui.label(m.tr(label));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_salt(salt).selected_text(m.tr(&v)).width(128.0).show_ui(ui, |ui| {
                            for o in options {
                                ui.selectable_value(&mut v, o.clone(), m.tr(o));
                            }
                        });
                    });
                });
                if v != before {
                    values.insert(id.clone(), Value::String(v.clone()));
                    events.push(CardEvent { kind: "change", target: id.clone(), value: Value::String(v) });
                }
            }
            CardItem::Field { id, label, multiline, .. } => {
                let mut v = values.get(id).and_then(Value::as_str).unwrap_or_default().to_string();
                if !label.is_empty() {
                    ui.label(m.tr(label));
                }
                let edit = if *multiline { egui::TextEdit::multiline(&mut v).desired_rows(3) } else { egui::TextEdit::singleline(&mut v) };
                let r = ui.add(edit.id(salt).desired_width(ui.available_width()));
                if r.changed() {
                    values.insert(id.clone(), Value::String(v.clone()));
                }
                if r.lost_focus() {
                    events.push(CardEvent { kind: "change", target: id.clone(), value: Value::String(v) });
                }
            }
            CardItem::Row(inner) => {
                ui.horizontal_wrapped(|ui| draw_items(ui, inner, values, events, m, salt));
            }
            CardItem::Group { label, items: inner, open } => {
                egui::CollapsingHeader::new(m.tr(label)).id_salt(salt).default_open(*open).show(ui, |ui| draw_items(ui, inner, values, events, m, salt));
            }
        }
    }
}

impl App {
    /// `--plugin-run` with a generator or a mesh tool: adds its model, or changes every model on
    /// the plate, before anything is sliced.
    pub(super) fn run_model_plugin_now(&mut self, ctx: &egui::Context, p: Plugin, values: &Map<String, Value>) -> Result<(), String> {
        use crate::plugins::hooks::mesh;
        let params = p.manifest.resolve(values)?;
        let (bx, by) = self.bed();
        let context = mesh::context(p.manifest.kind, "run", if self.resin() { "resin" } else { "fdm" }, [bx, by, self.build_height()]);
        if p.manifest.kind == Kind::Generator {
            let m = mesh::generate(&p, &params, context, &Default::default())?;
            self.finish_import(ctx, vec![(p.manifest.name.clone(), m, Vec::new())], Vec::new());
            return Ok(());
        }
        let jobs: Vec<(u64, Arc<crate::mesh::Mesh>)> = self.plate().objects.iter().map(|o| (o.id, Arc::clone(&o.mesh))).collect();
        for (id, model) in jobs {
            let m = mesh::transform(&p, &model, &params, context.clone(), &Default::default())?;
            if let Some(o) = self.plate_mut().objects.iter_mut().find(|o| o.id == id) {
                o.report = m.report();
                o.mesh = Arc::new(m);
                o.mesh_id = crate::scene::next_id();
                o.clear_paint(crate::scene::Channel::Filament);
                o.clear_paint(crate::scene::Channel::Marks);
            }
        }
        Ok(())
    }
}
