use super::{Action, Decision};
use crate::PixelForgeApp;
use crate::icons::{Icon, action};
use eframe::egui::{self, Frame, Ui};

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
