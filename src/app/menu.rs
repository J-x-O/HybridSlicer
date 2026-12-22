//! The menu bar (craft-menu): drawn like a desktop app's menus, with the
//! shortcuts in their own column. A press on a title opens its menu, moving
//! onto another title opens that one, submenus open on hover, and the arrow
//! keys, Alt and F10 work as in other programs. `craft.rs` hands the bar to the
//! craft-ui runtime, and a choice comes back as a fired command.
//!
//! Each item runs a command id. `key.<id>` is a command that also has a key
//! ([`Command`]), so its shortcut shows in the menu; the rest are menu-only.
//! One of a list (a theme, a language, a view) ends in its number: `view.theme.2`.

use super::theme::Theme;
use super::*;
use crate::i18n::tr;
use crate::keys::{Binding, Command};
use crate::shapes;
use craft_menu::{Chord, CommandRef, Item, ItemRole, Menu, MenuBar, MenuBarUi, MenuRole, Node};

/// The four ways to look at the plate from a side: name, yaw, pitch.
const VIEWS: [(&str, f32, f32); 4] = [
    ("From the top", 0.0, 1.5697963),
    ("From the front", 0.0, 0.0),
    ("From the right", std::f32::consts::FRAC_PI_2, 0.0),
    ("From the back", std::f32::consts::PI, 0.0),
];

/// The calibration pieces for each kind of printer: command id and label.
const FDM_CALIBRATIONS: [(&str, &str); 13] = [
    ("calibrate.temperature", "Temperature tower"),
    ("calibrate.flow", "Flow test"),
    ("calibrate.flow_fine", "Flow test, fine"),
    ("calibrate.retraction", "Retraction test"),
    ("calibrate.pressure_advance", "Pressure advance tower"),
    ("calibrate.pa_lines", "Pressure advance lines…"),
    ("calibrate.pa_pattern", "Pressure advance pattern…"),
    ("calibrate.max_flow", "Max flow tower"),
    ("calibrate.speed_ripple", "Speed ripple tower…"),
    ("calibrate.shaper_frequency", "Input shaper frequency tower…"),
    ("calibrate.shaper_damping", "Input shaper damping tower…"),
    ("calibrate.cornering", "Cornering tower…"),
    ("calibrate.first_layer", "First layer test"),
];

fn chord(b: &Binding) -> Option<Chord> {
    let key = craft_keymap::Key::from_egui(b.key)?;
    Some(Chord { mods: craft_keymap::Mods { cmd: b.ctrl, ctrl: false, alt: b.alt, shift: b.shift }, key })
}

fn item(id: &str, label: &str) -> Item {
    Item::new(CommandRef::new(id), tr(label)).english(label)
}

/// One of a list, translated: its number ends the command id.
fn with(id: &str, n: usize, label: &str) -> Item {
    numbered(id, n, tr(label)).english(label)
}

/// One of a list, shown as it is (a language's own name).
fn numbered(id: &str, n: usize, label: &str) -> Item {
    Item::new(CommandRef::new(format!("{id}.{n}")), label)
}

impl App {
    /// An item for a command with a key, showing that key.
    fn keyed(&self, c: Command, label: &str) -> Item {
        let it = Item::new(CommandRef::new(format!("key.{}", c.id())), tr(label)).english(label);
        match self.keys.bindings(c).first().and_then(chord) {
            Some(ch) => it.shortcut(ch),
            None => it,
        }
    }

