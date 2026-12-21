mod picker;

use crate::panels::{ACCENT, MINT, MUTED, PANEL};
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    WidgetType, color_picker, vec2,
};
use picker::Picker;
use pixelforge_engine::Rgba;

const SLOT_ACCENTS: [Color32; 2] = [ACCENT, MINT];
const PALETTE: [Rgba; 24] = [
    [251, 216, 176, 255],
    [255, 184, 102, 255],
    [245, 208, 84, 255],
    [172, 228, 137, 255],
    [102, 223, 204, 255],
    [140, 202, 251, 255],
    [197, 168, 255, 255],
    [238, 149, 181, 255],
    [232, 112, 76, 255],
    [190, 78, 71, 255],
    [184, 129, 53, 255],
    [74, 165, 109, 255],
    [43, 142, 142, 255],
    [65, 118, 195, 255],
    [125, 91, 169, 255],
    [165, 71, 121, 255],
    [255, 255, 255, 255],
    [236, 236, 236, 255],
    [183, 190, 204, 255],
    [121, 132, 154, 255],
    [73, 81, 103, 255],
    [38, 40, 48, 255],
    [0, 0, 0, 255],
    [0, 0, 0, 0],
];

// Each preset has three rows of eight colors. The project swatches stay available
// across presets and are the only palette entries written to a PXF file.
const fn opaque(values: [u32; 24]) -> [Rgba; 24] {
    let mut colors = [[0; 4]; 24];
    let mut i = 0;
    while i < colors.len() {
        colors[i] = (values[i] << 8 | 255).to_be_bytes();
        i += 1;
    }
    colors
}

const PRESETS: [(&str, [Rgba; 24]); 3] = [
    ("Studio", PALETTE),
    (
        "Lagoon",
        opaque([
            0x172342, 0x203862, 0x265785, 0x317da5, 0x4ea7c4, 0x75c7d5, 0xa8e7e7, 0xe3fff4,
            0x14343c, 0x175252, 0x1b7365, 0x369972, 0x62be7e, 0x95d981, 0xc7ed98, 0xf9fac6,
            0x33264b, 0x563e67, 0x84557b, 0xba788a, 0xec9990, 0xffbd96, 0xffddac, 0xffefd4,
        ]),
    ),
    (
        "Ember",
        opaque([
            0x2c1728, 0x522334, 0x82353c, 0xb33f38, 0xdb562f, 0xf78440, 0xffba61, 0xffe795,
            0x261936, 0x473054, 0x694169, 0x904978, 0xc75c80, 0xe98190, 0xffadac, 0xffddd0,
            0x191b2e, 0x2e344c, 0x424e68, 0x61748b, 0x819aae, 0xaebdca, 0xdadfe1, 0xfff7ed,
        ]),
    ),
];

pub(super) struct Colors {
    slots: [Rgba; 2],
    hex: [String; 2],
    picker: [Picker; 2],
    active: usize,
    preset: usize,
    pub(super) custom: Vec<Rgba>,
}

impl Default for Colors {
    fn default() -> Self {
        let slots = [PALETTE[8], PALETTE[17]];
        Self {
            slots,
            hex: slots.map(encode_hex),
            picker: slots.map(Picker::new),
            active: 0,
            preset: 0,
            custom: Vec::new(),
        }
    }
}

impl Colors {
    pub fn fresh_document(&self) -> Self {
        Self {
            slots: self.slots,
            hex: self.hex.clone(),
            picker: self.picker,
            active: self.active,
            ..Self::default()
        }
    }

    pub fn opened_document(&self, palette: Vec<Rgba>) -> Self {
        Self {
            slots: self.slots,
            hex: self.hex.clone(),
            picker: self.picker,
            active: self.active,
            custom: palette.into_iter().take(256).collect(),
            ..Self::default()
        }
    }

    // Project swatches are append-only for the lifetime of a shared document.
    pub fn palette_key(&self) -> (usize, usize) {
        (self.preset, self.custom.len())
    }

    pub fn palette_len(&self) -> usize {
        self.custom.len() + self.builtins().len()
    }

