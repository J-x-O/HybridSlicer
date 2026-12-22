//! Choices that belong to the person, not the project: theme, language, title bar, updates and
//! the agent. Edited in File › Preferences… (`app/preferences.rs`).
//!
//! They live in `config.toml` in the settings folder, kept by craft-settings (atomic saves, a
//! backup, damaged files moved aside). The older `preferences.json` there is read once, when
//! no `config.toml` exists yet, and left in place.

use crate::app::theme::Theme;
use craft_settings::{LegacyFile, Location, OpenOptions, Settings, SettingsStore};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub appearance: Appearance,
    pub general: General,
    pub updates: Updates,
    pub agent: AgentPrefs,
    pub plugins: PluginPrefs,
}

/// Plugins that run as their own program (see `crate::plugins::process`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PluginPrefs {
    /// The Python that runs Python plugins, as a command (`python3`, `py -3`, or a full path).
    /// Empty: `python3`, or `py -3` on Windows.
    pub python: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
    /// Let the system draw the window's title bar instead of the app (takes effect at the next start).
    pub system_title_bar: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct General {
    /// A language code such as `de`, or `auto` for the system's language.
    pub language: String,
}

impl Default for General {
    fn default() -> Self {
        Self { language: crate::i18n::AUTO.into() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Updates {
    /// Look for a newer release at start (Help › Check for updates at start).
    pub check_at_start: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { check_at_start: true }
    }
}

/// The agent panel (View › Agent): which of the person's own agent programs it runs, and what
/// it may do.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AgentPrefs {
    /// Claude Code, Codex or OpenCode, installed and signed in by the person.
    pub program: craft_agent::CliKind,
    /// The model the program asks for; empty for the program's own default.
    pub model: String,
    /// Ask before the agent reads a model file or saves a print. Changes to the plate run at once
    /// either way, and Undo takes them back.
    pub ask_first: bool,
    /// The folders the agent may open models from and save prints to. `~` at the start stands
    /// for the home folder.
    pub folders: Vec<PathBuf>,
    /// After a request that changed the plate, the agent looks at a picture of the window.
    pub review: bool,
    /// The panel is shown (View › Agent).
    pub shown: bool,
}

impl Default for AgentPrefs {
    fn default() -> Self {
        Self { program: craft_agent::CliKind::ClaudeCode, model: String::new(), ask_first: true, folders: default_folders(), review: true, shown: false }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// `path` with a leading `~` read as the home folder.
pub fn expand_home(path: &std::path::Path) -> PathBuf {
    match (path.strip_prefix("~"), home()) {
        (Ok(rest), Some(h)) => h.join(rest),
        _ => path.to_path_buf(),
    }
}

/// The person's Documents folder, or their home folder when there is none.
fn default_folders() -> Vec<PathBuf> {
    match home() {
        Some(h) if h.join("Documents").is_dir() => vec![PathBuf::from("~/Documents")],
        Some(_) => vec![PathBuf::from("~")],
        None => Vec::new(),
    }
}

impl AgentPrefs {
    /// The folders that exist, as the agent's read and write roots.
    pub fn roots(&self) -> craft_agent::Roots {
        let there: Vec<PathBuf> = self.folders.iter().map(|f| expand_home(f)).filter(|f| f.is_dir()).collect();
        craft_agent::Roots::new(&there, &there).unwrap_or_default()
    }
}

impl Settings for Prefs {
    const APP_ID: &'static str = "hybridslicer";
    const SCHEMA_VERSION: u32 = 1;
}

/// `preferences.json` as versions up to 0.19 wrote it.
#[derive(Default, Deserialize)]
#[serde(default)]
struct OldPrefs {
    theme: Theme,
    language: String,
    no_update_check: bool,
}

fn parse_old(bytes: &[u8]) -> Result<Prefs, String> {
    let old: OldPrefs = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let language = crate::i18n::code_from_old_name(&old.language).unwrap_or(crate::i18n::AUTO).to_string();
    Ok(Prefs {
        appearance: Appearance { theme: old.theme, system_title_bar: false },
        general: General { language },
        updates: Updates { check_at_start: !old.no_update_check },
        agent: AgentPrefs::default(),
        plugins: PluginPrefs::default(),
    })
}

/// The settings file of versions up to 0.19, read when there is no `config.toml` yet.
fn legacy(dir: &std::path::Path) -> Vec<LegacyFile<Prefs>> {
    vec![LegacyFile {
        paths: vec![dir.join("preferences.json")],
        // One slot, for preferences.json. Every value of the old file was read or kept its
        // default: nothing to report.
        parse: |slots| match slots {
            [Ok(Some(bytes))] => parse_old(bytes).map(|p| (p, Vec::new())),
            [Err(error)] => Err(error.to_string()),
            _ => Err("no preferences.json".to_owned()),
        },
    }]
}

fn store() -> &'static Mutex<SettingsStore<Prefs>> {
    static STORE: OnceLock<Mutex<SettingsStore<Prefs>>> = OnceLock::new();
    STORE.get_or_init(|| {
        let dir = crate::profiles::config_dir();
        let (mut store, report) = SettingsStore::open_with(OpenOptions::new(Location::Dir(dir.clone())).legacy(legacy(&dir)));
        // Settings taken over from preferences.json are written to config.toml straight away.
        if store.is_dirty() {
            if let Err(e) = store.flush() {
                eprintln!("Couldn't save the settings: {e}");
            }
        }
        if let Some(moved) = &report.broken_moved_to {
            eprintln!("The settings file was damaged and was moved to {}; using the defaults.", moved.display());
        }
        for e in &report.section_errors {
            eprintln!("The [{}] part of the settings file couldn't be read and was reset: {}", e.section, e.message);
        }
        if let Some(why) = &report.read_only {
            eprintln!("Settings can't be saved: {why}");
        }
        Mutex::new(store)
    })
}

impl Prefs {
    /// What was saved last time (on the very first run, the defaults: system language and theme).
    pub fn load() -> Self {
        store().lock().unwrap_or_else(|e| e.into_inner()).get().clone()
    }

