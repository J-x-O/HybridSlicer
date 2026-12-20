//! Plugins in the window: the Plugins menu, the Manage plugins window, installing a plugin (from
//! the menu or by dropping its `.wasm` file on the window) and asking the person first when the
//! plugin wants to do more than its own work. The plugins themselves are `crate::plugins`.

use super::theme::*;
use super::{App, ToastKind};
use crate::i18n;
use crate::plugins::{Plugin, PluginSet};
use craft_dialogs::FileDialog;
use craft_menu::{CommandRef, Item, Node};
use egui::RichText;
use std::path::PathBuf;
use std::sync::Arc;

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
    /// The Plugins menu.
    pub(super) fn plugins_menu(&self) -> Vec<Node> {
        vec![item("plugins.manage", "Manage plugins…").into(), item("plugins.install", "Install plugin…").into(), item("plugins.reload", "Reload plugins").into()]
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
        let dialog = FileDialog::open_many().filter("HybridSlicer plugins", &["wasm"]).title("Install plugin");
        self.dialogs.ask(dialog, super::dialogs::Pick::InstallPlugin);
    }

    pub fn reload_plugins(&mut self, ctx: &egui::Context) {
        self.plugins = PluginSet::installed();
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
                Ok(p) if p.manifest.permissions.is_empty() => self.install_plugin_now(ctx, f),
                Ok(p) => self.pending_installs.push(PendingInstall { file: f.clone(), plugin: Arc::new(p) }),
            }
        }
    }

    fn install_plugin_now(&mut self, ctx: &egui::Context, file: &std::path::Path) {
        match self.plugins.install(file) {
            Ok(p) => {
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
                ui.label(i18n::tr("No plugins are installed. A plugin is a .wasm file: install it here, or drop it on the window."));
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
                ui.label(RichText::new(format!("{}{by} · {}", i18n::tr(m.kind.label()), size_words(p.size))).small().color(ui_dim()));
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
            match self.plugins.remove(&id) {
                Ok(()) => self.toast(&ctx, ToastKind::Info, i18n::tr("Removed the plugin.")),
                Err(e) => self.toast(&ctx, ToastKind::Bad, e),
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
            ui.add_space(6.0);
            ui.label(RichText::new(i18n::tr("This plugin may:")).strong());
            for p in &m.permissions {
                ui.label(format!("• {}", i18n::tr(permission_words(p))));
                if p == "commands" {
                    for c in &m.command_allowlist {
                        ui.label(RichText::new(format!("    {c}")).monospace().small());
                    }
                }
            }
            ui.add_space(6.0);
            ui.label(RichText::new(i18n::tr("Plugins can't read or change your files or use the network.")).small().color(ui_dim()));
        });
        if answer != Answer::Open || !open {
            self.pending_installs.remove(0);
        }
        if answer == Answer::Picked(0) {
            self.install_plugin_now(&ctx, &file);
        }
    }
}
