use super::{Job, profiles};
use eframe::egui::{self, Button, ScrollArea, TextEdit, Ui};
use pixelforge_ai::agents::{self, AgentConfig, AgentTransport};
use pixelforge_ai::protocol::{Effort, Protocol};
use pixelforge_ai::{codex, credentials, providers, store};
use serde_json::json;
use std::path::PathBuf;
use tokio::runtime::Runtime;

impl super::Settings {
    pub(super) fn clear_input(&mut self) {
        self.key_input.clear();
        self.notice.clear();
        self.model_filter.clear();
        self.listing = None;
        self.import = profiles::Import::default();
        self.agent_test_status.clear();
    }

    pub(super) fn reset_connection(&mut self) {
        self.clear_input();
        self.models.clear();
        self.connection.status.clear();
        self.agent_test = None;
        self.agent_test_status.clear();
    }

    pub(super) fn connect(
        &mut self,
        ctx: &egui::Context,
        runtime: &mut Option<Runtime>,
    ) -> Result<(), String> {
        self.listing = None;
        self.models.clear();
        let job = if self.agent_transport.is_some() {
            let config = self.agent_config()?;
            let model = self.selected_model();
            Job::start(runtime, ctx, async move {
                agents::list_models(&config, model.as_deref())
                    .await
                    .map_err(|error| error.to_string())
            })?
        } else if !self.compatible {
            Job::start(runtime, ctx, async {
                codex::list_models()
                    .await
                    .map_err(|error| error.to_string())
            })?
        } else {
            let root = providers::normalize_base_url(&self.base_url).map_err(|e| e.to_string())?;
            let protocol = self.protocol;
            Job::start(runtime, ctx, async move {
                let key = credentials::load(&root).map_err(|e| e.to_string())?;
                providers::list_models(&root, protocol, key.as_deref())
                    .await
                    .map(|models| models.into_iter().map(Into::into).collect())
                    .map_err(|e| e.to_string())
            })?
        };
        self.listing = Some(job);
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
                self.notice = if self.models.is_empty() {
                    "The provider returned no models. You can enter a model manually.".into()
                } else {
                    String::new()
                };
                self.normalize_effort();
            }
            Err(error) => {
                self.models.clear();
                self.notice = format!("{error}. You can enter a model name manually.");
            }
        }
    }

    pub(super) fn poll_agent_test(&mut self) {
        let Some(result) = self.agent_test.as_mut().and_then(Job::poll) else {
            return;
        };
        self.agent_test = None;
        self.agent_test_status = match result {
            Ok(_) => "Agent responded with valid JSON.".into(),
            Err(error) => error,
        };
    }

    fn agent_config(&self) -> Result<AgentConfig, String> {
        let command = self.agent_command.trim();
        let args = self
            .agent_args
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let cwd = if self.agent_cwd.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(self.agent_cwd.trim()))
        };
        let config = AgentConfig {
            transport: self.agent_transport.unwrap_or(AgentTransport::Acp),
            command: command.to_owned(),
            args,
            cwd,
        };
        config.validate().map_err(|error| error.to_string())?;
        Ok(config)
    }

    fn test_agent(&mut self, ctx: &egui::Context, runtime: &mut Option<Runtime>) {
        let config = match self.agent_config() {
            Ok(config) => config,
            Err(error) => {
                self.agent_test_status = error;
                return;
            }
        };
        self.agent_test_status = "Starting agent...".into();
        let model = self.selected_model();
        let effort = self.effort;
        self.agent_test = match Job::start(runtime, ctx, async move {
            agents::generate_with_options(
                &config,
                "Reply with an empty JSON object.",
                &json!({}),
                model.as_deref(),
                effort,
            )
            .await
            .map_err(|error| error.to_string())
        }) {
            Ok(job) => Some(job),
            Err(error) => {
                self.agent_test_status = error;
                None
            }
        };
    }

    pub(super) fn provider(&self) -> Result<pixelforge_ai::Provider, String> {
        if self.model.len() > 256 || self.model.contains(char::is_control) {
            return Err("Enter a valid model name of up to 256 characters.".into());
        }
        if !self.available_efforts().contains(&self.effort) {
            return Err("The selected effort is unavailable for this model or protocol.".into());
        }
        if let Some(model) = self.models.iter().find(|model| model.id == self.model)
            && !model.supports(self.effort)
        {
            return Err(
                "The selected model does not support that effort. Choose an available effort."
                    .into(),
            );
        }
        if self.agent_transport.is_some() {
            return Ok(pixelforge_ai::Provider::Agent {
                config: self.agent_config()?,
                model: self.selected_model(),
                effort: self.effort,
            });
        }
        if !self.compatible {
            return Ok(pixelforge_ai::Provider::Codex {
                model: self.selected_model(),
                effort: self.effort,
            });
        }
        let base_url = providers::normalize_base_url(&self.base_url).map_err(|e| e.to_string())?;
        if self.model.trim().is_empty() {
            return Err("Enter a model in Settings.".into());
        }
        Ok(pixelforge_ai::Provider::Api {
            base_url,
            protocol: self.protocol,
            model: self.model.clone(),
            effort: self.effort,
        })
    }

    pub(super) fn model_picker(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        egui::ComboBox::from_id_salt("provider-models")
            .selected_text(if self.model.is_empty() {
                if self.compatible {
                    format!("Choose model ({})", self.models.len())
                } else {
                    "Provider default".into()
                }
            } else {
                self.model.clone()
            })
            .width(width)
            .height(208.)
            .truncate()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_max_width((width - 12.).max(80.));
                if !self.compatible
                    && ui
                        .selectable_label(self.model.is_empty(), "Provider default")
                        .clicked()
                {
                    self.model.clear();
                    self.effort = Effort::Off;
                    ui.close();
                }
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
                        filter.is_empty()
                            || model.id.to_ascii_lowercase().contains(&filter)
                            || model.name.to_ascii_lowercase().contains(&filter)
                    })
                    .collect();
                if matches.is_empty() {
                    ui.small("No matching models");
                    return;
                }
                let height = ui.spacing().interact_size.y;
                let mut selected = None;
                list.show_rows(ui, height, matches.len(), |ui, rows| {
                    for &model in &matches[rows] {
                        if ui
                            .add_sized(
                                [ui.available_width(), height],
                                Button::selectable(self.model == model.id, &model.name).truncate(),
                            )
                            .on_hover_text(format!("{}\n{}", model.id, model.description))
                            .clicked()
                        {
                            selected = Some(model.id.clone());
                            ui.close();
                        }
                    }
                });
                if let Some(model) = selected {
                    self.choose_model(model);
                }
            });
    }

    pub(super) fn effort_picker(&mut self, ui: &mut Ui) {
        let efforts = self.available_efforts();
        ui.horizontal(|ui| {
            ui.strong("Effort");
            egui::ComboBox::from_id_salt("provider-effort")
                .selected_text(self.effort.label())
                .show_ui(ui, |ui| {
                    for effort in efforts {
                        ui.selectable_value(&mut self.effort, effort, effort.label());
                    }
                });
        });
    }

    fn protocol_picker(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("API");
            egui::ComboBox::from_id_salt("provider-protocol")
                .selected_text(self.protocol.label())
                .width((ui.available_width() - 8.).max(80.))
                .show_ui(ui, |ui| {
                    for protocol in Protocol::ALL {
                        if ui
                            .selectable_value(&mut self.protocol, protocol, protocol.label())
                            .changed()
                        {
                            self.reset_connection();
                        }
                    }
                });
        });
    }

    fn save_button(&mut self, ui: &mut Ui) {
        if ui
            .button("Save settings")
            .on_hover_text("Store the mode, protocol, URL, model and effort in the local settings file. Keys stay in the system credential store.")
            .clicked()
        {
            self.remember();
        }
    }

    fn set_mode(&mut self, compatible: bool, transport: Option<AgentTransport>) {
        if self.compatible == compatible && self.agent_transport == transport {
            return;
        }
        self.compatible = compatible;
        self.agent_transport = transport;
        self.model.clear();
        self.effort = Effort::Off;
        if transport.is_some() && self.agent_candidates.is_empty() {
            self.agent_candidates = pixelforge_ai::profiles::discover_agents();
        }
        self.reset_connection();
    }

    fn agent_ui(&mut self, ui: &mut Ui, runtime: &mut Option<Runtime>) {
        if self.agent_candidates.is_empty() {
            self.agent_candidates = pixelforge_ai::profiles::discover_agents();
        }
        ui.label("Agent executable");
        if !self.agent_candidates.is_empty() {
            let selected = self.agent_candidates.iter().position(|candidate| {
                candidate.command == self.agent_command
                    && candidate.transport == self.agent_transport.unwrap_or(AgentTransport::Acp)
            });
            let mut changed = false;
            egui::ComboBox::from_id_salt("agent-command-candidates")
                .selected_text(selected.map_or_else(
                    || "Choose detected agent".into(),
                    |index| self.agent_candidates[index].command.clone(),
                ))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (index, candidate) in self.agent_candidates.iter().enumerate() {
                        if ui
                            .selectable_label(selected == Some(index), &candidate.command)
                            .clicked()
                        {
                            self.agent_command = candidate.command.clone();
                            self.agent_args = candidate.args.join("\n");
                            self.agent_cwd = candidate
                                .cwd
                                .as_ref()
                                .map(|path| path.display().to_string())
                                .unwrap_or_default();
                            self.agent_test_status.clear();
                            changed = true;
                            ui.close();
                        }
                    }
                });
            if changed {
                self.reset_connection();
                self.model.clear();
                self.effort = Effort::Off;
            }
        }
        if ui
            .add(
                TextEdit::singleline(&mut self.agent_command)
                    .desired_width(f32::INFINITY)
                    .char_limit(512)
                    .hint_text("Executable name or absolute path"),
            )
            .changed()
        {
            self.reset_connection();
            self.model.clear();
            self.effort = Effort::Off;
        }
        ui.horizontal(|ui| {
            ui.strong("Transport");
            for transport in [AgentTransport::Acp, AgentTransport::Cli] {
                if ui
                    .radio_value(
                        &mut self.agent_transport,
                        Some(transport),
                        transport.label(),
                    )
                    .changed()
                {
                    self.reset_connection();
                    self.model.clear();
                    self.effort = Effort::Off;
                }
            }
        });
        ui.label("Arguments (one per line)");
        if ui
            .add(
                TextEdit::multiline(&mut self.agent_args)
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .char_limit(8192),
            )
            .changed()
        {
            self.reset_connection();
        }
        ui.label("Working directory (optional)");
        if ui
            .add(
                TextEdit::singleline(&mut self.agent_cwd)
                    .desired_width(f32::INFINITY)
                    .char_limit(4096)
                    .hint_text("Current directory"),
            )
            .changed()
        {
            self.reset_connection();
        }
        self.model_controls(ui, runtime, false);
        if self.agent_transport == Some(AgentTransport::Cli) {
            ui.small("CLI agents use their own model list. Add {model} and {effort} placeholders to the documented CLI arguments to use these selectors. Each argument stays separate.");
        }
        ui.horizontal(|ui| {
            let running = self.agent_test.is_some();
            if ui
                .add_enabled(!running, Button::new("Test connection"))
                .on_hover_text("Start the agent and validate one bounded JSON response.")
                .clicked()
            {
                self.test_agent(ui.ctx(), runtime);
            }
            if running {
                ui.spinner();
            }
        });
        if !self.agent_test_status.is_empty() {
            ui.small(&self.agent_test_status);
        }
        self.save_button(ui);
        self.connection_ui(ui);
    }

    fn remember(&mut self) {
        let agent = if self.agent_transport.is_some() {
            match self.agent_config() {
                Ok(config) => Some(config),
                Err(error) => {
                    self.notice = error;
                    return;
                }
            }
        } else {
            None
        };
        let settings = store::Settings {
            mode: if agent.is_some() {
                store::Mode::Agent
            } else if self.compatible {
                store::Mode::Api
            } else {
                store::Mode::Codex
            },
            protocol: self.protocol,
            base_url: self.base_url.clone(),
            model: self.model.clone(),
            effort: self.effort,
            agent,
        };
        let Ok(home) = store::home() else {
            return;
        };
        self.notice = match store::save(&home, &settings) {
            Ok(()) => {
                self.connection.saved = true;
                "Saved AI settings locally.".into()
            }
            Err(error) => error.to_string(),
        };
    }

    pub(super) fn ui(&mut self, ui: &mut Ui, runtime: &mut Option<Runtime>) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(
                    !self.compatible && self.agent_transport.is_none(),
                    "Codex CLI \u{b7} config.toml",
                )
                .clicked()
            {
                self.set_mode(false, None);
            }
            if ui
                .selectable_label(self.compatible, "Bring your own API key")
                .clicked()
            {
                self.set_mode(true, None);
            }
            if ui
                .selectable_label(
                    self.agent_transport == Some(AgentTransport::Acp),
                    "ACP agent",
                )
                .clicked()
            {
                self.set_mode(false, Some(AgentTransport::Acp));
            }
            if ui
                .selectable_label(
                    self.agent_transport == Some(AgentTransport::Cli),
                    "CLI agent",
                )
                .clicked()
            {
                self.set_mode(false, Some(AgentTransport::Cli));
            }
        });
        if let Some(profile) = self.import.ui(ui) {
            self.apply_profile(profile);
        }
        ui.separator();
        if self.agent_transport.is_some() {
            self.agent_ui(ui, runtime);
            return;
        }
        if !self.compatible {
            ui.small("Uses your active Codex provider and login. Load its model list and choose model and effort here.");
            ui.small(
                "Keep Codex CLI on PATH. Provider default preserves the model configured in Codex.",
            );
            self.model_controls(ui, runtime, false);
            self.save_button(ui);
            self.connection_ui(ui);
            return;
        }
        self.protocol_picker(ui);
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
        ui.label("API key \u{b7} optional");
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
        self.model_controls(ui, runtime, false);
        self.save_button(ui);
        if !self.notice.is_empty() {
            ui.small(&self.notice);
        } else if self.models.is_empty() && self.listing.is_none() {
            ui.small("Connect to load models using the saved key for this URL.");
        }
        self.connection_ui(ui);
    }
}

#[cfg(test)]
mod tests;