    /// The menus as they are now, before craft-menu lays them out.
    pub(super) fn menu_bar(&self, fullscreen: bool) -> MenuBar {
        let selected = !self.selection.is_empty();
        let has_result = if self.resin() { self.resin_result.is_some() } else { self.fdm_result.is_some() };
        let mut file = vec![
            item("file.new", "New project").into(),
            self.keyed(Command::AddModels, "Add models…").into(),
            item("file.open", "Open project…").into(),
            Node::Separator,
            self.keyed(Command::SaveProject, "Save project").into(),
            self.keyed(Command::SaveProjectAs, "Save project as…").into(),
            Node::Separator,
            self.keyed(Command::SavePrint, "Save print…").into(),
            item("file.save_stl", "Save plate as STL…").into(),
            item("file.save_selection_stl", "Save selection as STL…").enabled(selected).into(),
        ];
        if !self.resin() {
            file.push(item("file.send", "Send to network printer…").into());
        }
        file.push(Node::Separator);
        file.push(self.keyed(Command::Preferences, "Preferences…").role(ItemRole::Settings).into());
        file.push(Node::Separator);
        file.push(item("file.quit", "Quit").role(ItemRole::Quit).into());

        let mirror = ["Left-right (X)", "Front-back (Y)", "Top-bottom (Z)"].iter().enumerate().map(|(k, name)| with("edit.mirror", k, name).enabled(selected).into()).collect();
        let edit = vec![
            self.keyed(Command::Undo, "Undo").enabled(!self.undo.is_empty()).into(),
            self.keyed(Command::Redo, "Redo").enabled(!self.redo.is_empty()).into(),
            Node::Separator,
            self.keyed(Command::SelectAll, "Select all").into(),
            self.keyed(Command::Duplicate, "Duplicate").enabled(selected).into(),
            item("edit.merge", "Merge into one").enabled(self.selection.len() > 1).into(),
            Node::submenu(tr("Mirror"), mirror).english("Mirror"),
            self.keyed(Command::Delete, "Delete").enabled(selected).into(),
            Node::Separator,
            self.keyed(Command::ArrangeSelection, "Arrange the selection").enabled(selected).into(),
            self.keyed(Command::Arrange, "Arrange the plate").into(),
            item("edit.clear", "Clear the plate").into(),
            Node::Separator,
            // The same as the Slice plate and Save G-code buttons at the top, so the Help search finds them too.
            self.keyed(Command::Slice, "Slice plate").enabled(self.job.is_none()).into(),
            // Its own id: the File menu already holds the keyed Save print command, and an id is only allowed once.
            item("edit.save_print", if self.resin() { "Save print…" } else { "Save G-code…" }).enabled(self.job.is_none() && has_result).into(),
            Node::Separator,
            // The same dialogs as the Edit buttons beside the printer and the material.
            item("edit.printer", "Edit printer…").into(),
            item("edit.material", if self.resin() { "Edit resin…" } else { "Edit filament…" }).into(),
        ];

        // The same as the Filament and Resin switch and the Prepare and Preview switch at the top.
        let mut view: Vec<Node> = [(Mode::Filament, "Filament"), (Mode::Resin, "Resin")]
            .iter()
            .enumerate()
            .map(|(k, (mode, name))| with("view.mode", k, name).radio(self.mode == *mode).into())
            .collect();
        view.push(Node::Separator);
        view.extend([(Stage::Prepare, "Prepare"), (Stage::Preview, "Preview")].iter().enumerate().map(|(k, (stage, name))| Node::from(with("view.stage", k, name).radio(self.stage == *stage))));
        view.push(Node::Separator);
        view.push(self.keyed(Command::HomeView, "Home view").into());
        view.extend(VIEWS.iter().enumerate().map(|(k, (name, ..))| with("view.from", k, name).into()));
        view.push(Node::Separator);
        view.push(item("view.overhangs", "Highlight overhangs").check(self.show_overhang).into());
        view.push(self.keyed(Command::Fullscreen, "Full screen").check(fullscreen).into());
        view.push(self.keyed(Command::ToggleAgent, "Agent").check(self.prefs.agent.shown).into());
        view.push(Node::Separator);
        let themes = Theme::ALL.iter().enumerate().map(|(k, t)| with("view.theme", k, t.label()).radio(self.prefs.appearance.theme == *t).into()).collect();
        view.push(Node::submenu(tr("Theme"), themes).english("Theme").role(ItemRole::Appearance));
        let chosen = self.prefs.general.language.as_str();
        let mut langs: Vec<Node> = vec![item("view.language_auto", "System language").radio(chosen == crate::i18n::AUTO).into(), Node::Separator];
        langs.extend(crate::i18n::languages().into_iter().enumerate().map(|(k, (code, name))| numbered("view.language", k, name).radio(chosen == code).into()));
        view.push(Node::submenu(tr("Language"), langs).english("Language").role(ItemRole::Language));
        view.push(item("view.system_title_bar", "Use system title bar").check(self.prefs.appearance.system_title_bar).into());
        view.push(Node::Separator);
        view.push(item("view.restore_layout", "Restore default layout").into());

        let mut add = vec![
            item("add.bear", "Starter bear").into(),
            item("add.cube", "Cube, 20 mm").into(),
            item("add.cylinder", "Cylinder, 20 mm wide").into(),
            item("add.sphere", "Sphere, 20 mm").into(),
        ];
        add.extend(self.plugin_menu_items("Add"));

        let mut calibrate: Vec<Node> = if self.resin() {
            vec![item("calibrate.exposure", "Exposure test piece").into()]
        } else {
            FDM_CALIBRATIONS.iter().map(|(id, label)| item(id, label).into()).collect()
        };
        calibrate.extend(self.plugin_menu_items("Calibrate"));

        let update = match self.updates.available() {
            Some(v) => tr("Update to {version}…").replace("{version}", &v),
            None => tr("Check for updates…").to_string(),
        };
        let help = vec![
            item("help.shortcuts", "Keyboard shortcuts").into(),
            Item::new(CommandRef::new("help.update"), update).english("Check for updates…").into(),
            item("help.update_at_start", "Check for updates at start").check(self.prefs.updates.check_at_start).into(),
            Node::Separator,
            item("help.about", "About HybridSlicer").role(ItemRole::About).into(),
        ];

        MenuBar::new(vec![
            Menu::new(tr("File"), file).english("File").role(MenuRole::File),
            Menu::new(tr("Edit"), edit).english("Edit").role(MenuRole::Edit),
            Menu::new(tr("View"), view).english("View").role(MenuRole::View),
            Menu::new(tr("Add"), add).english("Add"),
            Menu::new(tr("Calibrate"), calibrate).english("Calibrate"),
            Menu::new(tr("Plugins"), self.plugins_menu()).english("Plugins"),
            Menu::new(tr("Help"), help).english("Help").role(MenuRole::Help),
        ])
    }

