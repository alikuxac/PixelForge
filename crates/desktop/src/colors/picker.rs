use crate::panels::ACCENT;
use eframe::egui::{
    self, Color32, Key, Mesh, Rect, Response, Sense, StrokeKind, Ui, WidgetInfo, color_picker,
    ecolor::{hsv_from_rgb, rgb_from_hsv},
    pos2, vec2,
};
use pixelforge_engine::Rgba;

// Work directly in sRGB so the gradients match familiar paint-tool HSV values.
// Keep hue and saturation while dragging through grey or black, and preserve
// the straight RGB channels even when the pixel is fully transparent.
#[derive(Clone, Copy)]
pub(super) struct Picker {
    hue: f32,
    saturation: f32,
    value: f32,
    pub(super) alpha: u8,
}

impl Picker {
    pub(super) fn new([r, g, b, alpha]: Rgba) -> Self {
        let (hue, saturation, value) = hsv_from_rgb([r, g, b].map(|n| f32::from(n) / 255.0));
        Self {
            hue,
            saturation,
            value,
            alpha,
        }
    }

    pub(super) fn rgba(self) -> Rgba {
        let [r, g, b] = rgb_from_hsv((self.hue, self.saturation, self.value)).map(byte);
        [r, g, b, self.alpha]
    }

    pub(super) fn ui(&mut self, ui: &mut Ui, height: f32) -> bool {
        let before = *self;
        ui.horizontal(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x - 18.0;
            let (field, area) =
                ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
            let (rail, hue) = ui.allocate_exact_size(vec2(18.0, height), Sense::click_and_drag());
            if let Some(pos) = area.interact_pointer_pos() {
                self.saturation = egui::remap_clamp(pos.x, field.x_range(), 0.0..=1.0);
                self.value = egui::remap_clamp(pos.y, field.y_range(), 1.0..=0.0);
            }
            if let Some(pos) = hue.interact_pointer_pos() {
                self.hue = egui::remap_clamp(pos.y, rail.y_range(), 0.0..=1.0);
            }
            let [x, y] = arrows(ui, &area, true, true);
            self.saturation = (self.saturation + x / 255.0).clamp(0.0, 1.0);
            self.value = (self.value - y / 255.0).clamp(0.0, 1.0);
            let [_, y] = arrows(ui, &hue, false, true);
            self.hue = (self.hue + y / 360.0).clamp(0.0, 1.0);

            // Overlay a transparent-to-black gradient on white-to-hue.
            let mut mesh = Mesh::default();
            gradient(&mut mesh, field, Color32::WHITE, hue_color(self.hue), false);
            gradient(&mut mesh, field, Color32::TRANSPARENT, Color32::BLACK, true);
            for i in 0..6 {
                let start = i as f32 / 6.0;
                let end = (i + 1) as f32 / 6.0;
                let stripe = Rect::from_x_y_ranges(
                    rail.x_range(),
                    egui::lerp(rail.y_range(), start)..=egui::lerp(rail.y_range(), end),
                );
                gradient(&mut mesh, stripe, hue_color(start), hue_color(end), true);
            }
            ui.painter().add(mesh);
            let marker = pos2(
                egui::lerp(field.x_range(), self.saturation),
                egui::lerp(field.y_range(), 1.0 - self.value),
            );
            ui.painter()
                .circle_stroke(marker, 4.5, (3.0, Color32::BLACK));
            ui.painter()
                .circle_stroke(marker, 4.5, (1.5, Color32::WHITE));
            let point = pos2(rail.center().x, egui::lerp(rail.y_range(), self.hue));
            handle(
                ui,
                Rect::from_center_size(point, vec2(rail.width() + 2.0, 5.0)),
            );
            let label = format!(
                "Saturation {:.0}% · Value {:.0}%",
                self.saturation * 100.0,
                self.value * 100.0
            );
            area.widget_info(|| {
                WidgetInfo::labeled(egui::WidgetType::ColorButton, ui.is_enabled(), &label)
            });
            area.on_hover_cursor(egui::CursorIcon::Crosshair)
                .on_hover_text(label);
            hue.widget_info(|| WidgetInfo::slider(ui.is_enabled(), self.hue as f64 * 360.0, "Hue"));
            hue.on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text(format!("Hue · {:.0}°", self.hue * 360.0));
        });

        let (bar, alpha) =
            ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::click_and_drag());
        if let Some(pos) = alpha.interact_pointer_pos() {
            self.alpha = byte(egui::remap_clamp(pos.x, bar.x_range(), 0.0..=1.0));
        }
        let [x, _] = arrows(ui, &alpha, true, false);
        self.alpha = (self.alpha as f32 + x).clamp(0.0, 255.0) as u8;
        color_picker::show_color_at(ui.painter(), Color32::TRANSPARENT, bar);
        let [r, g, b, _] = self.rgba();
        let mut mesh = Mesh::default();
        gradient(
            &mut mesh,
            bar,
            Color32::TRANSPARENT,
            Color32::from_rgb(r, g, b),
            false,
        );
        ui.painter().add(mesh);
        let point = pos2(
            egui::lerp(bar.x_range(), self.alpha as f32 / 255.0),
            bar.center().y,
        );
        handle(
            ui,
            Rect::from_center_size(point, vec2(5.0, bar.height() + 2.0)),
        );
        alpha.widget_info(|| WidgetInfo::slider(ui.is_enabled(), self.alpha as f64, "Alpha"));
        alpha
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text("Alpha · Transparent to opaque");
        before.rgba() != self.rgba()
    }
}

fn byte(unit: f32) -> u8 {
    (unit * 255.0).round() as u8
}

fn hue_color(hue: f32) -> Color32 {
    let [r, g, b] = rgb_from_hsv((hue, 1.0, 1.0)).map(byte);
    Color32::from_rgb(r, g, b)
}

fn gradient(mesh: &mut Mesh, rect: Rect, start: Color32, end: Color32, vertical: bool) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), start);
    mesh.colored_vertex(rect.right_top(), if vertical { start } else { end });
    mesh.colored_vertex(rect.left_bottom(), if vertical { end } else { start });
    mesh.colored_vertex(rect.right_bottom(), end);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i + 1, i + 2, i + 3);
}

fn handle(ui: &Ui, rect: Rect) {
    ui.painter().rect_stroke(
        rect.expand(1.0),
        1,
        (1.0, Color32::BLACK),
        StrokeKind::Inside,
    );
    ui.painter()
        .rect_stroke(rect, 1, (1.5, Color32::WHITE), StrokeKind::Inside);
}

fn arrows(ui: &Ui, response: &Response, horizontal: bool, vertical: bool) -> [f32; 2] {
    if !response.has_focus() {
        return [0.0; 2];
    }
    ui.painter().rect_stroke(
        response.rect.expand(1.5),
        1,
        (1.5, ACCENT),
        StrokeKind::Inside,
    );
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            response.id,
            egui::EventFilter {
                horizontal_arrows: horizontal,
                vertical_arrows: vertical,
                ..Default::default()
            },
        )
    });
    ui.input(|i| {
        let delta = |inc, dec| i.num_presses(inc) as f32 - i.num_presses(dec) as f32;
        [
            delta(Key::ArrowRight, Key::ArrowLeft),
            delta(Key::ArrowDown, Key::ArrowUp),
        ]
    })
}
