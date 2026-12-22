use crate::theme::{Palette, palette};
use crate::{PixelForgeApp, help::shortcut, i18n::tr};
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Ui};

pub fn theme(ctx: &egui::Context) {
    crate::theme::configure(ctx);
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.5)
            .color(palette(ui).muted)
            .strong()
            .extra_letter_spacing(1.0),
    );
}

mod bars;
mod layers;
mod menus;
mod selection;
mod tools;

impl PixelForgeApp {
    pub fn panels(&mut self, ctx: &egui::Context) {
        let colors = Palette::for_theme(ctx.theme());
        let bar = Frame::NONE
            .fill(colors.panel)
            .inner_margin(Margin::symmetric(10, 8));
        egui::TopBottomPanel::top("menu-bar")
            .frame(
                bar.fill(colors.chrome)
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.menu_bar(ui));
            });
        egui::TopBottomPanel::top("toolbar")
            .frame(bar.inner_margin(Margin::symmetric(12, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| self.workspace_bar(ui));
            });
        egui::TopBottomPanel::bottom("status")
            .frame(
                bar.fill(colors.chrome)
                    .inner_margin(Margin::symmetric(12, 5)),
            )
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
                    ui.colored_label(colors.accent, format!("L  {}", self.tools[0].name()));
                    ui.colored_label(colors.secondary, format!("R  {}", self.tools[1].name()));
                    ui.separator();
                    ui.add_sized(
                        [(ui.available_width() - 96.).max(0.), 20.],
                        egui::Label::new(&self.status).truncate(),
                    )
                    .on_hover_text(&self.status);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.dirty() {
                            ui.colored_label(colors.accent, tr("status.unsaved"))
                                .on_hover_text(shortcut("Save project  ·  Ctrl+S"));
                        } else if self.files.has_path() {
                            ui.colored_label(colors.secondary, tr("status.saved"));
                        } else {
                            ui.colored_label(colors.muted, tr("status.untitled"));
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
