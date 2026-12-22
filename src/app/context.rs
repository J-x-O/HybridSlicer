//! Right-click menus, drawn with craft-ui's menus as the menu bar's are, so they look and behave
//! the same: the same rows, highlight, shortcut column, marks and submenus, and the keys
//! (arrows, Enter, Escape) work in them.
//!
//! A menu is a list of craft-menu nodes, like the menu bar's ([`menu.rs`](super::menu)); the
//! command of the row chosen comes back to the caller.

use craft_menu::{CommandRef, ItemKind, Node};
use craft_ui::contract::{Props as _, Show as _, ShowContainer as _};
use craft_ui::display::Divider;
use craft_ui::menu::{Menu, MenuItem as Row};

/// Shows the menu that a right click on `opener` opens, named `label` for screen readers.
/// Returns the command of the row chosen this frame.
pub fn show(ui: &mut egui::Ui, opener: &egui::Response, label: &str, nodes: &[Node]) -> Option<CommandRef> {
    // craft-ui opens the menu wherever the right button is let go, also at the end of a drag.
    // Dragging with it moves the view, so a closed menu isn't shown the frame such a drag ends.
    if right_drag_ended(ui.ctx()) && !was_open(ui.ctx(), opener.id) {
        return None;
    }
    let shown = Menu::context(label.to_owned(), opener).show(ui, |ui, _| rows(ui, nodes)).inner;
    // The body runs only while the menu is open.
    let open = shown.is_some();
    ui.ctx().data_mut(|d| d.insert_temp(open_id(opener.id), open));
    shown.flatten()
}

/// Whether the menu of `opener` was open last frame, so the opener can leave out its tooltip.
pub fn was_open(ctx: &egui::Context, opener: egui::Id) -> bool {
    ctx.data(|d| d.get_temp(open_id(opener))).unwrap_or(false)
}

/// Whether the right button was let go this frame after moving too far for a click. Holding it
/// still for long is no drag.
fn right_drag_ended(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.button_released(egui::PointerButton::Secondary) && !i.pointer.could_any_button_be_click())
}

fn open_id(opener: egui::Id) -> egui::Id {
    opener.with("context_menu_open")
}

/// One level of a menu as craft-ui's rows. Returns the command chosen at any depth.
fn rows(ui: &mut egui::Ui, nodes: &[Node]) -> Option<CommandRef> {
    let mut chosen = None;
    for node in nodes {
        match node {
            Node::Separator => {
                Divider::horizontal().show(ui);
            }
            Node::Item(item) => {
                let mut row = Row::new(item.label.clone()).enabled(item.enabled);
                if let Some(chord) = &item.shortcut {
                    row = row.shortcut(chord.display(craft_keymap::Platform::current()));
                }
                row = match item.kind {
                    ItemKind::Check(on) => row.check(on),
                    ItemKind::Radio(true) => row.radio_mark(true),
                    _ => row,
                };
                if row.show(ui).ran {
                    chosen = Some(item.command.clone());
                }
            }
            Node::Submenu { label, children, .. } => {
                let enabled = children.iter().any(runs);
                Menu::submenu_row_enabled(ui, label.clone(), enabled, |ui, _| {
                    if let Some(command) = rows(ui, children) {
                        chosen = Some(command);
                    }
                });
            }
            _ => {}
        }
    }
    chosen
}

/// Whether `node` is, or holds at any depth, a row that can run.
fn runs(node: &Node) -> bool {
    match node {
        Node::Item(item) => item.enabled,
        Node::Submenu { children, .. } => children.iter().any(runs),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, pos2};

    /// Presses the right button at the first point, moves through the rest and lets go `held`
    /// seconds later. Returns whether that counts as the end of a drag.
    fn right_button(path: &[Pos2], held: f64, modifiers: Modifiers) -> bool {
        let ctx = egui::Context::default();
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers };
        let frame = |time, events| {
            let mut ended = false;
            let input = egui::RawInput { time: Some(time), events, ..Default::default() };
            ctx.run_ui(input, |ui| ended = right_drag_ended(ui.ctx())).textures_delta.clear();
            ended
        };
        assert!(!frame(0.0, vec![Event::PointerMoved(path[0]), button(path[0], true)]));
        for p in path {
            assert!(!frame(held / 2.0, vec![Event::PointerMoved(*p)]), "the button is still down");
        }
        let ended = frame(held, vec![button(path[path.len() - 1], false)]);
        assert!(!frame(held + 0.1, vec![]), "only the frame the button is let go counts");
        ended
    }

    #[test]
    fn a_right_drag_opens_no_menu_but_a_right_click_does() {
        let (a, b) = (pos2(100.0, 100.0), pos2(180.0, 140.0));
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            assert!(right_button(&[a, b], 0.3, modifiers), "a drag");
            assert!(right_button(&[a, b, a], 0.3, modifiers), "a drag that comes back to where it began");
            assert!(!right_button(&[a], 0.1, modifiers), "a click");
            assert!(!right_button(&[a, a + egui::vec2(2.0, 1.0)], 0.1, modifiers), "a click with a shaky hand");
            assert!(!right_button(&[a], 3.0, modifiers), "a slow click");
        }
    }
}
