//! File › Preferences…: the person's own choices (theme, language, title bar, updates and the
//! agent) in craft-ui's Preferences window, with its page list, search, and OK, Cancel and Apply.
//!
//! The window edits a copy of the preferences. The theme and the language show at once while it
//! is open, Cancel puts them back, and OK or Apply saves the copy (`crate::prefs`).

use super::theme::Theme;
use crate::prefs::Prefs;
use craft_ui::contract::{Bind, Entry};
use craft_ui::patterns::preferences::{Closed, GroupSpec, PageSpec, PrefValue, PreferencesDraft, PreferencesModel, PreferencesState, PreferencesWindow, RowKind, RowSpec};
use craft_ui::runtime::memory::SaveKey;
use std::path::PathBuf;

/// The theme choices by their ids in the window.
const THEMES: [(Theme, &str); 3] = [(Theme::System, "system"), (Theme::Dark, "dark"), (Theme::Light, "light")];

/// The agent programs by their ids in the window.
const PROGRAMS: [(craft_agent::CliKind, &str); 3] = [(craft_agent::CliKind::ClaudeCode, "claude"), (craft_agent::CliKind::Codex, "codex"), (craft_agent::CliKind::OpenCode, "opencode")];

/// The open Preferences window.
pub struct PrefsWindow {
    state: PreferencesState,
    /// The choices being edited.
    draft: Prefs,
    /// The choices as saved when the window opened or last applied.
    saved: Prefs,
    /// The agent folders as typed, one per line, until they are read into the draft.
    folders: String,
    /// The window, for the theme to show at once (known from the first pass on).
    ctx: Option<egui::Context>,
}

impl PrefsWindow {
    pub fn new(prefs: &Prefs) -> Self {
        Self { state: PreferencesState::default(), draft: prefs.clone(), saved: prefs.clone(), folders: folder_lines(&prefs.agent.folders), ctx: None }
    }

    fn show_theme(&self, theme: Theme) {
        if let Some(ctx) = &self.ctx {
            super::theme::choose(theme, ctx);
        }
    }

    /// The window on its `page` (appearance, language, updates or agent).
    pub fn at(mut self, page: &str) -> Self {
        self.state.pick_page(page);
        self
    }

    /// One pass of the window. `Some(prefs)` once choices were saved (OK or Apply): the app takes
    /// them. `closed` is set when the window was answered and goes away. `embedded` draws it inside
    /// the main window instead of an OS window of its own (for pictures: an open OS window of its
    /// own keeps the main window from closing).
    pub fn show(&mut self, ui: &mut egui::Ui, embedded: bool) -> (Option<Prefs>, bool) {
        self.ctx = Some(ui.ctx().clone());
        let mut state = std::mem::take(&mut self.state);
        let mut window = PreferencesWindow::new(Bind::bound(&mut state)).remember(SaveKey::new("hybridslicer.preferences"));
        if embedded {
            window = window.embedded();
        }
        let out = window.show(ui, self);
        self.state = state;
        let saved = (out.applied || out.closed == Some(Closed::Ok)).then(|| self.saved.clone());
        (saved, out.closed.is_some())
    }
}

fn folder_lines(folders: &[PathBuf]) -> String {
    folders.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("\n")
}

fn read_folders(text: &str) -> Vec<PathBuf> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}

