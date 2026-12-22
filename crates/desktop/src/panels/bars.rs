use super::heading;
use crate::{
    PixelForgeApp,
    colors::PaletteAction,
    help::shortcut,
    i18n::tr,
    icons::{Icon, action},
};
use eframe::egui::{self, Align, Frame, Layout, Ui};

impl PixelForgeApp {
    pub(super) fn workspace_bar(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 1100.;
        ui.spacing_mut().item_spacing.x = 4.;
        if action(
            ui,
            Icon::Save,
            tr("menu.save"),
            &shortcut("Save project - Ctrl+S"),
            true,
            false,
        )
        .clicked()
        {
            self.save(false);
        }
        ui.add_space(4.);
        for (icon, key, redo, enabled) in [
            (Icon::Undo, "Ctrl+Z", false, self.editor.can_undo()),
            (Icon::Redo, "Ctrl+Shift+Z", true, self.editor.can_redo()),
        ] {
            let label = tr(if redo { "menu.redo" } else { "menu.undo" });
            if action(
                ui,
                icon,
                "",
                &format!("{label} - {}", shortcut(key)),
                enabled,
                false,
            )
            .clicked()
            {
                self.history(redo);
            }
        }
        ui.separator();
        if action(
            ui,
            Icon::Grid,
            if wide { tr("label.grid") } else { "" },
            &format!("{} - G", tr("view.pixel_grid")),
            true,
            self.view.grid,
        )
        .clicked()
        {
            self.view.grid = !self.view.grid;
        }
        if action(
            ui,
            Icon::Tile,
            if wide { tr("view.tile") } else { "" },
            &format!("{} - T", tr("view.tile")),
            true,
            self.view.tile,
        )
        .clicked()
        {
            self.view.tile = !self.view.tile;
        }
        ui.separator();
        for (i, icon, label) in [
            (0, Icon::MirrorX, tr("view.mirror_x")),
            (1, Icon::MirrorY, tr("view.mirror_y")),
        ] {
            if action(
                ui,
                icon,
                if wide { label } else { "" },
                label,
                true,
                self.mirror[i],
            )
            .clicked()
            {
                self.mirror[i] = !self.mirror[i];
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            #[cfg(feature = "builtin-ai")]
            self.assistant_button(ui);
            #[cfg(not(feature = "builtin-ai"))]
            action(
                ui,
                Icon::Spark,
                "AI",
                "Built-in AI is coming soon. Use MCP to connect an external assistant.",
                false,
                false,
            );
            if self.sharing.button(ui) {
                #[cfg(feature = "builtin-ai")]
                {
                    self.assistant.open = false;
                }
                self.hide_panels = false;
            }
            ui.separator();
            if action(
                ui,
                Icon::Fit,
                tr("label.fit"),
                &format!("{} - Home", tr("menu.fit_canvas")),
                true,
                false,
            )
            .clicked()
            {
                self.view.fit = true;
            }
            if action(
                ui,
                Icon::ZoomIn,
                "",
                "Zoom in - +",
                self.view.zoom < pixelforge_renderer::MAX_ZOOM,
                false,
            )
            .clicked()
            {
                self.view.step(1);
            }
            ui.monospace(format!("{:2}x", self.view.zoom));
            if action(
                ui,
                Icon::ZoomOut,
                "",
                "Zoom out - -",
                self.view.zoom > 1,
                false,
            )
            .clicked()
            {
                self.view.step(-1);
            }
        });
    }

    pub(super) fn inspector_panel(&mut self, ctx: &egui::Context, bar: Frame) {
        if self.sharing.open {
            return self.mcp_panel(ctx, bar);
        }
        #[cfg(feature = "builtin-ai")]
        if self.assistant.open {
            return self.assistant_panel(ctx, bar);
        }
        egui::SidePanel::right("inspector")
            .resizable(false)
            .exact_width(252.)
            .frame(bar)
            .show(ctx, |ui| {
                if ui.available_height() < 620. {
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.spacing_mut().button_padding.y = 2.;
                    ui.spacing_mut().interact_size.y = 21.;
                }
                if self.show_colors {
                    heading(ui, tr("panel.colors"));
                    match self.colors.ui(ui) {
                        PaletteAction::None => {}
                        PaletteAction::Import => self.import_palette(),
                        PaletteAction::Export => self.export_palette(),
                    }
                }
                if self.show_colors && self.show_layers {
                    ui.separator();
                }
                if self.show_layers {
                    self.layers_panel(ui);
                }
            });
    }
}
