use crate::{
    PixelForgeApp,
    files::{ColorAdjust, Dialog, EffectChoice},
    help::shortcut,
    i18n::tr,
    icons::{Icon, action},
    theme::palette,
};
use eframe::egui::{self, Align, Button, Layout, RichText, Ui};

impl PixelForgeApp {
    pub(super) fn menu_bar(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            self.file_menu(ui);
            self.edit_menu(ui);
            self.image_menu(ui);
            self.view_menu(ui);
            self.help_menu(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dark = ui.visuals().dark_mode;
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
                    self.set_appearance(
                        ui.ctx(),
                        if dark {
                            crate::theme::Mode::Light
                        } else {
                            crate::theme::Mode::Dark
                        },
                    );
                }
                let name = self.files.document_name();
                ui.add_sized(
                    [ui.available_width().min(280.), 23.],
                    egui::Label::new(RichText::new(&name).color(palette(ui).muted)).truncate(),
                )
                .on_hover_text(name);
            });
        });
    }

    fn edit_menu(&mut self, ui: &mut Ui) {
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
                    has_selection,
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
        });
    }

    fn image_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr("menu.image"), |ui| {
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
            ui.separator();
            if ui.button(tr("menu.adjust_color")).clicked() {
                ui.close();
                self.dialog = Some(Dialog::AdjustColor(ColorAdjust::default()));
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
        });
    }

    fn view_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr("menu.view"), |ui| {
            if ui
                .add(Button::new(tr("menu.fit_canvas")).shortcut_text("Home"))
                .clicked()
            {
                self.view.fit = true;
                ui.close();
            }
            ui.checkbox(&mut self.view.grid, tr("view.pixel_grid"));
            ui.checkbox(&mut self.view.tile, tr("view.tile"));
            ui.separator();
            ui.checkbox(&mut self.mirror[0], tr("view.mirror_x"));
            ui.checkbox(&mut self.mirror[1], tr("view.mirror_y"));
            ui.menu_button(tr("view.guides"), |ui| {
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
                ui.separator();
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
            });
            ui.menu_button(tr("view.reference"), |ui| {
                if ui.button(tr("menu.reference_image")).clicked() {
                    ui.close();
                    self.load_reference();
                }
                if ui
                    .add_enabled(
                        self.view.reference.is_some(),
                        Button::new(tr("menu.remove_reference")),
                    )
                    .clicked()
                {
                    ui.close();
                    self.view.reference = None;
                    self.status = "Reference image removed".into();
                }
            });
            ui.separator();
            ui.menu_button(tr("view.panels"), |ui| {
                ui.checkbox(&mut self.show_tools, tr("view.tools"));
                ui.checkbox(&mut self.show_colors, tr("view.colors"));
                ui.checkbox(&mut self.show_layers, tr("view.layers"));
                ui.checkbox(&mut self.show_frames, tr("view.frames_timeline"));
            });
            if ui
                .add(
                    Button::new(tr(if self.hide_panels {
                        "view.show_panels"
                    } else {
                        "view.hide_panels"
                    }))
                    .shortcut_text("F4"),
                )
                .clicked()
            {
                self.hide_panels = !self.hide_panels;
                ui.close();
            }
            ui.separator();
            ui.menu_button(tr("theme.appearance"), |ui| {
                let mut mode = self.appearance.mode;
                for option in crate::theme::Mode::ALL {
                    if ui.radio_value(&mut mode, option, option.label()).clicked() {
                        self.set_appearance(ui.ctx(), option);
                        ui.close();
                    }
                }
            });
            self.language_menu(ui);
        });
    }

    fn language_menu(&mut self, ui: &mut Ui) {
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
