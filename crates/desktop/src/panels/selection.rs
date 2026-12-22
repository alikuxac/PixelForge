use super::heading;
use crate::{
    PixelForgeApp,
    help::shortcut,
    i18n::tr,
    icons::{Icon, action},
};
use eframe::egui::{self, Button, Ui};
use pixelforge_engine::{Edit, Point, Selection, Transform};

impl PixelForgeApp {
    pub(super) fn selection_panel(&mut self, ui: &mut Ui) {
        if let Some(reference) = self.view.reference.as_mut() {
            heading(ui, tr("panel.reference"));
            ui.small(&reference.name);
            ui.checkbox(&mut reference.visible, tr("reference.visible"));
            ui.horizontal(|ui| {
                ui.label(tr("reference.opacity"));
                ui.add(egui::Slider::new(&mut reference.opacity, 0.0..=1.0).show_value(false));
            });
            if ui.button(tr("reference.remove")).clicked() {
                self.view.reference = None;
                self.status = "Reference image removed".into();
            }
            ui.separator();
        }
        if let Some(region) = self.crop {
            heading(ui, tr("panel.crop"));
            ui.monospace(format!(
                "{}×{} at {}, {}",
                region.width, region.height, region.origin.x, region.origin.y
            ));
            ui.horizontal(|ui| {
                if ui
                    .button(tr("action.apply_crop"))
                    .on_hover_text(shortcut("Apply crop  ·  Enter"))
                    .clicked()
                {
                    self.apply_crop();
                }
                if ui
                    .button(tr("action.cancel"))
                    .on_hover_text(shortcut("Cancel crop  ·  Esc"))
                    .clicked()
                {
                    self.crop = None;
                    self.status = "Crop cancelled".into();
                }
            });
            ui.separator();
        }
        heading(ui, tr("panel.selection"));
        ui.horizontal(|ui| {
            if ui
                .button(tr("label.select_all"))
                .on_hover_text(shortcut("Ctrl+A"))
                .clicked()
            {
                self.select_all();
            }
            if ui
                .add_enabled(
                    self.editor.selection().is_some(),
                    Button::new(tr("menu.deselect")),
                )
                .on_hover_text(shortcut("Ctrl+D"))
                .clicked()
            {
                self.select(None);
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.editor.selection().is_some(),
                    Button::new(tr("menu.invert_selection")),
                )
                .clicked()
            {
                self.invert_selection();
            }
        });
        ui.horizontal(|ui| {
            for (mode, label) in [
                (pixelforge_engine::Combine::Replace, "■"),
                (pixelforge_engine::Combine::Add, "+"),
                (pixelforge_engine::Combine::Subtract, "−"),
                (pixelforge_engine::Combine::Intersect, "∩"),
            ] {
                if ui
                    .selectable_label(self.combine == mode, label)
                    .on_hover_text(match mode {
                        pixelforge_engine::Combine::Replace => {
                            "New selections replace the current one"
                        }
                        pixelforge_engine::Combine::Add => "Add the new area to the selection",
                        pixelforge_engine::Combine::Subtract => {
                            "Remove the new area from the selection"
                        }
                        pixelforge_engine::Combine::Intersect => "Keep only the overlap",
                    })
                    .clicked()
                {
                    self.combine = mode;
                }
            }
        });
        let cel = self.editor.cel();
        let origin = cel.offset();
        if (origin != Point::default() || [cel.width(), cel.height()] != self.size)
            && ui.button(tr("label.select_cel"))
                .on_hover_text("Select the whole layer, including off-canvas pixels. Use arrow keys to move it back.")
                .clicked()
        {
            let end = Point::new(
                origin.x + (cel.width() - 1) as i32,
                origin.y + (cel.height() - 1) as i32,
            );
            self.select(Some(Selection::rectangle(origin, end).expect("cel bounds")));
        }
        let Some(mask) = self.editor.selection() else {
            ui.small("Use Select or Wand, then Move to drag pixels.");
            return;
        };
        let origin = mask.origin();
        ui.monospace(format!(
            "{}×{} at {}, {}",
            mask.width(),
            mask.height(),
            origin.x,
            origin.y
        ));
        ui.add_enabled_ui(self.layer().visible() && !self.layer().locked(), |ui| {
            ui.horizontal(|ui| {
                if action(ui, Icon::FlipX, "Flip H", "Flip horizontally", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::FlipHorizontal));
                }
                if action(ui, Icon::FlipY, "Flip V", "Flip vertically", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::FlipVertical));
                }
            });
            ui.horizontal(|ui| {
                if action(ui, Icon::RotateLeft, "−90°", "Rotate left", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::RotateCcw));
                }
                if action(ui, Icon::RotateRight, "+90°", "Rotate right", true, false).clicked() {
                    self.apply(Edit::Transform(Transform::RotateCw));
                }
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.resize[0])
                        .range(1..=4096)
                        .prefix("W "),
                );
                ui.add(
                    egui::DragValue::new(&mut self.resize[1])
                        .range(1..=4096)
                        .prefix("H "),
                );
            });
            ui.horizontal(|ui| {
                if ui.button(tr("action.resize")).clicked() {
                    let [width, height] = self.resize;
                    self.apply(Edit::Transform(Transform::Resize { width, height }));
                }
                if ui
                    .button(tr("action.clear"))
                    .on_hover_text("Clear selected pixels  ·  Delete")
                    .clicked()
                {
                    self.apply(Edit::ClearSelectionPixels);
                }
            });
            ui.small("Arrow keys nudge by 1 px");
        });
    }
}
