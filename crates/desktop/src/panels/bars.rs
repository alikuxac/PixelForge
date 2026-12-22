use super::heading;
use crate::theme::palette;
use crate::{
    PixelForgeApp,
    colors::PaletteAction,
    files::{Dialog, EffectChoice},
    help::shortcut,
    i18n::tr,
    icons::{Icon, action},
};
use eframe::egui::{self, Align, Button, Frame, Layout, RichText, Ui};

impl PixelForgeApp {
    pub(super) fn menu_bar(&mut self, ui: &mut Ui) {
        ui.scope(|ui| {
            ui.set_max_width(240.);
            egui::MenuBar::new().ui(ui, |ui| {
                self.file_menu(ui);
                ui.menu_button(tr("menu.edit"), |ui| {
                    for (name, key, redo, enabled) in [
                        (tr("menu.undo"), "Ctrl+Z", false, self.editor.can_undo()),
                        (
                            tr("menu.redo"),
                            "Ctrl+Shift+Z",
                            true,
                            self.editor.can_redo(),
                        ),
                    ] {
                        if ui
                            .add_enabled(enabled, Button::new(name).shortcut_text(shortcut(key)))
                            .clicked()
                        {
                            self.history(redo);
                            ui.close();
                        }
                    }
                    ui.separator();
                    let has_selection = self.editor.selection().is_some();
                    for (name, key, action) in [
                        (tr("menu.cut"), "Ctrl+X", 0),
                        (tr("menu.copy"), "Ctrl+C", 1),
                        (tr("menu.paste"), "Ctrl+V", 2),
                    ] {
                        let enabled = match action {
                            0 | 1 => has_selection,
                            _ => self.clipboard.is_some(),
                        };
                        if ui
                            .add_enabled(enabled, Button::new(name).shortcut_text(shortcut(key)))
                            .clicked()
                        {
                            match action {
                                0 => self.cut(),
                                1 => self.copy(),
                                _ => self.paste(),
                            }
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui
                        .add(Button::new(tr("menu.select_all")).shortcut_text(shortcut("Ctrl+A")))
                        .clicked()
                    {
                        self.select_all();
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.editor.selection().is_some(),
                            Button::new(tr("menu.deselect")).shortcut_text(shortcut("Ctrl+D")),
                        )
                        .clicked()
                    {
                        self.select(None);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("menu.outline")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::Outline([0.0, 0.0, 0.0, 1.0]));
                    }
                    if ui.button(tr("menu.replace_color")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::ReplaceColor {
                            from: [0.0, 0.0, 0.0, 1.0],
                            to: [1.0, 1.0, 1.0, 1.0],
                        });
                    }
                    ui.separator();
                    if ui.button(tr("menu.effects")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::Effects(EffectChoice::default()));
                    }
                    ui.separator();
                    if ui.button(tr("menu.resize_canvas")).clicked() {
                        ui.close();
                        let [width, height] = self.size;
                        self.dialog = Some(Dialog::ResizeCanvas {
                            width,
                            height,
                            anchor: 1,
                        });
                    }
                    if ui.button(tr("menu.scale_canvas")).clicked() {
                        ui.close();
                        self.dialog = Some(Dialog::ScaleCanvas { factor: 2 });
                    }
                });
                ui.menu_button(tr("menu.view"), |ui| {
                    ui.menu_button(tr("theme.appearance"), |ui| {
                        let mut mode = self.appearance.mode;
                        for option in crate::theme::Mode::ALL {
                            if ui.radio_value(&mut mode, option, option.label()).clicked() {
                                self.set_appearance(ui.ctx(), option);
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui
                        .add(egui::Button::new(tr("menu.fit_canvas")).shortcut_text("Home"))
                        .clicked()
                    {
                        self.view.fit = true;
                        ui.close();
                    }
                    ui.checkbox(&mut self.view.grid, tr("view.pixel_grid"));
                    ui.checkbox(&mut self.view.tile, tr("view.tile"));
                    ui.checkbox(&mut self.mirror[0], tr("view.mirror_x"));
                    ui.checkbox(&mut self.mirror[1], tr("view.mirror_y"));
                    ui.separator();
                    if ui.button(tr("view.add_guide_x")).clicked() {
                        let x = self.size[0] as i32 / 2;
                        if !self.view.guides_x.contains(&x) {
                            self.view.guides_x.push(x);
                        }
                        ui.close();
                    }
                    if ui.button(tr("view.add_guide_y")).clicked() {
                        let y = self.size[1] as i32 / 2;
                        if !self.view.guides_y.contains(&y) {
                            self.view.guides_y.push(y);
                        }
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.view.guides_x.is_empty() || !self.view.guides_y.is_empty(),
                            Button::new(tr("view.clear_guides")),
                        )
                        .clicked()
                    {
                        self.view.guides_x.clear();
                        self.view.guides_y.clear();
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_tools, tr("view.tools"));
                    ui.checkbox(&mut self.show_colors, tr("view.colors"));
                    ui.checkbox(&mut self.show_layers, tr("view.layers"));
                    ui.checkbox(&mut self.show_frames, tr("view.frames_timeline"));
                    ui.separator();
                    if ui
                        .add(
                            egui::Button::new(if self.hide_panels {
                                tr("view.show_panels")
                            } else {
                                tr("view.hide_panels")
                            })
                            .shortcut_text("F4"),
                        )
                        .clicked()
                    {
                        self.hide_panels = !self.hide_panels;
                        ui.close();
                    }
                });
                self.help_menu(ui);
                self.language_menu(ui);
            });
        });
        ui.separator();
        if action(
            ui,
            Icon::Save,
            "Save",
            &shortcut("Save project  ·  Ctrl+S"),
            true,
            false,
        )
        .clicked()
        {
            self.save(false);
        }
        if action(
            ui,
            Icon::Undo,
            "Undo",
            &shortcut("Undo  ·  Ctrl+Z"),
            self.editor.can_undo(),
            false,
        )
        .clicked()
        {
            self.history(false);
        }
        if action(
            ui,
            Icon::Redo,
            "Redo",
            &shortcut("Redo  ·  Ctrl+Shift+Z"),
            self.editor.can_redo(),
            false,
        )
        .clicked()
        {
            self.history(true);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dark = ui.visuals().dark_mode;
            let next_mode = if dark {
                crate::theme::Mode::Light
            } else {
                crate::theme::Mode::Dark
            };
            if action(
                ui,
                if dark { Icon::Sun } else { Icon::Moon },
                "",
                tr(if dark {
                    "theme.switch_light"
                } else {
                    "theme.switch_dark"
                }),
                true,
                false,
            )
            .clicked()
            {
                self.set_appearance(ui.ctx(), next_mode);
            }
            ui.separator();
            #[cfg(feature = "builtin-ai")]
            self.assistant_button(ui);
            #[cfg(not(feature = "builtin-ai"))]
            action(
                ui,
                Icon::Spark,
                "AI · Coming soon",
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
            if ui.available_width() > 110. {
                ui.separator();
                let name = self.files.document_name();
                ui.add_sized(
                    [ui.available_width().min(280.), 24.],
                    egui::Label::new(RichText::new(&name).color(palette(ui).muted)).truncate(),
                )
                .on_hover_text(name);
            }
        });
    }

    pub(super) fn canvas_bar(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() > 500.;
        ui.spacing_mut().item_spacing.x = 4.;
        if action(
            ui,
            Icon::Grid,
            if wide { tr("label.grid") } else { "" },
            "Toggle pixel grid  ·  G",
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
            "Tile the canvas and wrap strokes across edges  ·  T",
            true,
            self.view.tile,
        )
        .clicked()
        {
            self.view.tile = !self.view.tile;
        }
        for (i, icon, label, tip) in [
            (
                0,
                Icon::MirrorX,
                tr("view.mirror_x"),
                "Reflect left and right",
            ),
            (
                1,
                Icon::MirrorY,
                tr("view.mirror_y"),
                "Reflect top and bottom",
            ),
        ] {
            if action(
                ui,
                icon,
                if wide { label } else { "" },
                tip,
                true,
                self.mirror[i],
            )
            .clicked()
            {
                self.mirror[i] = !self.mirror[i];
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action(
                ui,
                Icon::Fit,
                tr("label.fit"),
                "Center and fit  ·  Home",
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
                "Zoom in  ·  +",
                self.view.zoom < pixelforge_renderer::MAX_ZOOM,
                false,
            )
            .clicked()
            {
                self.view.step(1);
            }
            ui.monospace(format!("{:2}×", self.view.zoom));
            if action(
                ui,
                Icon::ZoomOut,
                "",
                "Zoom out  ·  −",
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
    pub(super) fn language_menu(&mut self, ui: &mut Ui) {
        let current = crate::i18n::language();
        ui.menu_button(tr("menu.language"), |ui| {
            for language in crate::i18n::Language::ALL {
                if ui
                    .selectable_label(language == current, language.name())
                    .clicked()
                {
                    crate::i18n::set_language(language);
                    crate::fonts::apply(ui.ctx(), language);
                    self.translator = crate::i18n::Translator::new(language);
                    ui.close();
                }
            }
        });
    }
}