impl PreferencesModel for PrefsWindow {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        let d = &self.draft;
        let theme = THEMES.iter().find(|(t, _)| *t == d.appearance.theme).map_or("system", |(_, id)| id);
        let themes = THEMES.iter().map(|(t, id)| Entry::new(*id, crate::i18n::tr(t.label()).to_owned())).collect();
        let mut languages = vec![Entry::new(crate::i18n::AUTO, crate::i18n::tr("System language").to_owned())];
        languages.extend(crate::i18n::languages().into_iter().map(|(code, name)| Entry::new(code, name.to_owned())));
        let language = if crate::i18n::languages().iter().any(|(c, _)| *c == d.general.language) { d.general.language.as_str() } else { crate::i18n::AUTO };
        let program = PROGRAMS.iter().find(|(k, _)| *k == d.agent.program).map_or("claude", |(_, id)| id);
        let programs = PROGRAMS.iter().map(|(k, id)| Entry::new(*id, k.label().to_owned())).collect();
        vec![
            PageSpec::new(
                "appearance",
                crate::i18n::tr("Appearance"),
                vec![
                    RowSpec::new("appearance.theme", crate::i18n::tr("Theme"), RowKind::choice(theme, themes)).keywords("theme dark light"),
                    RowSpec::new("appearance.system_title_bar", crate::i18n::tr("Use system title bar"), RowKind::Bool(d.appearance.system_title_bar))
                        .help(crate::i18n::tr("The title bar changes when HybridSlicer starts again."))
                        .keywords("title bar window frame"),
                ],
            ),
            PageSpec::new("language", crate::i18n::tr("Language"), vec![RowSpec::new("general.language", crate::i18n::tr("Language"), RowKind::choice(language, languages)).keywords("language")]),
            PageSpec::new(
                "updates",
                crate::i18n::tr("Updates"),
                vec![RowSpec::new("updates.check_at_start", crate::i18n::tr("Check for updates at start"), RowKind::Bool(d.updates.check_at_start)).keywords("update release")],
            ),
            PageSpec::new(
                "plugins",
                crate::i18n::tr("Plugins"),
                vec![RowSpec::new("plugins.python", crate::i18n::tr("Python for plugins"), RowKind::Text(&d.plugins.python))
                    .placeholder(if cfg!(windows) { "py -3" } else { "python3" })
                    .help(crate::i18n::tr("The Python that runs plugins written in Python: a command or the full path of the program. Empty uses the usual one."))
                    .keywords("python plugins script interpreter")],
            ),
            PageSpec::new("agent", crate::i18n::tr("Agent"), Vec::new())
                .group(GroupSpec::new(
                    Some(crate::i18n::tr("Agent program")),
                    vec![
                        RowSpec::new("agent.program", crate::i18n::tr("Program"), RowKind::choice(program, programs))
                            .help(crate::i18n::tr("Your own Claude Code, Codex or OpenCode, installed and signed in on this computer. HybridSlicer never sees your sign-in."))
                            .keywords("agent claude codex opencode ai"),
                        RowSpec::new("agent.model", crate::i18n::tr("Model"), RowKind::Text(&d.agent.model)).placeholder(crate::i18n::tr("The program's default")).keywords("model"),
                    ],
                ))
                .group(GroupSpec::new(
                    Some(crate::i18n::tr("What the agent may do")),
                    vec![
                        RowSpec::new("agent.ask_first", crate::i18n::tr("Ask before opening or saving files"), RowKind::Bool(d.agent.ask_first))
                            .help(crate::i18n::tr("Changes to the plate and the settings run at once either way, and Undo takes them back.")),
                        RowSpec::new("agent.review", crate::i18n::tr("Look at the plate after each change"), RowKind::Bool(d.agent.review))
                            .help(crate::i18n::tr("The agent checks a picture of the window before it answers. Takes a little longer.")),
                        RowSpec::new("agent.folders", crate::i18n::tr("Agent folders"), RowKind::Custom)
                            .help(crate::i18n::tr("One folder per line; ~ is your home folder. The agent opens models and saves prints only inside these folders."))
                            .keywords("folders files roots"),
                    ],
                )),
        ]
    }

    fn set(&mut self, key: &str, value: PrefValue) {
        let d = &mut self.draft;
        match (key, value) {
            ("appearance.theme", PrefValue::Choice(id)) => {
                if let Some((t, _)) = THEMES.iter().find(|(_, i)| *i == id) {
                    d.appearance.theme = *t;
                    let t = *t;
                    self.show_theme(t);
                }
            }
            ("appearance.system_title_bar", PrefValue::Bool(on)) => d.appearance.system_title_bar = on,
            ("general.language", PrefValue::Choice(code)) => {
                crate::i18n::set_language(&code);
                d.general.language = code;
            }
            ("updates.check_at_start", PrefValue::Bool(on)) => d.updates.check_at_start = on,
            ("agent.program", PrefValue::Choice(id)) => {
                if let Some((k, _)) = PROGRAMS.iter().find(|(_, i)| *i == id) {
                    if *k != d.agent.program {
                        // Another program's models have other names.
                        d.agent.model.clear();
                    }
                    d.agent.program = *k;
                }
            }
            ("agent.model", PrefValue::Text(t)) => d.agent.model = t.trim().to_owned(),
            ("agent.ask_first", PrefValue::Bool(on)) => d.agent.ask_first = on,
            ("agent.review", PrefValue::Bool(on)) => d.agent.review = on,
            ("plugins.python", PrefValue::Text(t)) => d.plugins.python = t.trim().to_owned(),
            _ => {}
        }
    }

    fn custom_row(&mut self, ui: &mut egui::Ui, key: &str) -> bool {
        if key != "agent.folders" {
            return false;
        }
        let edit = egui::TextEdit::multiline(&mut self.folders).desired_rows(3).desired_width(f32::INFINITY).hint_text(crate::i18n::tr("One folder per line"));
        let changed = ui.add(edit).changed();
        if changed {
            self.draft.agent.folders = read_folders(&self.folders);
        }
        let missing: Vec<String> = self.draft.agent.folders.iter().filter(|f| !crate::prefs::expand_home(f).is_dir()).map(|f| f.display().to_string()).collect();
        if !missing.is_empty() {
            ui.label(egui::RichText::new(crate::i18n::tr("Not found, left out: {folders}").replace("{folders}", &missing.join(", "))).small().color(super::theme::ui_dim()));
        }
        changed
    }

    fn custom_page(&mut self, _ui: &mut egui::Ui, _page: &str) -> bool {
        false
    }

    fn reset_page(&mut self, page: &str) {
        let fresh = Prefs::default();
        match page {
            "appearance" => {
                self.draft.appearance = fresh.appearance;
                self.show_theme(self.draft.appearance.theme);
            }
            "language" => {
                self.draft.general = fresh.general;
                crate::i18n::set_language(&self.draft.general.language);
            }
            "updates" => self.draft.updates = fresh.updates,
            "plugins" => self.draft.plugins = fresh.plugins,
            "agent" => {
                // Whether the panel is shown is not a choice of this page.
                let shown = self.draft.agent.shown;
                self.draft.agent = fresh.agent;
                self.draft.agent.shown = shown;
                self.folders = folder_lines(&self.draft.agent.folders);
            }
            _ => {}
        }
    }
}

