//! Shared preview and commit path for built-in and external proposals.
use crate::{PixelForgeApp, panels::ACCENT};
use eframe::egui::{self, Button, Color32, ScrollArea, Ui};
use pixelforge_ai::Proposal;
use pixelforge_engine::PreparedBatch;
use pixelforge_renderer::upload_cel;

pub(super) struct Review {
    pub proposal: Proposal,
    pub frame: usize,
    texture: Option<egui::TextureHandle>,
}

#[derive(Default)]
pub(super) enum Decision {
    #[default]
    None,
    Accept,
    Reject,
}

impl Review {
    pub fn new(proposal: Proposal) -> Self {
        Self {
            frame: proposal.batch.active_frame(),
            proposal,
            texture: None,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) -> Decision {
        let batch = &self.proposal.batch;
        ui.horizontal(|ui| {
            ui.colored_label(ACCENT, "Preview");
            ui.small(format!(
                "{} commands · {} layers",
                self.proposal.command_count,
                batch.layers().len()
            ));
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(self.frame > 0, Button::new("<")).clicked() {
                self.frame -= 1;
                self.texture = None;
            }
            let ms = batch
                .frame_duration(self.frame)
                .expect("valid preview index");
            ui.label(format!(
                "{} / {}  ·  {} ms",
                self.frame + 1,
                batch.frame_count(),
                ms
            ));
            if ui
                .add_enabled(self.frame + 1 < batch.frame_count(), Button::new(">"))
                .clicked()
            {
                self.frame += 1;
                self.texture = None;
            }
        });
        let texture = self.texture.get_or_insert_with(|| {
            let image = batch
                .composite_frame(self.frame)
                .expect("validated canvas and frame");
            upload_cel(ui, None, &image)
        });
        let height = (ui.available_height() - 155.).clamp(96., ui.available_width());
        let area = ui
            .allocate_space(egui::vec2(ui.available_width(), height))
            .1;
        let size = texture.size_vec2();
        let scale = (area.size() / size).min_elem();
        let rect = egui::Rect::from_center_size(area.center(), size * scale);
        egui::color_picker::show_color_at(ui.painter(), Color32::TRANSPARENT, rect);
        egui::Image::new(&*texture).paint_at(ui, rect);
        let mut action = Decision::None;
        ui.horizontal(|ui| {
            let size = egui::vec2(
                (ui.available_width() - ui.spacing().item_spacing.x) / 2.,
                28.,
            );
            if ui
                .add_sized(
                    size,
                    Button::new("Accept").fill(ui.visuals().selection.bg_fill),
                )
                .clicked()
            {
                action = Decision::Accept;
            }
            if ui.add_sized(size, Button::new("Reject")).clicked() {
                action = Decision::Reject;
            }
        });
        ui.small("Accept applies the whole batch as one undo step.");
        ScrollArea::vertical()
            .id_salt("review-summary")
            .show(ui, |ui| {
                ui.add(egui::Label::new(&self.proposal.summary).wrap());
            });
        action
    }
}

impl PixelForgeApp {
    pub(super) fn apply_proposal(
        &mut self,
        batch: PreparedBatch,
        source: &str,
    ) -> Result<(), String> {
        self.commit_duration();
        if !self
            .editor
            .accept_batch(batch)
            .map_err(|err| err.to_string())?
        {
            return Err("The proposal would make no changes.".into());
        }
        self.timeline.stop();
        self.timeline.cel_opacity = None;
        self.gesture = None;
        self.opacity = None;
        self.name = self.layer().name().to_owned();
        self.sync_dimensions();
        self.status = crate::help::shortcut(&format!("Applied {source} edits · Ctrl+Z to undo"));
        Ok(())
    }
}
