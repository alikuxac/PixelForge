use super::Settings;
use eframe::egui::{Button, TextEdit, Ui};
use pixelforge_ai::{
    agents::AgentTransport,
    protocol::{Effort, Protocol},
};
use tokio::runtime::Runtime;

impl Settings {
    pub(super) fn selected_model(&self) -> Option<String> {
        let model = self.model.trim();
        (!model.is_empty()).then(|| model.to_owned())
    }

    pub(super) fn choose_model(&mut self, model: String) {
        self.model = model;
        self.model_filter.clear();
        self.connection.status.clear();
        self.normalize_effort();
    }

    pub(super) fn available_efforts(&self) -> Vec<Effort> {
        if let Some(levels) = self
            .models
            .iter()
            .find(|model| model.id == self.model)
            .and_then(|model| model.efforts.as_ref())
        {
            let mut result = vec![Effort::Off];
            result.extend(
                levels
                    .iter()
                    .copied()
                    .filter(|effort| *effort != Effort::Off),
            );
            result.dedup();
            return result;
        }
        if self.agent_transport == Some(AgentTransport::Acp) {
            return vec![Effort::Off];
        }
        if self.compatible && self.protocol == Protocol::AnthropicMessages {
            return vec![
                Effort::Off,
                Effort::Low,
                Effort::Medium,
                Effort::High,
                Effort::Max,
            ];
        }
        Effort::ALL
            .into_iter()
            .filter(|effort| {
                *effort != Effort::Max || self.agent_transport == Some(AgentTransport::Cli)
            })
            .collect()
    }

    pub(super) fn normalize_effort(&mut self) {
        if !self.available_efforts().contains(&self.effort) {
            self.effort = Effort::Off;
        }
    }

    pub(super) fn model_controls(
        &mut self,
        ui: &mut Ui,
        runtime: &mut Option<Runtime>,
        compact: bool,
    ) {
        let cli = self.agent_transport == Some(AgentTransport::Cli);
        ui.horizontal(|ui| {
            ui.strong("Model");
            if self.listing.is_some() {
                ui.spinner();
                if ui.small_button("Cancel").clicked() { self.listing = None; }
            } else if !cli {
                let label = if self.models.is_empty() { "Load models" } else { "Refresh" };
                if ui.add_enabled(self.key_input.trim().is_empty(), Button::new(label))
                    .on_hover_text("Ask the selected provider for its available models. No artwork or prompt is sent.")
                    .on_disabled_hover_text("Save or clear the typed API key first.")
                    .clicked() && let Err(error) = self.connect(ui.ctx(), runtime) {
                    self.notice = error;
                }
            }
        });
        if !cli {
            let previous = self.model.clone();
            self.model_picker(ui);
            if self.agent_transport == Some(AgentTransport::Acp)
                && previous != self.model
                && let Err(error) = self.connect(ui.ctx(), runtime)
            {
                self.notice = error;
            }
        }
        if (!compact || cli)
            && ui
                .add(
                    TextEdit::singleline(&mut self.model)
                        .desired_width(f32::INFINITY)
                        .char_limit(256)
                        .hint_text(if self.compatible {
                            "Enter a model name"
                        } else {
                            "Empty uses provider default"
                        }),
                )
                .changed()
        {
            self.connection.status.clear();
            self.normalize_effort();
        }
        self.effort_picker(ui);
        if !self.notice.is_empty() {
            ui.small(&self.notice);
        }
        if !compact {
            ui.small("Default effort uses the provider setting. Available levels depend on the selected model.");
        }
    }
}