    fn builtins(&self) -> &'static [Rgba; 24] {
        &PRESETS[self.preset].1
    }

    pub fn palette(&self) -> Vec<Rgba> {
        self.custom
            .iter()
            .chain(self.builtins())
            .copied()
            .take(256)
            .collect()
    }

    pub fn get(&self, slot: usize) -> Rgba {
        self.slots[slot]
    }

    pub fn set(&mut self, slot: usize, color: Rgba) {
        self.active = slot;
        self.slots[slot] = color;
        self.hex[slot] = encode_hex(color);
        self.picker[slot] = Picker::new(color);
    }

    pub fn swap(&mut self) {
        self.slots.swap(0, 1);
        self.hex.swap(0, 1);
        self.picker.swap(0, 1);
    }

    pub fn ui(&mut self, ui: &mut Ui) -> PaletteAction {
        let mut requested = PaletteAction::None;
        ui.scope(|ui| {
            let compact = ui.ctx().content_rect().height() < 700.0;
            let gap = if compact { 3.0 } else { 5.0 };
            let row = if compact { 21.0 } else { 24.0 };
            ui.set_max_width(ui.available_width().min(232.0));
            ui.spacing_mut().item_spacing = vec2(4.0, gap);
            ui.spacing_mut().interact_size = vec2(22.0, row);
            ui.spacing_mut().button_padding = vec2(5.0, 2.0);
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 34.0) * 0.5;
                let size = vec2(width, row + 3.0);
                self.target(ui, 0, size);
                if action(ui, Action::Swap, true).clicked() {
                    self.swap();
                }
                self.target(ui, 1, size);
            });
            let slot = self.active;
            let height = if compact { 64.0 } else { 112.0 };
            if self.picker[slot].ui(ui, height) {
                self.slots[slot] = self.picker[slot].rgba();
                self.hex[slot] = encode_hex(self.slots[slot]);
            }
            ui.horizontal(|ui| self.inputs(ui, slot));
            let valid = parse_hex(&self.hex[slot]).is_some();
            if !valid {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    RichText::new("Use RRGGBB or RRGGBBAA").small(),
                );
            }
            requested = self.palette_ui(ui, compact, valid);
        });
        requested
    }

    fn target(&mut self, ui: &mut Ui, slot: usize, size: Vec2) {
        let name = ["Left", "Right"][slot];
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            self.active = slot;
        }
        let active = slot == self.active;
        let hex = encode_hex(self.slots[slot]);
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::ColorButton,
                ui.is_enabled(),
                active,
                format!("{name} mouse color #{hex}"),
            )
        });
        let visuals = ui.style().interact(&response);
        let painter = ui.painter();
        painter.rect_filled(rect, 3, visuals.weak_bg_fill);
        if active || response.has_focus() {
            let color = if response.has_focus() {
                Color32::WHITE
            } else {
                SLOT_ACCENTS[slot]
            };
            painter.rect_stroke(rect, 3, (1.5, color), StrokeKind::Inside);
        }
        let mut swatch = rect.shrink(4.0);
        swatch.max.x = rect.center().x;
        color_picker::show_color_at(painter, preview(self.slots[slot]), swatch);
        painter.text(
            rect.center() + vec2(size.x * 0.23, 0.0),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(12.0),
            if active {
                SLOT_ACCENTS[slot]
            } else {
                visuals.text_color()
            },
        );
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("Edit {name} mouse color · #{hex}"));
    }

    fn inputs(&mut self, ui: &mut Ui, slot: usize) {
        let label = ui.label(RichText::new("Hex").color(MUTED));
        let response = ui
            .add(
                egui::TextEdit::singleline(&mut self.hex[slot])
                    .id_salt(("ink-hex", slot))
                    .desired_width((ui.available_width() - 101.0).max(76.0))
                    .font(egui::TextStyle::Monospace),
            )
            .labelled_by(label.id);
        let parsed = parse_hex(&self.hex[slot]);
        if response.changed()
            && let Some(color) = parsed
        {
            self.slots[slot] = color;
            self.picker[slot] = Picker::new(color);
        }
        if response.lost_focus() && parsed.is_some() {
            self.hex[slot] = encode_hex(self.slots[slot]);
        }
        if parsed.is_none() {
            ui.painter().rect_stroke(
                response.rect,
                2,
                (1.0, ui.visuals().error_fg_color),
                StrokeKind::Inside,
            );
        }
        response.on_hover_text("Hex RGB or RGBA, with an optional #");
        let label = ui.label(RichText::new("Alpha").color(MUTED));
        let value = &mut self.slots[slot][3];
        if ui
            .add_sized(
                [ui.available_width(), ui.spacing().interact_size.y],
                egui::DragValue::new(value).range(0..=255),
            )
            .labelled_by(label.id)
            .on_hover_text("Alpha · 0 is transparent, 255 is opaque")
            .changed()
        {
            self.picker[slot].alpha = *value;
            self.hex[slot] = encode_hex(self.slots[slot]);
        }
    }

    fn palette_ui(&mut self, ui: &mut Ui, compact: bool, valid: bool) -> PaletteAction {
        let mut added = false;
        let mut requested = PaletteAction::None;
        ui.horizontal(|ui| {
            let label = ui.label(RichText::new("Palette").strong());
            egui::ComboBox::from_id_salt("palette-preset")
                .width(ui.available_width() - 62.0)
                .show_index(ui, &mut self.preset, PRESETS.len(), |index| {
                    PRESETS[index].0
                })
                .labelled_by(label.id)
                .on_hover_text("Change preset · Project swatches stay available");
            let color = self.slots[self.active];
            let can_add = valid && !self.custom.contains(&color);
            if action(ui, Action::Add, can_add)
                .on_disabled_hover_text(if valid {
                    "Already in the project palette"
                } else {
                    "Enter a valid hex color"
                })
                .clicked()
            {
                self.custom.push(color);
                added = true;
            }
            ui.menu_button("⋯", |ui| {
                if ui.button("Import palette…").clicked() {
                    requested = PaletteAction::Import;
                    ui.close();
                }
                if ui.button("Export palette…").clicked() {
                    requested = PaletteAction::Export;
                    ui.close();
                }
            })
            .response
            .on_hover_text("Import or export the project palette");
        });
        let height = if compact { 15.0 } else { 22.0 };
        ui.spacing_mut().item_spacing = Vec2::splat(3.0);
        ui.spacing_mut().interact_size.y = height;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("ink-swatches")
            .min_scrolled_height(0.0)
            .max_height(3.0 * height + 6.0);
        if added {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_rows(ui, height, self.palette_len().div_ceil(8), |ui, rows| {
            let width = (ui.available_width() - 7.0 * 3.0) / 8.0;
            for row in rows {
                ui.horizontal(|ui| {
                    for i in (row * 8)..((row + 1) * 8).min(self.palette_len()) {
                        // Most recently added swatches stay in reach, even on long projects.
                        let color = if i < self.custom.len() {
                            self.custom[self.custom.len() - 1 - i]
                        } else {
                            self.builtins()[i - self.custom.len()]
                        };
                        self.swatch(ui, vec2(width, height), color, i < self.custom.len());
                    }
                });
            }
        });
        requested
    }

    fn swatch(&mut self, ui: &mut Ui, size: Vec2, color: Rgba, custom: bool) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.secondary_clicked() {
            self.set(1, color);
        } else if response.clicked() {
            self.set(0, color);
        }
        let painter = ui.painter();
        color_picker::show_color_at(painter, preview(color), rect);
        let selected = match (self.slots[0] == color, self.slots[1] == color) {
            (true, true) => "LR",
            (true, false) => "L",
            (false, true) => "R",
            _ => "",
        };
        if !selected.is_empty() {
            let badge = Rect::from_center_size(
                rect.center(),
                vec2(6.0 * selected.len() as f32 + 6.0, 13.0),
            );
            painter.rect_filled(badge, 2, PANEL);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                selected,
                FontId::monospace(10.5),
                if selected == "R" { MINT } else { ACCENT },
            );
        }
        if response.hovered() || response.has_focus() {
            painter.rect_stroke(
                rect.expand(1.0),
                1,
                (1.5, Color32::WHITE),
                StrokeKind::Inside,
            );
        }
        let origin = if custom {
            "Project"
        } else {
            PRESETS[self.preset].0
        };
        let label = format!("{origin} · #{}", encode_hex(color));
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::ColorButton,
                ui.is_enabled(),
                !selected.is_empty(),
                &label,
            )
        });
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text_at_pointer(format!("{label}\nLeft or right click to assign"));
    }
}