impl PreferencesDraft for PrefsWindow {
    fn differs(&self) -> bool {
        self.draft != self.saved
    }

    fn apply(&mut self) -> Result<(), String> {
        self.draft.try_save()?;
        self.saved = self.draft.clone();
        Ok(())
    }

    fn cancel(&mut self) {
        self.draft = self.saved.clone();
        self.folders = folder_lines(&self.draft.agent.folders);
        crate::i18n::set_language(&self.saved.general.language);
        self.show_theme(self.saved.appearance.theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_drops_the_edits_and_ok_keeps_them() {
        // English, not the system's language: cancel puts the language back for the whole test
        // run, and other tests read English words.
        let mut start = Prefs::default();
        start.general.language = "en".into();
        let mut w = PrefsWindow::new(&start);
        assert!(!w.differs());
        w.set("updates.check_at_start", PrefValue::Bool(false));
        w.set("agent.program", PrefValue::Choice("codex".into()));
        w.set("agent.ask_first", PrefValue::Bool(false));
        assert!(w.differs());
        assert_eq!(w.draft.agent.program, craft_agent::CliKind::Codex);
        w.cancel();
        assert!(!w.differs());
        assert_eq!(w.draft, start);

        w.set("agent.model", PrefValue::Text("  opus ".into()));
        assert_eq!(w.draft.agent.model, "opus");
        // Another program forgets the model, whose names were the old program's.
        w.set("agent.program", PrefValue::Choice("opencode".into()));
        assert_eq!(w.draft.agent.model, "");
        // An unknown value changes nothing.
        w.set("appearance.theme", PrefValue::Choice("purple".into()));
        assert_eq!(w.draft.appearance.theme, start.appearance.theme);
    }

    #[test]
    fn every_page_has_rows_and_every_row_a_unique_key() {
        let w = PrefsWindow::new(&Prefs::default());
        let pages = w.pages();
        let ids: Vec<&str> = pages.iter().map(|p| p.id).collect();
        assert_eq!(ids, ["appearance", "language", "updates", "plugins", "agent"]);
        let mut keys: Vec<&str> = pages.iter().flat_map(|p| p.groups.iter().flat_map(|g| g.rows.iter().map(|r| r.key))).collect();
        assert!(pages.iter().all(|p| p.groups.iter().any(|g| !g.rows.is_empty())));
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn folders_are_read_one_per_line() {
        assert_eq!(read_folders(" /a \n\n/b/c\n"), vec![PathBuf::from("/a"), PathBuf::from("/b/c")]);
        assert_eq!(folder_lines(&[PathBuf::from("/a"), PathBuf::from("/b")]), "/a\n/b");
    }
}
