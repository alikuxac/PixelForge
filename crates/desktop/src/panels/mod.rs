use crate::{PixelForgeApp, help::shortcut, i18n::tr};
use eframe::egui::{
    self, Align, Color32, FontId, Frame, Layout, Margin, RichText, Stroke, Ui, vec2,
};

pub(super) const ACCENT: Color32 = Color32::from_rgb(255, 189, 104);
pub(super) const MINT: Color32 = Color32::from_rgb(98, 220, 194);
pub(super) const PANEL: Color32 = Color32::from_rgb(32, 38, 51);
pub(super) const MUTED: Color32 = Color32::from_rgb(168, 181, 205);
pub(super) const EDGE: Color32 = Color32::from_rgb(63, 74, 95);

pub fn theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(19, 24, 35);
    visuals.selection.bg_fill = Color32::from_rgb(83, 62, 43);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
    visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(211, 216, 228);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(48, 57, 75);
    visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(223, 228, 238);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(67, 80, 103);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(85, 70, 55);
    visuals.widgets.active.bg_stroke = Stroke::new(1., ACCENT);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1., MUTED);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(55, 66, 84);
    visuals.widgets.inactive.corner_radius = 4.into();
    visuals.widgets.hovered.expansion = 0.;
    visuals.widgets.active.expansion = 0.;
    visuals.hyperlink_color = MINT;
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.5));
        s.spacing.item_spacing = vec2(5.0, 5.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.button_padding = vec2(7.0, 4.0);
        s.spacing.interact_size.y = 23.0;
    });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.5)
            .color(MUTED)
            .strong()
            .extra_letter_spacing(1.3),
    );
}

const CHROME: Color32 = Color32::from_rgb(25, 30, 42);

mod bars;
mod layers;
mod selection;
mod tools;

impl PixelForgeApp {
    pub fn panels(&mut self, ctx: &egui::Context) {
        let bar = Frame::NONE
            .fill(PANEL)
            .inner_margin(Margin::symmetric(10, 8));
        egui::TopBottomPanel::top("toolbar")
            .frame(bar.fill(CHROME).inner_margin(Margin::symmetric(10, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.menu_bar(ui));
            });
        egui::TopBottomPanel::bottom("status")
            .frame(bar.fill(CHROME).inner_margin(Margin::symmetric(12, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{} × {} px", self.size[0], self.size[1]));
                    ui.separator();
                    ui.monospace(
                        self.view
                            .hover
                            .map(|p| format!("{:3}, {:3}", p.x, p.y))
                            .unwrap_or_else(|| "  —,   —".into()),
                    );
                    ui.separator();
                    ui.colored_label(ACCENT, format!("L  {}", self.tools[0].name()));
                    ui.colored_label(MINT, format!("R  {}", self.tools[1].name()));
                    ui.separator();
                    ui.add_sized(
                        [(ui.available_width() - 96.).max(0.), 20.],
                        egui::Label::new(&self.status).truncate(),
                    )
                    .on_hover_text(&self.status);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.dirty() {
                            ui.colored_label(ACCENT, tr("status.unsaved"))
                                .on_hover_text(shortcut("Save project  ·  Ctrl+S"));
                        } else if self.files.has_path() {
                            ui.colored_label(MINT, tr("status.saved"));
                        } else {
                            ui.colored_label(MUTED, tr("status.untitled"));
                        }
                    });
                });
            });
        if !self.hide_panels {
            if self.show_tools {
                egui::SidePanel::left("tools")
                    .resizable(false)
                    .exact_width(174.)
                    .frame(bar)
                    .show(ctx, |ui| {
                        let compact = ui.available_height() < 630.;
                        if compact {
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.spacing_mut().interact_size.y = 20.;
                            ui.spacing_mut().button_padding.y = 2.;
                        }
                        let tools_height = (ui.available_height() - 208.).max(120.);
                        egui::ScrollArea::vertical()
                            .id_salt("tool-list")
                            .max_height(tools_height)
                            .show(ui, |ui| self.tool_panel(ui, compact));
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .id_salt("selection-list")
                            .show(ui, |ui| self.selection_panel(ui));
                    });
            }
            if self.inspector_visible() {
                self.inspector_panel(ctx, bar);
            }
            if self.show_frames {
                self.timeline_panel(ctx);
            }
        }
        egui::TopBottomPanel::top("canvas-tools")
            .frame(bar.inner_margin(Margin::symmetric(10, 5)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.canvas_bar(ui));
            });
    }
    fn inspector_visible(&self) -> bool {
        if self.sharing.open {
            return true;
        }
        #[cfg(feature = "builtin-ai")]
        if self.assistant.open {
            return true;
        }
        self.show_colors || self.show_layers
    }
}
