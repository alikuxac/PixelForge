use super::Settings;
use eframe::egui::Ui;
use pixelforge_ai::agents::AgentTransport;
use pixelforge_ai::store;
use std::path::Path;

#[derive(Default)]
pub(super) struct Connection {
    checked: bool,
    pub(super) saved: bool,
    pub(super) status: String,
}

impl Settings {
    pub(super) fn restore_connection(&mut self) {
        if self.connection.checked {
            return;
        }
        self.connection.checked = true;
        #[cfg(not(test))]
        if let Ok(home) = store::home() {
            self.restore_from(&home);
        }
    }

    fn restore_from(&mut self, home: &Path) {
        let path = store::path(home);
        if !path.exists() {
            return;
        }
        self.connection.saved = true;
        match store::load(home) {
            Ok(saved) => {
                self.compatible = saved.mode == store::Mode::Api;
                self.agent_transport = if saved.mode == store::Mode::Agent {
                    saved.agent.as_ref().map(|agent| agent.transport)
                } else {
                    None
                };
                self.protocol = saved.protocol;
                self.base_url = saved.base_url;
                self.model = saved.model;
                self.effort = saved.effort;
                if let Some(agent) = saved.agent {
                    self.agent_command = agent.command;
                    self.agent_args = agent.args.join("\n");
                    self.agent_cwd = agent
                        .cwd
                        .map(|path| path.display().to_string())
                        .unwrap_or_default();
                    if self.agent_transport.is_none() {
                        self.agent_transport = Some(AgentTransport::Acp);
                    }
                }
            }
            Err(_) => {
                self.connection.status = "Could not read the saved AI settings.".into();
            }
        }
    }

    pub(super) fn connection_ui(&mut self, ui: &mut Ui) {
        if !self.connection.saved && self.connection.status.is_empty() {
            return;
        }
        ui.separator();
        ui.strong("Saved settings");
        if self.connection.saved
            && ui
                .button("Forget")
                .on_hover_text(
                    "Remove the saved mode, protocol, URL, model and effort. API keys are managed separately.",
                )
                .clicked()
        {
            self.connection.status = match store::home() {
                Ok(home) => match std::fs::remove_file(store::path(&home)) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        "Could not remove the saved settings.".into()
                    }
                    _ => {
                        self.connection.saved = false;
                        "Saved settings removed.".into()
                    }
                },
                Err(_) => "Could not locate the saved settings.".into(),
            };
        }
        if !self.connection.status.is_empty() {
            ui.small(&self.connection.status);
        } else if self.connection.saved {
            ui.small("Settings are stored locally. API keys are managed separately.");
        }
    }
}

#[cfg(test)]
mod tests;
