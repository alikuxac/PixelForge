use crate::review::{Decision, Review};
use crate::theme::palette;
use eframe::egui::{self, Align, Button, Layout, RichText, ScrollArea, TextEdit, Ui};
use pixelforge_ai::agents::{AgentConfig, AgentTransport};
use pixelforge_ai::models::Model;
use pixelforge_ai::protocol::{Effort, Protocol};
use pixelforge_ai::{MAX_PROMPT_CHARS, Proposal, Request};
use pixelforge_engine::{EditTarget, Editor};
use std::collections::VecDeque;
use tokio::{runtime::Runtime, sync::oneshot, task::AbortHandle};

mod chat;
mod commands;
mod connection;
mod models;
mod panel;
mod profiles;
mod settings;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Assistant {
    pub open: bool,
    enabled: bool,
    settings: Settings,
    configuring: bool,
    share_once: bool,
    prompt: String,
    log: VecDeque<(&'static str, String)>,
    pending: Option<Pending>,
    review: Option<Review>,
    runtime: Option<Runtime>,
    chat: chat::Chat,
}

struct Settings {
    compatible: bool,
    agent_transport: Option<AgentTransport>,
    agent_command: String,
    agent_args: String,
    agent_cwd: String,
    agent_candidates: Vec<AgentConfig>,
    agent_test: Option<Job<String>>,
    agent_test_status: String,
    protocol: Protocol,
    effort: Effort,
    base_url: String,
    model: String,
    key_input: String,
    notice: String,
    models: Vec<Model>,
    model_filter: String,
    listing: Option<Job<Vec<Model>>>,
    import: profiles::Import,
    connection: connection::Connection,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            compatible: false,
            agent_transport: None,
            agent_command: String::new(),
            agent_args: String::new(),
            agent_cwd: String::new(),
            agent_candidates: Vec::new(),
            agent_test: None,
            agent_test_status: String::new(),
            protocol: Protocol::ChatCompletions,
            effort: Effort::Off,
            base_url: "http://localhost:11434/v1".into(),
            model: String::new(),
            key_input: String::new(),
            notice: String::new(),
            models: Vec::new(),
            model_filter: String::new(),
            listing: None,
            import: profiles::Import::default(),
            connection: connection::Connection::default(),
        }
    }
}

struct Pending {
    target: EditTarget,
    job: Job<Proposal>,
}

struct Job<T> {
    abort: AbortHandle,
    result: oneshot::Receiver<Result<T, String>>,
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

impl<T: Send + 'static> Job<T> {
    fn start(
        runtime: &mut Option<Runtime>,
        ctx: &egui::Context,
        job: impl Future<Output = Result<T, String>> + Send + 'static,
    ) -> Result<Self, String> {
        if runtime.is_none() {
            *runtime = Some(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .map_err(|e| format!("Could not start the assistant. {e}"))?,
            );
        }
        let (sender, result) = oneshot::channel();
        let repaint = ctx.clone();
        let task = runtime.as_ref().unwrap().spawn(async move {
            let _ = sender.send(job.await);
            repaint.request_repaint();
        });
        Ok(Self {
            abort: task.abort_handle(),
            result,
        })
    }

    fn poll(&mut self) -> Option<Result<T, String>> {
        match self.result.try_recv() {
            Ok(answer) => Some(answer),
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(oneshot::error::TryRecvError::Closed) => {
                Some(Err("The assistant stopped unexpectedly.".into()))
            }
        }
    }
}

#[derive(Default)]
enum Action {
    #[default]
    None,
    Send,
    Command,
    Review(Decision),
}

impl Assistant {
    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn next_document(&mut self) -> Self {
        self.settings.clear_input();
        Self {
            open: self.open,
            enabled: self.enabled,
            settings: std::mem::take(&mut self.settings),
            runtime: self.runtime.take(),
            chat: std::mem::take(&mut self.chat),
            ..Self::default()
        }
    }