fn preview([r, g, b, a]: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

enum Action {
    Swap,
    Add,
}

/// What the palette menu asked the app to do this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaletteAction {
    #[default]
    None,
    Import,
    Export,
}

fn action(ui: &mut Ui, icon: Action, enabled: bool) -> egui::Response {
    let label = match icon {
        Action::Swap => "Swap left and right colors · X",
        Action::Add => "Save this swatch in the project",
    };
    let response = ui.add_enabled(
        enabled,
        egui::Button::new("").min_size(vec2(26.0, ui.spacing().interact_size.y)),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), label));
    let center = response.rect.center();
    let color = if enabled {
        ui.style().interact(&response).text_color()
    } else {
        MUTED.gamma_multiply(0.5)
    };
    let stroke = Stroke::new(1.6, color);
    let line = |a: Vec2, b: Vec2| ui.painter().line_segment([center + a, center + b], stroke);
    match icon {
        Action::Swap => {
            for sign in [-1.0, 1.0] {
                let tip = vec2(6.0, -2.5) * sign;
                line(vec2(-6.0, -2.5) * sign, tip);
                line(tip, tip - vec2(3.0, 3.0) * sign);
            }
        }
        Action::Add => {
            line(vec2(-5.0, 0.0), vec2(5.0, 0.0));
            line(vec2(0.0, -5.0), vec2(0.0, 5.0));
        }
    }
    response.on_hover_text(label)
}

pub(super) fn encode_hex([r, g, b, a]: Rgba) -> String {
    format!("{r:02X}{g:02X}{b:02X}{a:02X}")
}

