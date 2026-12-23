use super::Settings;
use eframe::egui::{self, Button, Ui};
use pixelforge_ai::profiles::{self, Kind, Profile, Source};
use std::path::Path;

#[derive(Default)]
pub(super) enum Import {
    #[default]
    Closed,
    Sources(Vec<Source>),
    Preview {
        profiles: Vec<Profile>,
        selected: usize,
    },
    Error(String),
}

impl Import {
    fn inspect(path: &Path) -> Self {
        match profiles::load(path) {
            Ok(profiles) => Self::Preview {
                profiles,
                selected: 0,
            },
            Err(e) => Self::Error(e.to_string()),
        }
    }

    pub(super) fn ui(&mut self, ui: &mut Ui) -> Option<Profile> {
        ui.horizontal(|ui| {
            if ui
                .button("Detect agents")
                .on_hover_text("Look for known agent settings files. Choose one to inspect it.")
                .clicked()
            {
                *self = Self::Sources(profiles::discover());
            }
            if ui
                .button("Import file\u{2026}")
                .on_hover_text("Preview provider settings from a file. Keys stay private.")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Agent settings", &["json", "jsonc", "toml"])
                    .pick_file()
            {
                *self = Self::inspect(&path);
            }
        });
        match self {
            Self::Closed => return None,
            Self::Error(error) => {
                ui.small(error.as_str());
            }
            Self::Sources(sources) => {
                if sources.is_empty() {
                    ui.small("No settings found. Choose an agent settings file to import.");
                } else {
                    ui.small("Choose a file to preview. Keys stay in the original file.");
                }
                for source in sources {
                    let name = source
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    if ui
                        .add(Button::new(format!("{} \u{b7} {name}", source.agent)).truncate())
                        .on_hover_text(source.path.display().to_string())
                        .clicked()
                    {
                        *self = Self::inspect(&source.path);
                        break;
                    }
                }
            }
            Self::Preview { profiles, selected } => {
                ui.small("Review the provider and model. No keys are imported.");
                let label = |p: &Profile| {
                    if p.model.is_empty() {
                        p.provider.clone()
                    } else {
                        format!("{} \u{b7} {}", p.provider, p.model)
                    }
                };
                let width = ui.available_width();
                egui::ComboBox::from_id_salt("agent-profiles")
                    .width(width)
                    .height(168.)
                    .truncate()
                    .selected_text(label(&profiles[*selected]))
                    .show_ui(ui, |ui| {
                        ui.set_max_width((width - 12.).max(80.));
                        for (i, profile) in profiles.iter().enumerate() {
                            let name = label(profile);
                            if ui
                                .add(Button::selectable(*selected == i, &name).truncate())
                                .on_hover_text(name)
                                .clicked()
                            {
                                *selected = i;
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text(label(&profiles[*selected]));
                let profile = &profiles[*selected];
                if !profile.base_url.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt(("profile-url", *selected))
                        .max_height(58.)
                        .min_scrolled_height(24.)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(&profile.base_url).wrap().selectable(true));
                        });
                }
                let action = match profile.kind {
                    Kind::CodexCli => {
                        ui.small(
                            "Uses the active Codex provider and login. Choose a model after loading its list.",
                        );
                        "Use Codex CLI"
                    }
                    Kind::ChatCompletions | Kind::Responses | Kind::AnthropicMessages => {
                        "Use profile"
                    }
                    Kind::Unsupported(reason) => {
                        ui.small(reason);
                        "Use profile"
                    }
                };
                if ui
                    .add_enabled(
                        !matches!(profile.kind, Kind::Unsupported(_)),
                        Button::new(action),
                    )
                    .clicked()
                {
                    return Some(profile.clone());
                }
            }
        }
        if ui.small_button("Dismiss").clicked() {
            *self = Self::Closed;
        }
        None
    }
}

impl Settings {
    pub(super) fn apply_profile(&mut self, profile: Profile) {
        match profile.kind {
            Kind::Unsupported(_) => return,
            Kind::CodexCli => {
                self.compatible = false;
                self.agent_transport = None;
                self.model.clear();
                self.effort = pixelforge_ai::protocol::Effort::Off;
            }
            Kind::ChatCompletions | Kind::Responses | Kind::AnthropicMessages => {
                self.compatible = true;
                self.agent_transport = None;
                self.protocol = profile
                    .kind
                    .protocol()
                    .expect("classified protocol for an API profile");
                self.base_url = profile.base_url;
                self.model = profile.model;
            }
        }
        self.reset_connection();
    }
}
