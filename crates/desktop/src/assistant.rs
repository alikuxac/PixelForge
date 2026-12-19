//! The assistant has no access to a mutable editor. A response can only become
//! an edit through the explicit Accept action on a rendered proposal.
use crate::{
    PixelForgeApp,
    icons::{Icon, action},
    panels::{ACCENT, MUTED},
    review::{Decision, Review},
};
use eframe::egui::{self, Align, Button, Frame, Layout, RichText, ScrollArea, TextEdit, Ui};
use pixelforge_ai::{MAX_PROMPT_CHARS, Proposal, Provider, Request, compatible, credentials};
use pixelforge_engine::{EditTarget, Editor};
use std::collections::VecDeque;
use tokio::{runtime::Runtime, sync::oneshot, task::AbortHandle};

mod connection;
mod profiles;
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
}

struct Settings {
    compatible: bool,
    base_url: String,
    model: String,
    key_input: String,
    notice: String,
    models: Vec<String>,
    model_filter: String,
    listing: Option<Job<Vec<String>>>,
    import: profiles::Import,
    connection: connection::Connection,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            compatible: false,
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
            ..Self::default()
        }
    }

    pub fn button_label(&self) -> &'static str {
        if self.open {
            "Layers"
        } else if self.review.is_some() {
            "Review"
        } else if self.pending.is_some() {
            "AI…"
        } else {
            "AI"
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
        let request =
            Request::new(editor, &self.prompt, palette.as_deref()).map_err(|e| e.to_string())?;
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
            "You · artwork included"
        } else {
            "You"
        };
        self.share_once = false;
        let prompt = std::mem::take(&mut self.prompt);
        self.message(label, prompt);
        Ok(())
    }

    pub fn poll(&mut self, editor: &Editor) {
        self.settings.poll_models();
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
            let name = if self.settings.compatible {
                "Compatible API"
            } else {
                "Codex config"
            };
            ui.colored_label(ACCENT, name);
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
            ui.add(egui::Label::new(&self.settings.model).truncate());
        }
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
                        "Try “Draw a tiny orange campfire and animate the flame in four frames.”",
                    );
                }
                for (label, text) in &self.log {
                    ui.label(RichText::new(*label).small().color(MUTED).strong());
                    ui.add(egui::Label::new(text).wrap().selectable(true));
                    ui.add_space(4.);
                }
            });
        ui.separator();
        if self.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Generating…");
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
                        .hint_text("Describe a pixel edit…"),
                )
            })
            .inner;
        let shortcut = field.has_focus()
            && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        let can_send = !self.prompt.trim().is_empty();
        if ui
            .add_enabled(
                can_send,
                Button::new("Send").min_size(egui::vec2(ui.available_width(), 26.)),
            )
            .on_hover_text(crate::help::shortcut("Generate a preview  ·  Ctrl+Enter"))
            .clicked()
            || (can_send && shortcut)
        {
            action = Action::Send;
        }
        action
    }
}

impl Settings {
    fn clear_input(&mut self) {
        self.key_input.clear();
        self.notice.clear();
        self.model_filter.clear();
        self.listing = None;
        self.import = profiles::Import::default();
    }

    fn reset_connection(&mut self) {
        self.clear_input();
        self.models.clear();
        self.connection.status.clear();
    }

    fn connect(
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

    fn poll_models(&mut self) {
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

    fn provider(&self) -> Result<Provider, String> {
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

    fn model_picker(&mut self, ui: &mut Ui) {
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

    fn ui(&mut self, ui: &mut Ui, runtime: &mut Option<Runtime>) {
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
        // A password must not survive in egui's per-field undo history.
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

impl PixelForgeApp {
    pub fn assistant_button(&mut self, ui: &mut Ui) {
        let label = self.assistant.button_label();
        if action(
            ui,
            if self.assistant.open {
                Icon::Layers
            } else {
                Icon::Spark
            },
            label,
            "Switch between the assistant and drawing panels",
            true,
            self.assistant.open,
        )
        .clicked()
        {
            self.assistant.open = !self.assistant.open;
            self.sharing.open = false;
            self.hide_panels = false;
        }
    }

    pub fn assistant_panel(&mut self, ctx: &egui::Context, bar: Frame) {
        let width = if ctx.content_rect().width() < 980. {
            246.
        } else {
            308.
        };
        let action = egui::SidePanel::right("assistant")
            .resizable(false)
            .exact_width(width)
            .frame(bar)
            .show(ctx, |ui| self.assistant.ui(ui))
            .inner;
        match action {
            Action::None | Action::Review(Decision::None) => (),
            Action::Send => {
                self.commit_duration();
                self.timeline.stop();
                if let Err(error) = self.assistant.start(ctx, &self.editor, &self.colors) {
                    self.assistant.message("Could not send", error);
                }
            }
            Action::Review(Decision::Reject) => {
                self.assistant.review = None;
                self.assistant.message("Rejected", "No edits applied.");
            }
            Action::Review(Decision::Accept) => {
                if let Some(review) = self.assistant.review.take() {
                    match self.apply_proposal(review.proposal.batch, "AI") {
                        Ok(()) => self.assistant.message("Accepted", &self.status),
                        Err(err) => self.assistant.message("Could not apply", err),
                    }
                }
            }
        }
    }
}