fn parse_hex(input: &str) -> Option<Rgba> {
    let value = input.trim();
    let value = value.strip_prefix('#').unwrap_or(value);
    if !matches!(value.len(), 6 | 8) || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut rgba = u32::from_str_radix(value, 16).ok()?;
    if value.len() == 6 {
        rgba = rgba << 8 | 255;
    }
    Some(rgba.to_be_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_slots_are_independent() {
        let mut colors = Colors::default();
        assert_eq!(colors.get(0), [232, 112, 76, 255]);
        assert_eq!(colors.get(1), [236, 236, 236, 255]);
        colors.set(1, [12, 34, 56, 78]);
        assert_eq!(colors.get(0), [232, 112, 76, 255]);
        assert_eq!(colors.get(1), [12, 34, 56, 78]);
        assert_eq!(colors.hex[1], "0C22384E");
    }

    #[test]
    fn swap_moves_color_and_hex_state_together() {
        let mut colors = Colors::default();
        colors.set(1, [9, 8, 7, 6]);
        colors.swap();
        assert_eq!(colors.get(0), [9, 8, 7, 6]);
        assert_eq!(colors.get(1), [232, 112, 76, 255]);
        assert_eq!(colors.hex, ["09080706", "E8704CFF"]);
    }

    #[test]
    fn hex_accepts_rgb_and_rgba_and_handles_unicode_safely() {
        assert_eq!(parse_hex("#00fF7a"), Some([0, 255, 122, 255]));
        assert_eq!(parse_hex("01020304"), Some([1, 2, 3, 4]));
        assert_eq!(parse_hex(" "), None);
        assert_eq!(parse_hex("blue"), None);
        assert_eq!(parse_hex("１２３４５６"), None);
        assert_eq!(parse_hex("🙂00FF00"), None);
        assert_eq!(parse_hex("#12"), None);
        assert_eq!(parse_hex("1é234"), None);
        assert_eq!(parse_hex("+FFFFF"), None);
    }

    #[test]
    fn picker_preserves_hidden_rgb_and_low_alpha() {
        for alpha in [0, 1, 2, 17, 127, 255] {
            let color = [123, 62, 203, alpha];
            assert_eq!(Picker::new(color).rgba(), color);
            assert_eq!(parse_hex(&encode_hex(color)), Some(color));
        }
    }

    #[test]
    fn presets_leave_custom_swatches_and_selected_colors_intact() {
        let mut colors = Colors::default();
        let initial = colors.slots;
        colors.custom.push([1, 2, 3, 4]);
        for (index, (_, preset)) in PRESETS.iter().enumerate() {
            colors.preset = index;
            let palette = colors.palette();
            assert_eq!(palette[0], [1, 2, 3, 4]);
            assert_eq!(palette[1..], *preset);
            assert_eq!(colors.slots, initial);
        }
    }

    #[test]
    fn secondary_pick_and_alpha_edit_only_change_the_right_slot() {
        use egui::{Event, Modifiers, PointerButton, Shape};

        let mut colors = Colors::default();
        let left = colors.get(0);
        let ctx = egui::Context::default();
        let draw = |colors: &mut Colors, events| {
            ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| colors.ui(ui));
                },
            )
        };
        let output = draw(&mut colors, vec![]);
        let swatch = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(r) if r.fill == preview(PALETTE[5]) => Some(r.rect.center()),
                _ => None,
            })
            .expect("visible swatch");
        let alpha = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Mesh(m) if m.vertices.len() == 4 && m.calc_bounds().height() == 14.0 => {
                    Some(m.calc_bounds().center())
                }
                _ => None,
            })
            .expect("alpha rail");
        for (pos, button) in [
            (swatch, PointerButton::Secondary),
            (alpha, PointerButton::Primary),
        ] {
            for pressed in [true, false] {
                draw(
                    &mut colors,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        }
        assert_eq!(colors.get(0), left);
        let mut picked = PALETTE[5];
        picked[3] = 128;
        assert_eq!(colors.get(1), picked);
        assert_eq!(colors.hex[1], encode_hex(picked));
    }

    #[test]
    fn color_panel_stays_compact_with_custom_swatches_and_validation() {
        let mut colors = Colors::default();
        colors.hex[0] = "bad input".into();
        colors.custom.extend((0..80).map(|i| [20, 10, i, 25]));
        let ctx = egui::Context::default();
        crate::panels::theme(&ctx);
        for (width, height, max_height) in [(214., 560., 245.), (232., 780., 355.)] {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(820., height))),
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| {
                let rect = ui
                    .allocate_ui(vec2(width, max_height), |ui| {
                        ui.set_width(width);
                        ui.scope(|ui| colors.ui(ui)).response.rect
                    })
                    .inner;
                assert!(
                    rect.width() <= width + 0.5 && rect.height() <= max_height,
                    "{rect:?}"
                );
            });
            let _ = ctx.end_pass();
        }
    }
}
