//! The user can save one API connection independently of system key storage.
//! Only restore it on the first explicit enable in a session.

use super::{Settings, compatible};
use eframe::egui::Ui;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Connection {
    checked: bool,
    saved: bool,
    pub(super) status: String,
}

fn path() -> io::Result<PathBuf> {
    crate::recovery::directory().map(|dir| dir.with_file_name("connection.json"))
}

fn validate(url: &str, model: &str) -> io::Result<(String, String)> {
    let url =
        compatible::normalize_base_url(url).map_err(|_| io::Error::other("Invalid base URL"))?;
    let model = model.trim();
    if url.len() > 2048
        || !matches!(model.chars().count(), 1..=256)
        || model.contains(char::is_control)
    {
        return Err(io::Error::other("Invalid connection settings"));
    }
    Ok((url, model.to_owned()))
}

fn load(path: &Path) -> io::Result<(String, String)> {
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file() || metadata.len() > 8192 {
        return Err(io::Error::other("Invalid connection settings file"));
    }
    let value: Value = serde_json::from_reader(fs::File::open(path)?.take(8192))?;
    validate(
        value["base_url"].as_str().unwrap_or_default(),
        value["model"].as_str().unwrap_or_default(),
    )
}

fn save(path: &Path, url: &str, model: &str) -> io::Result<()> {
    let (base_url, model) = validate(url, model)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing settings directory"))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut temp, &json!({"base_url": base_url, "model": model}))?;
    temp.flush()?;
    temp.persist(path)?;
    Ok(())
}

impl Settings {
    pub(super) fn restore_connection(&mut self) {
        if self.connection.checked {
            return;
        }
        self.connection.checked = true;
        // Unit tests always use temporary files, never user settings.
        #[cfg(not(test))]
        if let Ok(path) = path() {
            self.restore_from(&path);
        }
    }

    fn restore_from(&mut self, path: &Path) {
        match load(path) {
            Ok((base_url, model)) => {
                self.compatible = true;
                self.base_url = base_url;
                self.model = model;
                self.connection.saved = true;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(_) => {
                self.connection.saved = true;
                self.connection.status = "Could not read the saved connection.".into();
            }
        }
    }

    pub(super) fn connection_ui(&mut self, ui: &mut Ui) {
        if !self.compatible && !self.connection.saved && self.connection.status.is_empty() {
            return;
        }
        ui.separator();
        ui.strong("Connection");
        ui.horizontal(|ui| {
            if self.compatible
                && ui
                    .button("Remember")
                    .on_hover_text("Save this URL and model for the next session.")
                    .clicked()
            {
                self.connection.status =
                    match path().and_then(|path| save(&path, &self.base_url, &self.model)) {
                        Ok(()) => {
                            self.connection.saved = true;
                            "Saved the URL and model for next time.".into()
                        }
                        Err(_) => "Could not save. Check the URL and model name.".into(),
                    };
            }
            if self.connection.saved
                && ui
                    .button("Forget")
                    .on_hover_text(
                        "Remove the saved URL and model. API keys are managed separately.",
                    )
                    .clicked()
            {
                self.connection.status = match path().and_then(fs::remove_file) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        "Could not remove the connection.".into()
                    }
                    _ => {
                        self.connection.saved = false;
                        "Saved connection removed.".into()
                    }
                };
            }
        });
        if !self.connection.status.is_empty() {
            ui.small(&self.connection.status);
        } else if self.connection.saved {
            ui.small("One connection saved. API keys are managed separately.");
        } else {
            ui.small("Save the URL and model locally. AI stays off at startup.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_metadata_is_validated_and_excludes_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("PixelForge/connection.json");
        let settings = Settings {
            base_url: "https://example.org/v1/".into(),
            model: "pixel".into(),
            key_input: "example-only".into(),
            ..Settings::default()
        };
        save(&path, &settings.base_url, &settings.model).unwrap();
        let contents: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            contents,
            json!({"base_url":"https://example.org/v1", "model":"pixel"})
        );
        assert!(save(&path, "https://example.org/v1?token=example-only", "other").is_err());
        let mut restored = Settings::default();
        restored.restore_from(&path);
        assert!(restored.compatible && restored.connection.saved);
        assert!(restored.key_input.is_empty() && restored.listing.is_none());
        assert_eq!(restored.model, "pixel");
        fs::write(
            &path,
            r#"{"base_url":"http://remote.invalid", "model":"remote"}"#,
        )
        .unwrap();
        let mut rejected = Settings::default();
        rejected.restore_from(&path);
        assert!(!rejected.compatible && !rejected.connection.status.is_empty());
    }
}
