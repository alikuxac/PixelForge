use super::{ColorAdjust, extension};
use crate::PixelForgeApp;
use pixelforge_formats as formats;

impl PixelForgeApp {
    pub(crate) fn import_palette(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import palette")
            .add_filter("Palette", &["gpl", "hex", "pal"])
            .pick_file()
        else {
            return;
        };
        let extension = extension(&path);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                self.status = format!("Could not read palette: {error}");
                return;
            }
        };
        match formats::import_palette(&text, &extension) {
            Ok(colors) => {
                let count = colors.len();
                self.colors.custom = colors;
                self.status = format!("Imported {count} palette colors");
            }
            Err(error) => self.status = format!("Palette import failed: {error}"),
        }
    }

    pub(crate) fn export_palette(&mut self) {
        if self.colors.custom.is_empty() {
            self.status = "No project swatches to export".into();
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export palette")
            .add_filter("GIMP palette", &["gpl"])
            .add_filter("Lospec hex", &["hex"])
            .add_filter("JASC palette", &["pal"])
            .set_file_name("palette.gpl")
            .save_file()
        else {
            return;
        };
        let extension = extension(&path);
        let colors = self.colors.custom.clone();
        match formats::export_palette(&colors, &extension) {
            Ok(text) => match std::fs::write(&path, text) {
                Ok(()) => self.status = format!("Exported {} palette colors", colors.len()),
                Err(error) => self.status = format!("Palette export failed: {error}"),
            },
            Err(error) => self.status = format!("Palette export failed: {error}"),
        }
    }

    pub(crate) fn apply_color_adjust(&mut self, adjust: ColorAdjust) {
        let mut edits = Vec::new();
        if adjust.hue_degrees != 0 || adjust.saturation_multiplier != 1.0 {
            edits.push(pixelforge_engine::Edit::AdjustColor {
                hue_degrees: adjust.hue_degrees,
                saturation_multiplier: adjust.saturation_multiplier,
            });
        }
        if adjust.brightness != 0 || adjust.contrast != 0 {
            edits.push(pixelforge_engine::Edit::AdjustBrightnessContrast {
                brightness: adjust.brightness,
                contrast: adjust.contrast,
            });
        }
        if adjust.red != 0 || adjust.green != 0 || adjust.blue != 0 {
            edits.push(pixelforge_engine::Edit::AdjustColorBalance {
                red: adjust.red,
                green: adjust.green,
                blue: adjust.blue,
            });
        }
        if edits.is_empty() {
            self.status = "No changes".into();
            return;
        }
        match self.editor.prepare_batch(&edits) {
            Ok(batch) => {
                let _ = self.apply_proposal(batch, "color");
            }
            Err(error) => self.status = error.to_string(),
        }
    }
}