    pub fn save(&self) {
        if let Err(e) = self.try_save() {
            eprintln!("{e}");
        }
    }

    /// Save, saying why when the settings file can't be written.
    pub fn try_save(&self) -> Result<(), String> {
        let mut store = store().lock().unwrap_or_else(|e| e.into_inner());
        store.set(self.clone());
        store.flush().map_err(|e| format!("Couldn't save the settings: {e}"))
    }

    /// Make these choices take effect.
    pub fn apply(&self, ctx: &egui::Context) {
        crate::plugins::process::set_python(&self.plugins.python);
        crate::i18n::set_language(&self.general.language);
        crate::app::theme::choose(self.appearance.theme, ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_preferences_file_is_read() {
        let old = br#"{"theme":"Light","language":"German","no_update_check":true,"skip_version":"0.18.0"}"#;
        let p = parse_old(old).unwrap();
        assert_eq!(p.appearance.theme, Theme::Light);
        assert_eq!(p.general.language, "de");
        assert!(!p.updates.check_at_start);
        let p = parse_old(b"{}").unwrap();
        assert_eq!(p.general.language, "auto");
        assert!(p.updates.check_at_start);
        assert!(parse_old(b"not json").is_err());
    }

    #[test]
    fn an_old_preferences_file_is_taken_over_and_kept() {
        let dir = std::env::temp_dir().join(format!("hsc-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let open = || SettingsStore::<Prefs>::open_with(OpenOptions::new(Location::Dir(dir.clone())).legacy(legacy(&dir))).0;
        // Without either file, the defaults.
        assert_eq!(open().get(), &Prefs::default());
        let old = dir.join("preferences.json");
        std::fs::write(&old, br#"{"theme":"Light","language":"French","skip_version":"0.18.0"}"#).unwrap();
        let store = open();
        assert_eq!(store.get().appearance.theme, Theme::Light);
        assert_eq!(store.get().general.language, "fr");
        assert!(old.exists(), "the old file stays for an older version");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_settings_round_trip_and_older_files_get_the_defaults() {
        let dir = std::env::temp_dir().join(format!("hsc-agent-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A file of 0.33, from before the agent: the agent's part takes its defaults.
        std::fs::write(dir.join("config.toml"), "schema_version = 1\n\n[appearance]\ntheme = \"Dark\"\n").unwrap();
        {
            let (store, _) = SettingsStore::<Prefs>::open_at(&dir);
            assert_eq!(store.get().appearance.theme, Theme::Dark);
            assert_eq!(store.get().agent, AgentPrefs::default());
            assert!(store.get().agent.ask_first);
        }
        let mut p = Prefs::default();
        p.agent.program = craft_agent::CliKind::Codex;
        p.agent.model = "gpt-5".into();
        p.agent.ask_first = false;
        p.agent.folders = vec![dir.clone()];
        {
            let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
            store.set(p.clone());
            store.flush().unwrap();
        }
        let (store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(store.get().agent, p.agent);
        // The folder exists, so it is both a read and a write root.
        let roots = p.agent.roots();
        assert_eq!(roots.read().len(), 1);
        assert_eq!(roots.write().len(), 1);
        if let Some(h) = home() {
            assert_eq!(expand_home(std::path::Path::new("~/Documents")), h.join("Documents"));
        }
        assert_eq!(expand_home(std::path::Path::new("/srv/~x")), PathBuf::from("/srv/~x"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_round_trip_through_toml() {
        let dir = std::env::temp_dir().join(format!("hsc-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = Prefs::default();
        p.appearance.theme = Theme::Dark;
        p.general.language = "fr".into();
        {
            let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
            store.set(p.clone());
            store.flush().unwrap();
        }
        let (store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(store.get(), &p);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
