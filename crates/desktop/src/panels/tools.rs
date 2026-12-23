use super::heading;
use crate::theme::palette;
use crate::{PixelForgeApp, TOOLS, Tool, i18n::tr, icons::Icon};
use eframe::egui::{self, Align2, FontId, Rect, Sense, Ui, vec2};

impl PixelForgeApp {
    pub(super) fn tool_panel(&mut self, ui: &mut Ui, compact: bool) {
        heading(ui, tr("panel.tools"));
        let row_height = if compact { 21. } else { 32. };
        for (tool, name, key) in TOOLS {
            let left = self.tools[0] == tool;
            let right = self.tools[1] == tool;
            let (r, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::click());
            let painter = ui.painter();
            let fg = if left {
                palette(ui).accent
            } else if right {
                palette(ui).secondary
            } else {
                ui.visuals().text_color()
            };
            if left || right || response.hovered() || response.has_focus() {
                let fill = if response.hovered() {
                    ui.visuals().widgets.hovered.weak_bg_fill
                } else if left {
                    ui.visuals().selection.bg_fill
                } else {
                    palette(ui).secondary_fill
                };
                painter.rect_filled(r, 4, fill);
                if left || right {
                    painter.rect_filled(
                        Rect::from_min_size(r.min + vec2(0., 2.), vec2(3., row_height - 4.)),
                        1,
                        fg,
                    );
                }
                if response.has_focus() {
                    painter.rect_stroke(r, 4, (1.5, palette(ui).accent), egui::StrokeKind::Inside);
                }
            }
            let key = key.name();
            Icon::Tool(tool).paint(
                ui,
                r.left_center() + vec2(18., 0.),
                if compact { 17. } else { 21. },
                fg,
                if left || right {
                    fg
                } else {
                    palette(ui).secondary
                },
            );
            painter.text(
                r.left_center() + vec2(35., 0.),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(13.5),
                fg,
            );
            let badge = match (left, right) {
                (true, true) => "LR",
                (true, false) => "L",
                (false, true) => "R",
                _ => "",
            };
            painter.text(
                r.right_center() - vec2(31., 0.),
                Align2::RIGHT_CENTER,
                badge,
                FontId::monospace(12.),
                fg,
            );
            painter.text(
                r.right_center() - vec2(12., 0.),
                Align2::CENTER_CENTER,
                key,
                FontId::monospace(11.5),
                palette(ui).muted,
            );
            if response.clicked() {
                self.tools[0] = tool;
                self.crop = None;
            }
            if response.secondary_clicked() {
                self.tools[1] = tool;
                self.crop = None;
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    left || right,
                    format!("{name} {badge}"),
                )
            });
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("{name}  ·  {key} for left, Shift+{key} for right"));
        }
        if !compact || self.editor.selection().is_none() {
            ui.small("Left or right click to assign");
        }
        ui.checkbox(&mut self.filled, tr("label.filled_shapes"));
        ui.checkbox(&mut self.dither, tr("label.dither"));
        ui.horizontal(|ui| {
            ui.label(tr("label.brush_size"));
            ui.add(egui::DragValue::new(&mut self.brush_size).range(1..=64));
        });
        ui.horizontal(|ui| {
            ui.label(tr("label.tolerance"));
            ui.add(egui::DragValue::new(&mut self.tolerance).range(0..=255));
        });
        if self.tools.contains(&Tool::Shade) {
            ui.separator();
            ui.strong("Shading");
            ui.horizontal(|ui| {
                ui.label("Strength");
                ui.add(
                    egui::DragValue::new(&mut self.shade_amount)
                        .range(1..=100)
                        .suffix("%"),
                );
            });
            ui.small("Left lightens, right darkens.");
            ui.small("Keeps transparency.");
        }
        if self.tools.contains(&Tool::IsometricBox) {
            ui.separator();
            ui.strong("Isometric box");
            ui.small("Drag the box bounds.");
            ui.horizontal(|ui| {
                ui.label("Roof depth");
                ui.add(
                    egui::DragValue::new(&mut self.iso_depth)
                        .range(10..=45)
                        .suffix("%"),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Face shade");
                ui.add(
                    egui::DragValue::new(&mut self.iso_shading)
                        .range(0..=100)
                        .suffix("%"),
                );
            });
            ui.small("Enable Filled shapes for shaded faces.");
        }
        if self.tools.contains(&Tool::Zoom) {
            ui.small("Zoom: left in, right out at the pointer.");
        }
        if self.tools.contains(&Tool::Pan) {
            ui.small("Pan: drag with the assigned button.");
        }
        self.structured_tools(ui);
    }
}
