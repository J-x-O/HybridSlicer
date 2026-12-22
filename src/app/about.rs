//! Help › About: craft-ui's About dialog with tabs for About (name, version, the website and
//! source code), Contributors and the AI models that helped. The credits come from
//! `contributors/contributors.json`, built into the program; `contributors/update.py` makes it
//! again before a release.

use craft_ui::dialog::DialogHost;
use craft_ui::patterns::form_dialogs::{AboutInfo, AboutLink, Contributor, Credits, HostedAbout, ModelCredit};
use serde::Deserialize;
use std::sync::Arc;

pub const WEBSITE: &str = "https://hybridslicer.de";
pub const SOURCE: &str = "https://github.com/Jorgen-VikingGod/HybridSlicer";
/// Support Fins, whose engine the Support fins plugin (plugins/support-fins) runs.
const SUPPORT_FINS: &str = "https://github.com/gittrahan/support-fins";

#[derive(Deserialize, Default)]
#[serde(default)]
struct Table {
    commits: u64,
    contributors: Vec<Person>,
    models: Vec<Model>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Person {
    login: String,
    display_name: Option<String>,
    real_name: Option<String>,
    prs: u64,
    commits: u64,
    lines_added: u64,
    lines_deleted: u64,
    binary_added: u64,
    binary_deleted: u64,
    first_commit: String,
    last_commit: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Model {
    company: String,
    model: String,
    version: String,
    commits: u64,
    lines_added: u64,
    lines_deleted: u64,
}

/// The contributors and models from the table built into the program.
pub fn credits() -> Credits {
    let table: Table = serde_json::from_str(include_str!("../../contributors/contributors.json")).unwrap_or_default();
    let contributors: Vec<Contributor> = table
        .contributors
        .into_iter()
        .map(|c| {
            let mut row = Contributor::new(c.login.clone())
                .profile(format!("https://github.com/{}", c.login))
                .counts(c.prs, c.commits)
                .lines(c.lines_added, c.lines_deleted)
                .binary(c.binary_added, c.binary_deleted)
                .active(c.first_commit, c.last_commit);
            if let Some(name) = c.display_name {
                row = row.display_name(name);
            }
            if let Some(name) = c.real_name {
                row = row.real_name(name);
            }
            row
        })
        .collect();
    let models: Vec<ModelCredit> =
        table.models.into_iter().map(|m| ModelCredit::new(m.company, m.model, m.version).work(m.commits, m.lines_added, m.lines_deleted)).collect();
    Credits::new(contributors, models, table.commits)
}

/// The app's icon for the About tab.
fn icon() -> Option<Arc<egui::ColorImage>> {
    let bytes: &[u8] = include_bytes!("../../assets/icon-128.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    (info.color_type == png::ColorType::Rgba)
        .then(|| Arc::new(egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf[..info.buffer_size()])))
}

/// The About tab: what HybridSlicer is, its version, links, and the facts a bug report needs.
fn info(gpu: &str) -> AboutInfo {
    let facts = [
        crate::i18n::tr("By Jürgen Könnemann and contributors. MIT OR Apache-2.0.").to_string(),
        crate::i18n::tr("Graphics: {adapter}").replace("{adapter}", gpu),
        crate::i18n::tr("Processor threads: {count}").replace("{count}", &rayon::current_num_threads().to_string()),
        crate::i18n::tr("Settings folder: {path}").replace("{path}", &crate::profiles::config_dir().display().to_string()),
    ];
    let mut info = AboutInfo::new("HybridSlicer", crate::i18n::tr("A hybrid slicer for filament (FDM) and resin printers.").to_string(), env!("CARGO_PKG_VERSION"))
        .links([
            AboutLink::new(crate::i18n::tr("HybridSlicer website").to_string(), WEBSITE),
            AboutLink::new(crate::i18n::tr("Source code on GitHub").to_string(), SOURCE),
            // The Support fins plugin runs gittrahan's engine.
            AboutLink::new(crate::i18n::tr("Support Fins by gittrahan").to_string(), SUPPORT_FINS),
        ])
        .built_with(facts.join("\n"));
    if let Some(image) = icon() {
        info = info.icon(image);
    }
    info
}

/// The About dialog on a dialog host of its own, drawn after the window's other dialogs.
#[derive(Default)]
pub struct About {
    dialogs: DialogHost,
}

impl About {
    /// Once a frame. `wanted` opens the dialog when it is closed; it comes back false once the
    /// dialog has closed. A link clicked in it opens in the browser.
    pub fn show(&mut self, ui: &mut egui::Ui, wanted: &mut bool, gpu: &str) {
        if *wanted && !self.dialogs.is_open::<HostedAbout>() {
            let _ = self.dialogs.open_unless_open(HostedAbout::new(info(gpu), credits()));
        }
        self.dialogs.run(ui);
        if let Some(url) = self.dialogs.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) {
            if url.starts_with("https://") {
                super::updates::open_in_browser(&url);
            }
        }
        let _ = self.dialogs.take::<HostedAbout>();
        *wanted = self.dialogs.is_open::<HostedAbout>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_credits_name_every_contributor() {
        let credits = credits();
        let logins: Vec<&str> = credits.contributors.iter().map(|c| c.login.as_ref()).collect();
        assert!(logins.contains(&"Jorgen-VikingGod"), "{logins:?}");
        assert!(logins.contains(&"LubomirBednar"), "{logins:?}");
        assert!(credits.total_commits >= credits.contributors.iter().map(|c| c.commits).sum::<u64>());
        assert!(credits.contributors.iter().all(|c| c.commits > 0 || c.prs > 0));
    }

    /// A name other than the GitHub username is shown only for someone with an entry in
    /// contributors/people.toml, which they add themselves.
    #[test]
    fn names_come_only_from_people_toml() {
        let people = include_str!("../../contributors/people.toml");
        for c in credits().contributors.iter().filter(|c| c.display_name.is_some() || c.real_name.is_some()) {
            assert!(people.contains(&format!("[people.{}]", c.login)), "{} has a name without an entry", c.login);
        }
    }
}