    pub fn button_label(&self) -> &'static str {
        if self.open {
            "Layers"
        } else if self.review.is_some() {
            "Review"
        } else if self.pending.is_some() {
            "AI\u{2026}"
        } else {
            "AI"
        }
    }

    pub(super) fn run_input(&mut self) {
        let input = std::mem::take(&mut self.prompt);
        let Some(command) = commands::parse(&input) else {
            return;
        };
        if let Some(answer) = self.run_command(command) {
            self.message("Command", answer);
        }
    }

    fn message(&mut self, label: &'static str, text: impl Into<String>) {
        self.log.push_back((label, text.into()));
        if self.log.len() > 24 {
            self.log.pop_front();
        }
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        editor: &Editor,
        colors: &crate::Colors,
    ) -> Result<(), String> {
        if !self.enabled || self.pending.is_some() || self.review.is_some() {
            return Err("Enable the assistant and finish the current request first.".into());
        }
        let provider = self.settings.provider()?;
        let palette = self.share_once.then(|| colors.palette());
        let request = Request::new(editor, &self.prompt, palette.as_deref())
            .map_err(|e| e.to_string())?
            .with_history(self.chat.turns().to_vec());
        self.launch(ctx, editor.edit_target(), async move {
            request
                .generate(provider)
                .await
                .map_err(|err| err.to_string())
        })
    }

    fn launch(
        &mut self,
        ctx: &egui::Context,
        target: EditTarget,
        job: impl Future<Output = Result<Proposal, String>> + Send + 'static,
    ) -> Result<(), String> {
        self.pending = Some(Pending {
            target,
            job: Job::start(&mut self.runtime, ctx, job)?,
        });
        let label = if self.share_once {
            "You \u{b7} artwork included"
        } else {
            "You"
        };
        self.share_once = false;
        let prompt = std::mem::take(&mut self.prompt);
        self.chat.push_user(&prompt);
        self.message(label, prompt);
        Ok(())
    }

    pub fn poll(&mut self, editor: &Editor) {
        self.settings.poll_models();
        self.settings.poll_agent_test();
        if self
            .pending
            .as_ref()
            .is_some_and(|p| !editor.matches_target(&p.target))
            || self
                .review
                .as_ref()
                .is_some_and(|r| !editor.matches_target(r.proposal.batch.edit_target()))
        {
            self.pending = None;
            self.review = None;
            self.message(
                "Outdated",
                "The document or selection changed. Send a new request to update the preview.",
            );
            return;
        }
        let Some(job) = &mut self.pending else { return };
        let Some(answer) = job.job.poll() else { return };
        self.pending = None;
        match answer {
            Ok(proposal) => {
                self.chat.push_assistant(&proposal.summary);
                self.message("Assistant", &proposal.summary);
                self.review = Some(Review::new(proposal));
            }
            Err(error) => self.message("Could not preview", error),
        }
    }

    fn ui(&mut self, ui: &mut Ui) -> Action {
        ui.horizontal(|ui| {
            ui.strong("AI assistant");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.checkbox(&mut self.enabled, "Enabled").changed() {
                    if self.enabled {
                        self.settings.restore_connection();
                    } else {
                        self.settings.reset_connection();
                        *self = Self {
                            open: true,
                            settings: std::mem::take(&mut self.settings),
                            ..Self::default()
                        };
                    }
                }
            });
        });
        ui.separator();
        if !self.enabled {
            ui.label("Enable the assistant to turn a description into editable pixels or animation frames.");
            ui.small("You can review each change before applying it. The editor works offline with AI off.");
            return Action::None;
        }
        if let Some(review) = &mut self.review {
            return Action::Review(review.ui(ui));
        }
        let mut action = Action::None;
        ui.horizontal(|ui| {
            let name = match self.settings.agent_transport {
                Some(transport) => transport.label(),
                None if self.settings.compatible => "Compatible API",
                None => "Codex config",
            };
            ui.colored_label(palette(ui).accent, name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.configuring { "Done" } else { "Settings" };
                if ui
                    .add_enabled(self.pending.is_none(), Button::new(label))
                    .clicked()
                {
                    self.configuring = !self.configuring;
                    self.share_once = false;
                    self.settings.clear_input();
                }
            });
        });
        if self.configuring {
            ScrollArea::vertical()
                .id_salt("ai-settings")
                .show(ui, |ui| self.settings.ui(ui, &mut self.runtime));
            return Action::None;
        }
        if self.settings.compatible {
            ui.add(egui::Label::new(&self.settings.base_url).truncate())
                .on_hover_text(&self.settings.base_url);
            ui.small(self.settings.protocol.label());
        }
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            self.settings.model_controls(ui, &mut self.runtime, true);
        });
        let reserve = if self.pending.is_some() { 44. } else { 178. };
        ScrollArea::vertical()
            .id_salt("ai-chat")
            .stick_to_bottom(true)
            .max_height((ui.available_height() - reserve).max(45.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.log.is_empty() {
                    ui.label("Describe a change and review the preview before applying it.");
                    ui.small(
                        "Try \u{201c}Draw a tiny orange campfire and animate the flame in four frames.\u{201d}",
                    );
                }
                for (label, text) in &self.log {
                    ui.label(
                        RichText::new(*label)
                            .small()
                            .color(palette(ui).muted)
                            .strong(),
                    );
                    ui.add(egui::Label::new(text).wrap().selectable(true));
                    ui.add_space(4.);
                }
            });
        ui.separator();
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Generating\u{2026}");
                if ui.button("Cancel").clicked() {
                    self.pending = None;
                    self.message("Canceled", "No edits applied.");
                }
            });
            return Action::None;
        }
        ui.small("Each request sends your prompt and canvas size to the selected provider.");
        ui.checkbox(&mut self.share_once,"Include artwork once")
            .on_hover_text("Include visible pixels on the active cel, palette, selection bounds and frame timing. Large artwork is sampled.");
        let field = ScrollArea::vertical()
            .id_salt("ai-prompt")
            .max_height(62.)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.prompt)
                        .id_salt("edit-prompt")
                        .desired_width(f32::INFINITY)
                        .desired_rows(3)
                        .char_limit(MAX_PROMPT_CHARS)
                        .hint_text("Describe a pixel edit\u{2026}"),
                )
            })
            .inner;
        let shortcut = field.has_focus()
            && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        let can_send = !self.prompt.trim().is_empty();
        let is_command = self.prompt.trim_start().starts_with('/');
        let label = if is_command { "Run" } else { "Send" };
        if ui
            .add_enabled(
                can_send,
                Button::new(label).min_size(egui::vec2(ui.available_width(), 26.)),
            )
            .on_hover_text(crate::help::shortcut(
                "Generate a preview  \u{b7}  Ctrl+Enter",
            ))
            .clicked()
            || (can_send && shortcut)
        {
            action = if is_command {
                Action::Command
            } else {
                Action::Send
            };
        }
        action
    }
}
