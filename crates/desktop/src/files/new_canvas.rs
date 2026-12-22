use crate::{i18n::tr, theme::palette};
use eframe::egui::{self, Align, Color32, FontId, Layout, RichText, Stroke, StrokeKind, vec2};

const PRESETS: [[u32; 2]; 6] = [
    [16, 16],
    [32, 32],
    [64, 64],
    [128, 128],
    [256, 256],
    [320, 180],
];

pub(super) fn ui(ui: &mut egui::Ui, size: &mut [u32; 2]) -> bool {
    let p = palette(ui);
    ui.set_width(592.);
    ui.label(RichText::new(tr("dialog.new.heading")).size(23.).strong());
    ui.label(RichText::new(tr("canvas.subtitle")).color(p.muted));
    ui.add_space(18.);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 20.;
        ui.vertical(|ui| {
            ui.set_width(342.);
            ui.label(RichText::new(tr("canvas.presets")).strong());
            ui.add_space(3.);
            egui::Grid::new("canvas-presets")
                .spacing(vec2(6., 6.))
                .show(ui, |ui| {
                    for (index, preset) in PRESETS.into_iter().enumerate() {
                        let selected = *size == preset;
                        let text = format!("{} \u{00d7} {}", preset[0], preset[1]);
                        let mut button =
                            egui::Button::new(RichText::new(text).color(if selected {
                                p.accent
                            } else {
                                p.text
                            }))
                            .selected(selected);
                        if selected {
                            button = button.fill(p.accent_fill).stroke(Stroke::new(1., p.accent));
                        }
                        let response = ui.add_sized([110., 32.], button);
                        if selected && (response.hovered() || response.has_focus()) {
                            ui.painter().rect_stroke(
                                response.rect.shrink(2.),
                                3,
                                Stroke::new(1., p.accent),
                                StrokeKind::Inside,
                            );
                        }
                        if response.clicked() {
                            *size = preset;
                        }
                        if index % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(15.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                for (index, key) in ["canvas.width", "canvas.height"].into_iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(165.);
                        let label = ui.label(RichText::new(tr(key)).strong());
                        ui.add_sized(
                            [165., 36.],
                            egui::DragValue::new(&mut size[index])
                                .range(1..=1024)
                                .speed(1.)
                                .suffix(" px"),
                        )
                        .labelled_by(label.id);
                    });
                }
            });
            ui.add_space(4.);
            ui.horizontal(|ui| {
                if ui.small_button(tr("canvas.swap")).clicked() {
                    size.swap(0, 1);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.small(RichText::new(tr("canvas.limit")).color(p.muted));
                });
            });
        });
        preview(ui, *size);
    });
    ui.add_space(18.);
    ui.separator();
    ui.add_space(8.);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let create = ui.add_sized(
            [128., 36.],
            egui::Button::new(RichText::new(tr("action.create")).strong().color(p.accent))
                .fill(p.accent_fill)
                .stroke(Stroke::new(1., p.accent)),
        );
        if create.hovered() || create.has_focus() {
            ui.painter().rect_stroke(
                create.rect.shrink(2.),
                3,
                Stroke::new(1., p.accent),
                StrokeKind::Inside,
            );
        }
        if ui
            .add_sized([96., 36.], egui::Button::new(tr("action.cancel")))
            .clicked()
        {
            ui.close();
        }
        create.clicked()
    })
    .inner
}

fn preview(ui: &mut egui::Ui, size: [u32; 2]) {
    let p = palette(ui);
    egui::Frame::new()
        .fill(p.chrome)
        .stroke(Stroke::new(1., p.edge))
        .corner_radius(8)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(200.);
            ui.vertical_centered(|ui| {
                ui.small(RichText::new(tr("canvas.preview")).strong().color(p.muted));
                ui.add_space(8.);
                let (area, _) = ui.allocate_exact_size(vec2(200., 122.), egui::Sense::hover());
                let dimensions = vec2(size[0].max(1) as f32, size[1].max(1) as f32);
                let scale = (174. / dimensions.x).min(112. / dimensions.y);
                let rect = egui::Rect::from_center_size(
                    area.center(),
                    (dimensions * scale).max(vec2(2., 2.)),
                );
                let painter = ui.painter();
                painter.rect_filled(
                    rect.translate(vec2(3., 4.)),
                    0,
                    Color32::from_black_alpha(24),
                );
                painter.rect_filled(rect, 0, p.surface);
                let cell = 8.;
                for y in 0..(rect.height() / cell).ceil() as u32 {
                    for x in 0..(rect.width() / cell).ceil() as u32 {
                        if (x + y) % 2 == 0 {
                            let tile = egui::Rect::from_min_size(
                                rect.min + vec2(x as f32 * cell, y as f32 * cell),
                                vec2(cell, cell),
                            );
                            painter.rect_filled(tile.intersect(rect), 0, p.hover);
                        }
                    }
                }
                painter.rect_stroke(
                    rect,
                    0,
                    Stroke::new(1., p.control_edge),
                    StrokeKind::Outside,
                );
                ui.add_space(8.);
                ui.label(
                    RichText::new(format!("{} \u{00d7} {} px", size[0], size[1]))
                        .font(FontId::monospace(13.))
                        .strong(),
                );
                ui.small(RichText::new(tr("canvas.transparent")).color(p.muted));
            });
        });
}