    /// Draw the menu bar in the current row. The Help menu starts with a search field that finds
    /// any command of the bar (at most 15 found, above the menu's own entries).
    /// It gets the room its titles took last frame, so the
    /// mode switches follow right after it; what is chosen comes back through the runtime.
    /// The menu bar in at most `room` points: the menus that don't fit fold into "…", or all into one
    /// "Menu" when even that is too much (craft-menu does the folding).
    pub(super) fn menu_bar_ui(&mut self, ui: &mut egui::Ui, room: f32) {
        let id = menu_natural_id();
        let width = menu_natural(ui.ctx()).min(room.max(0.0));
        let height = ui.available_height();
        let keyboard = self.capturing.is_none();
        let shown = ui
            .allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                // In a stack, the bar folds the menus that don't fit its width into "…".
                use craft_ui::contract::ShowContainer as _;
                craft_ui::layout_components::Stack::new().show(ui, |ui, _| MenuBarUi::new(&self.craft.bar).help_search(true).keyboard(keyboard).show(ui)).inner
            })
            .inner;
        let natural = shown.map_or(0.0, |s| s.natural);
        if natural.is_finite() && natural > 0.0 && (natural - menu_natural(ui.ctx())).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(id, natural));
            ui.ctx().request_repaint();
        }
    }

    /// The right-click menu of the plate: what can be done with the models chosen, then with the
    /// plate. Drawn like the menu bar's menus (`context.rs`), with the keys shown.
    pub(super) fn plate_menu(&self) -> Vec<Node> {
        let mut nodes = Vec::new();
        if !self.selection.is_empty() {
            let mirror = ["Left-right (X)", "Front-back (Y)", "Top-bottom (Z)"].iter().enumerate().map(|(k, name)| with("edit.mirror", k, name).into()).collect();
            nodes.push(self.keyed(Command::Duplicate, "Duplicate").into());
            nodes.push(Node::submenu(tr("Mirror"), mirror).english("Mirror"));
            nodes.push(self.keyed(Command::Delete, "Delete").into());
            nodes.push(self.keyed(Command::Orient, "Auto-orient").into());
            nodes.push(item("model.repair", "Repair").into());
            nodes.push(item("model.split", "Split into parts").into());
            nodes.extend(self.plugin_menu_items("Model"));
            if self.selection.len() > 1 {
                nodes.push(item("edit.merge", "Merge into one").into());
            }
            nodes.push(item("file.save_selection_stl", "Save selection as STL…").into());
            nodes.push(Node::Separator);
        }
        nodes.push(self.keyed(Command::AddModels, "Add models…").into());
        if !self.selection.is_empty() {
            nodes.push(self.keyed(Command::ArrangeSelection, "Arrange the selection").into());
        }
        nodes.push(self.keyed(Command::Arrange, "Arrange the plate").into());
        nodes
    }

    /// The plate view as the window's document canvas, claiming every bound key (`craft.rs`).
    pub(super) fn canvas_keys(&self) -> craft_ui::runtime::focus::KeyUse {
        let chords = Command::ALL.iter().flat_map(|c| self.keys.bindings(*c).iter().filter_map(chord)).collect();
        super::craft::canvas_keys(chords)
    }

    pub(super) fn run_menu(&mut self, ctx: &egui::Context, command: &CommandRef) {
        if command.id == super::craft::TAB {
            let bare_tab = |b: &Binding| b.key == egui::Key::Tab && !b.ctrl && !b.alt && !b.shift;
            if let Some(c) = Command::ALL.into_iter().find(|c| self.keys.bindings(*c).iter().any(bare_tab)) {
                self.run_command(c, ctx);
            }
            return;
        }
        if let Some(c) = command.id.strip_prefix("key.").and_then(Command::from_id) {
            self.run_command(c, ctx);
            return;
        }
        // A plugin's own item: its ids may end in a number, so it is read before that is split off.
        if let Some(what) = command.id.strip_prefix("plugin/") {
            self.run_plugin_item(ctx, what);
            return;
        }
        let (id, n) = super::craft::split_index(&command.id);
        if self.run_plugin_menu(ctx, id) {
            return;
        }
        match id {
            "file.new" => {
                self.clear_plate();
                self.project_path = None;
            }
            "file.open" => self.open_project(ctx),
            "file.save_stl" => self.export_stl(ctx, false),
            "file.save_selection_stl" => self.export_stl(ctx, true),
            "file.send" => self.show_send = true,
            "file.quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "edit.merge" => self.merge_selected(ctx),
            "model.repair" => self.repair_selected(ctx),
            "model.split" => self.split_selected(ctx),
            "edit.mirror" => self.mirror_selected(n.min(2)),
            "edit.clear" => self.clear_plate(),
            "edit.save_print" => self.export_print(ctx),
            "edit.printer" => self.show_printer = true,
            "edit.material" => self.show_material = true,
            "view.mode" => {
                let mode = if n == 0 { Mode::Filament } else { Mode::Resin };
                if mode != self.mode {
                    self.set_mode(mode);
                }
            }
            "view.stage" => self.stage = if n == 0 { Stage::Prepare } else { Stage::Preview },
            "view.from" => {
                if let Some((_, yaw, pitch)) = VIEWS.get(n) {
                    self.camera.yaw = *yaw;
                    self.camera.pitch = *pitch;
                }
            }
            "view.overhangs" => self.show_overhang = !self.show_overhang,
            "view.theme" | "view.language" | "view.language_auto" => {
                if id == "view.theme" {
                    if let Some(t) = Theme::ALL.get(n) {
                        self.prefs.appearance.theme = *t;
                    }
                } else if id == "view.language_auto" {
                    self.prefs.general.language = crate::i18n::AUTO.into();
                } else if let Some((code, _)) = crate::i18n::languages().get(n) {
                    self.prefs.general.language = (*code).into();
                }
                self.prefs.apply(ctx);
                self.prefs.save();
            }
            "view.system_title_bar" => {
                self.prefs.appearance.system_title_bar = !self.prefs.appearance.system_title_bar;
                self.prefs.save();
                self.toast(ctx, super::ToastKind::Info, tr("The title bar changes when HybridSlicer starts again."));
            }
            "view.restore_layout" => {
                self.layout = super::dock::DockLayout::default();
                self.save_session();
            }
            "add.bear" => self.add_shape("Starter bear", shapes::starter_bear(0.5)),
            "add.cube" => self.add_shape("Cube", shapes::cube(20.0)),
            "add.cylinder" => self.add_shape("Cylinder", shapes::cylinder(10.0, 20.0)),
            "add.sphere" => self.add_shape("Sphere", shapes::sphere_mesh(10.0)),
            "calibrate.exposure" => self.apply_calibration(shapes::resin_exposure_test()),
            "calibrate.temperature" => {
                let fil = self.filaments[0].clone();
                self.apply_calibration(shapes::temperature_tower(&fil));
            }
            "calibrate.flow" => self.apply_calibration(shapes::flow_test()),
            "calibrate.retraction" => {
                let ret = self.fdm_printer.retract_length;
                self.apply_calibration(shapes::retraction_test(ret));
            }
            "calibrate.pressure_advance" => self.apply_calibration(shapes::pressure_advance_tower(0.1)),
            "calibrate.max_flow" => self.apply_calibration(shapes::max_volumetric_tower(5.0)),
            "calibrate.speed_ripple" => self.ask_calibration(shapes::CalTest::SpeedRipple),
            "calibrate.flow_fine" => self.apply_calibration(shapes::flow_test_fine()),
            "calibrate.pa_lines" => self.ask_calibration(shapes::CalTest::PressureAdvanceLines),
            "calibrate.pa_pattern" => self.ask_calibration(shapes::CalTest::PressureAdvancePattern),
            "calibrate.shaper_frequency" => self.ask_calibration(shapes::CalTest::ShaperFrequency),
            "calibrate.shaper_damping" => self.ask_calibration(shapes::CalTest::ShaperDamping),
            "calibrate.cornering" => self.ask_calibration(shapes::CalTest::Cornering),
            "calibrate.first_layer" => self.apply_calibration(shapes::first_layer_test()),
            "help.shortcuts" => self.show_shortcuts = true,
            "help.update" => self.updates.check_now(),
            "help.update_at_start" => {
                self.prefs.updates.check_at_start = !self.prefs.updates.check_at_start;
                self.prefs.save();
            }
            "help.about" => self.show_about = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_commands_round_trip_and_shortcuts_convert() {
        for c in Command::ALL {
            assert_eq!(Command::from_id(c.id()), Some(c));
        }
        let b = Binding::new(egui::Key::S, true, true, false);
        let ch = chord(&b).unwrap();
        assert!(ch.mods.cmd && ch.mods.shift && !ch.mods.alt);
        assert_eq!(ch.key, craft_keymap::Key::S);
    }
}

fn menu_natural_id() -> egui::Id {
    egui::Id::NULL.with("menu_bar_width")
}

/// The width the menu titles take side by side, as the bar measured it last.
pub(super) fn menu_natural(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(menu_natural_id())).unwrap_or(300.0)
}
