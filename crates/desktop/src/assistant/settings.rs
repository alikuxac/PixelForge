use super::{Job, profiles};
use eframe::egui::{self, Button, ScrollArea, TextEdit, Ui};
use pixelforge_ai::{Provider, compatible, credentials};
use tokio::runtime::Runtime;

impl super::Settings {
    pub(super) fn clear_input(&mut self) {
        self.key_input.clear();
        self.notice.clear();
        self.model_filter.clear();
        self.listing = None;
        self.import = profiles::Import::default();
    }

    pub(super) fn reset_connection(&mut self) {
        self.clear_input();
        self.models.clear();
        self.connection.status.clear();
    }

    pub(super) fn connect(
        &mut self,
        ctx: &egui::Context,
        runtime: &mut Option<Runtime>,
    ) -> Result<(), String> {
        let root = compatible::normalize_base_url(&self.base_url).map_err(|e| e.to_string())?;
        self.listing = Some(Job::start(runtime, ctx, async move {
            let key = credentials::load(&root).map_err(|e| e.to_string())?;
            compatible::list_models(&root, key.as_deref())
                .await
                .map_err(|e| e.to_string())
        })?);
        self.notice.clear();
        Ok(())
    }

    pub(super) fn poll_models(&mut self) {
        let Some(result) = self.listing.as_mut().and_then(Job::poll) else {
            return;
        };
        self.listing = None;
        self.model_filter.clear();
        match result {
            Ok(models) => {
                self.models = models;
                self.notice.clear();
            }
            Err(error) => {
                self.models.clear();
                self.notice = format!("{error}. You can enter a model name manually.");
            }
        }
    }

    pub(super) fn provider(&self) -> Result<Provider, String> {
        if !self.compatible {
            return Ok(Provider::Codex);
        }
        let base_url = compatible::normalize_base_url(&self.base_url).map_err(|e| e.to_string())?;
        if self.model.trim().is_empty() {
            return Err("Enter a model in Settings.".into());
        }
        Ok(Provider::Compatible {
            base_url,
            model: self.model.clone(),
        })
    }

    pub(super) fn model_picker(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        egui::ComboBox::from_id_salt("provider-models")
            .selected_text(format!("Choose model ({})", self.models.len()))
            .width(width)
            .height(208.)
            .truncate()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_max_width((width - 12.).max(80.));
                let mut list = ScrollArea::vertical()
                    .id_salt("model-results")
                    .max_height(160.);
                if self.models.len() > 8
                    && ui
                        .add(
                            TextEdit::singleline(&mut self.model_filter)
                                .desired_width(f32::INFINITY)
                                .hint_text("Filter models")
                                .char_limit(256),
                        )
                        .changed()
                {
                    list = list.vertical_scroll_offset(0.);
                }
                let filter = self.model_filter.trim().to_ascii_lowercase();
                let matches: Vec<_> = self
                    .models
                    .iter()
                    .filter(|model| {
                        filter.is_empty() || model.to_ascii_lowercase().contains(&filter)
                    })
                    .collect();
                if matches.is_empty() {
                    ui.small("No matching models");
                    return;
                }
                let height = ui.spacing().interact_size.y;
                list.show_rows(ui, height, matches.len(), |ui, rows| {
                    for &model in &matches[rows] {
                        if ui
                            .add_sized(
                                [ui.available_width(), height],
                                Button::selectable(&self.model == model, model).truncate(),
                            )
                            .on_hover_text(model)
                            .clicked()
                        {
                            self.model.clone_from(model);
                            self.model_filter.clear();
                            self.connection.status.clear();
                            ui.close();
                        }
                    }
                });
            });
    }

    pub(super) fn ui(&mut self, ui: &mut Ui, runtime: &mut Option<Runtime>) {
        let previous = self.compatible;
        ui.radio_value(&mut self.compatible, false, "Codex CLI · config.toml");
        ui.radio_value(&mut self.compatible, true, "OpenAI-compatible API");
        if previous != self.compatible {
            self.reset_connection();
        }
        if let Some(profile) = self.import.ui(ui) {
            self.apply_profile(profile);
        }
        ui.separator();
        if !self.compatible {
            ui.small("Each request uses the provider, model and credentials configured in Codex. No separate PixelForge key is needed.");
            ui.small(
                "Keep the Codex CLI on PATH. Change your defaults in the Codex config.toml file.",
            );
            self.connection_ui(ui);
            return;
        }
        ui.label("Base URL");
        if ui
            .add(
                TextEdit::singleline(&mut self.base_url)
                    .desired_width(f32::INFINITY)
                    .char_limit(2048),
            )
            .changed()
        {
            self.reset_connection();
        }
        ui.small("Include /v1 if needed. Use HTTPS or a local loopback address.");
        ui.label("API key · optional");
        TextEdit::singleline(&mut self.key_input)
            .id_salt("provider-key")
            .password(true)
            .desired_width(f32::INFINITY)
            .char_limit(1200)
            .hint_text("Enter a key to save")
            .show(ui)
            .state
            .clear_undoer();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.key_input.trim().is_empty(), Button::new("Save key"))
                .on_hover_text(if cfg!(target_os = "macos") {
                    "Save a key in macOS Keychain for this URL."
                } else {
                    "Save a key in Windows Credential Manager for this URL."
                })
                .clicked()
            {
                self.notice = match credentials::save(&self.base_url, &self.key_input) {
                    Ok(()) => {
                        self.reset_connection();
                        "Key saved.".into()
                    }
                    Err(e) => e.to_string(),
                };
            }
            if ui.button("Forget key").clicked() {
                self.notice = match credentials::delete(&self.base_url) {
                    Ok(()) => {
                        self.reset_connection();
                        "Key removed.".into()
                    }
                    Err(e) => e.to_string(),
                };
            }
        });
        ui.horizontal(|ui| {
            ui.strong("Model");
            if self.listing.is_some() {
                ui.spinner();
                if ui.button("Cancel").clicked() {
                    self.listing = None;
                }
            } else {
                let label = if self.models.is_empty() { "Connect" } else { "Refresh" };
                if ui.add_enabled(self.key_input.trim().is_empty(), Button::new(label))
                    .on_hover_text("Fetch models using the saved key for this URL. No artwork or prompt is sent.")
                    .on_disabled_hover_text("Save or clear the typed key first.")
                    .clicked()
                    && let Err(error) = self.connect(ui.ctx(), runtime)
                {
                    self.notice = error;
                }
            }
        });
        if !self.models.is_empty() {
            self.model_picker(ui);
        }
        if ui
            .add(
                TextEdit::singleline(&mut self.model)
                    .desired_width(f32::INFINITY)
                    .char_limit(256)
                    .hint_text("Enter a model name"),
            )
            .changed()
        {
            self.connection.status.clear();
        }
        if !self.notice.is_empty() {
            ui.small(&self.notice);
        } else if self.models.is_empty() && self.listing.is_none() {
            ui.small("Connect to load models using the saved key for this URL.");
        }
        self.connection_ui(ui);
    }
}
