use super::{ColorAdjust, CustomKind, Dialog, Output};
use crate::PixelForgeApp;
use crate::i18n::tr;
use eframe::egui::{self, Ui};
use pixelforge_formats::{self as formats, ExportConfig};
use std::{fs::File, io::BufReader, path::Path};

impl PixelForgeApp {
    pub fn file_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(tr("menu.file"), |ui| {
            let mut item = |text, shortcut| {
                let clicked = ui
                    .add(egui::Button::new(text).shortcut_text(crate::help::shortcut(shortcut)))
                    .clicked();
                if clicked {
                    ui.close();
                }
                clicked
            };
            if item(tr("menu.new_canvas"), "Ctrl+N") {
                self.new_dialog();
            }
            if item(tr("menu.open_import"), "Ctrl+O") {
                self.open_dialog();
            }
            if item(tr("menu.start_screen"), "") {
                self.dialog = Some(Dialog::Welcome);
            }
            if item(tr("menu.save"), "Ctrl+S") {
                self.save(false);
            }
            if item(tr("menu.save_as"), "Ctrl+Shift+S") {
                self.save(true);
            }
            ui.separator();
            if ui.button(tr("menu.export_png")).clicked() {
                ui.close();
                self.export(Output::Png);
            }
            if ui.button(tr("menu.export_sheet")).clicked() {
                ui.close();
                self.dialog = Some(Dialog::Sheet(self.editor.frame_count().isqrt().max(1)));
            }
            if ui.button(tr("menu.export_gif")).clicked() {
                ui.close();
                self.export(Output::Gif);
            }
            if ui.button(tr("menu.export_apng")).clicked() {
                ui.close();
                self.export(Output::Apng);
            }
            if ui.button(tr("menu.custom_export")).clicked() {
                ui.close();
                let stem = self
                    .files
                    .source
                    .as_deref()
                    .and_then(Path::file_stem)
                    .and_then(|s| s.to_str())
                    .unwrap_or("untitled");
                let config = ExportConfig {
                    naming: format!("{stem}-{{n}}"),
                    ..Default::default()
                };
                self.dialog = Some(Dialog::CustomExport {
                    kind: CustomKind::Png,
                    config,
                });
            }
            if ui.button(tr("menu.adjust_color")).clicked() {
                ui.close();
                self.dialog = Some(Dialog::AdjustColor(ColorAdjust::default()));
            }
            ui.separator();
            if ui.button(tr("menu.reference_image")).clicked() {
                ui.close();
                self.load_reference();
            }
            if self.view.reference.is_some() && ui.button(tr("menu.remove_reference")).clicked() {
                ui.close();
                self.view.reference = None;
                self.status = "Reference image removed".into();
            }
        });
    }

    pub fn new_dialog(&mut self) {
        self.dialog = Some(Dialog::New(self.size.map(|n| n.min(1024))));
    }

    pub fn load_reference(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a reference image")
            .add_filter("PNG", &["png"])
            .pick_file()
        else {
            return;
        };
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Reference")
            .to_owned();
        let loaded = (|| -> formats::Result<pixelforge_engine::Editor> {
            let file = File::open(&path)?;
            formats::import_png(BufReader::new(file))
        })();
        match loaded {
            Ok(editor) => {
                let cel = editor.composite();
                self.view.reference = Some(crate::viewport::Reference {
                    cel,
                    name: name.clone(),
                    opacity: 0.5,
                    visible: true,
                    texture: None,
                });
                self.status = format!("Reference: {name}");
            }
            Err(error) => self.status = format!("Could not load reference: {error}"),
        }
    }
}
