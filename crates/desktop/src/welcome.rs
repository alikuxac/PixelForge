//! Start screen shown at launch and the list of recently opened projects.
//!
//! The list lives beside the recovery folder so it follows the same per-user
//! application data location on every platform.
use crate::{Dialog, PixelForgeApp, i18n::tr, panels::MUTED};
use eframe::egui;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// How many recent projects the start screen remembers.
pub(super) const MAX_RECENT: usize = 8;
const MAX_BYTES: u64 = 64 * 1024;

/// Recently opened project paths, newest first.
#[derive(Default)]
pub(super) struct Recent {
    file: Option<PathBuf>,
    entries: Vec<PathBuf>,
}

impl Recent {
    /// Load the list from the per-user application data folder.
    pub(super) fn load() -> Self {
        let file = crate::recovery::directory()
            .ok()
            .and_then(|dir| dir.parent().map(|parent| parent.join("recent-projects")));
        let mut recent = Self {
            file,
            entries: Vec::new(),
        };
        recent.read();
        recent
    }

    /// A list backed by an explicit file, so tests never touch user data.
    #[cfg(test)]
    pub(super) fn at(file: PathBuf) -> Self {
        let mut recent = Self {
            file: Some(file),
            entries: Vec::new(),
        };
        recent.read();
        recent
    }

    pub(super) fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    fn read(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        let Ok(meta) = fs::metadata(file) else {
            return;
        };
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return;
        }
        let Ok(text) = fs::read_to_string(file) else {
            return;
        };
        self.entries = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_file())
            .take(MAX_RECENT)
            .collect();
    }

    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let Some(directory) = file.parent() else {
            return;
        };
        let save = || -> io::Result<()> {
            fs::create_dir_all(directory)?;
            let mut temp = tempfile::NamedTempFile::new_in(directory)?;
            for path in &self.entries {
                writeln!(temp, "{}", path.display())?;
            }
            temp.persist(file)?;
            Ok(())
        };
        // A read-only profile must not break opening or saving a project.
        let _ = save();
    }

    /// Move `path` to the front, dropping duplicates and stale entries.
    pub(super) fn record(&mut self, path: &Path) {
        let path = path.to_owned();
        self.entries
            .retain(|entry| entry != &path && entry.is_file());
        self.entries.insert(0, path);
        self.entries.truncate(MAX_RECENT);
        self.write();
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.write();
    }
}

/// What the artist picked on the start screen.
pub(super) enum Choice {
    New,
    Open,
    Recent(PathBuf),
    ClearRecent,
}

impl PixelForgeApp {
    /// Show the start screen once at launch unless a recovery prompt is up.
    pub(super) fn welcome_on_start(&mut self) {
        self.recent = Recent::load();
        self.open_welcome();
    }

    /// Open the start screen without overriding a dialog that is already up.
    pub(super) fn open_welcome(&mut self) {
        if self.dialog.is_none() {
            self.dialog = Some(Dialog::Welcome);
        }
    }
}

/// Draw the start screen body. Returns the chosen action, if any.
pub(super) fn ui(app: &PixelForgeApp, ui: &mut egui::Ui) -> Option<Choice> {
    let mut choice = None;
    ui.heading(tr("welcome.heading"));
    ui.label(tr("welcome.subtitle"));
    ui.add_space(6.);
    ui.horizontal(|ui| {
        if ui.button(tr("welcome.new")).clicked() {
            choice = Some(Choice::New);
        }
        if ui.button(tr("welcome.open")).clicked() {
            choice = Some(Choice::Open);
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr("welcome.recent"));
        if !app.recent.entries().is_empty()
            && ui
                .small_button(tr("welcome.clear"))
                .on_hover_text(tr("welcome.clear_tip"))
                .clicked()
        {
            choice = Some(Choice::ClearRecent);
        }
    });
    if app.recent.entries().is_empty() {
        ui.label(tr("welcome.no_recent"));
    }
    for path in app.recent.entries() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let folder = path
            .parent()
            .map(|parent| parent.display().to_string())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            if ui
                .add_sized([150., 26.], egui::Button::new(name).truncate())
                .on_hover_text(path.display().to_string())
                .clicked()
            {
                choice = Some(Choice::Recent(path.clone()));
            }
            ui.add(egui::Label::new(egui::RichText::new(folder).color(MUTED)).truncate());
        });
    }
    choice
}
