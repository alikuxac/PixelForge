use super::{CustomKind, Dialog, Output, Replace, extension};
use crate::{Document, PixelForgeApp};
use eframe::egui::{self, ViewportCommand};
use pixelforge_formats::{self as formats, Result};
use std::{fs::File, io::BufReader, path::Path};

impl PixelForgeApp {
    pub fn open_path(&mut self, path: &Path) -> Result<()> {
        if let Some(draft) = self.claim_recovery(path)? {
            return self.restore(draft);
        }
        self.open_document(path, false)
    }

    pub(crate) fn open_document(&mut self, path: &Path, recovered: bool) -> Result<()> {
        let reader = BufReader::new(File::open(path)?);
        let ext = extension(path);
        let (editor, palette, warnings) = match ext.as_str() {
            "pxf" => {
                let project = formats::load_pxf(reader)?;
                (project.editor, project.palette, vec![])
            }
            "pxo" => {
                let import = formats::import_pxo(reader)?;
                (import.editor, vec![], import.warnings)
            }
            "png" => (formats::import_png(reader)?, vec![], vec![]),
            _ => return Err(std::io::Error::other("Choose a .pxf, .pxo or .png file").into()),
        };
        if editor
            .canvas_size()
            .iter()
            .any(|&side| side as usize > self.texture_limit)
        {
            return Err(std::io::Error::other(format!(
                "Canvas exceeds the graphics device limit of {} pixels per side",
                self.texture_limit
            ))
            .into());
        }
        let mut next = Document::from_editor(editor);
        next.colors = self.colors.opened_document(palette);
        next.files.source = (!recovered).then(|| path.to_owned());
        next.files.saved = (!recovered && ext == "pxf").then(|| next.save_point());
        next.status = if recovered {
            "Recovered artwork \u{00b7} Save as a new .pxf project".into()
        } else if ext == "pxf" {
            format!("Opened {}", path.display())
        } else {
            "Imported artwork \u{00b7} Save as a new .pxf project".into()
        };
        let notes = (!warnings.is_empty()).then(|| warnings.join("\n"));
        if !recovered && matches!(ext.as_str(), "pxf" | "pxo") {
            self.recent.record(path);
        }
        self.install(next);
        if let Some(notes) = notes {
            self.dialog = Some(Dialog::Notice("Import notes".into(), notes));
        }
        Ok(())
    }

    pub fn write_path(&mut self, output: Output, path: &Path) -> Result<()> {
        self.commit_duration();
        let (name, ext) = output.clone().format();
        if extension(path) != ext {
            return Err(
                std::io::Error::other(format!("Use the .{ext} extension for {name}")).into(),
            );
        }
        if self.is_recovery_path(path) {
            return Err(
                std::io::Error::other("Choose a location outside the recovery folder").into(),
            );
        }
        formats::write_atomic(path, |file| match output {
            Output::Project => formats::save_pxf(&self.editor, &self.colors.custom, file),
            Output::Png => formats::export_png(&self.editor, file),
            Output::Sheet(columns) => formats::export_sheet(&self.editor, columns, file),
            Output::Gif => formats::export_gif(&self.editor, file),
            Output::Apng => formats::export_apng(&self.editor, file),
            Output::Custom { kind, ref config } => match kind {
                CustomKind::Png => {
                    let frame = self.editor.active_frame();
                    formats::export_png_custom(&self.editor, config, frame, file)
                }
                CustomKind::Gif => formats::export_gif_custom(&self.editor, config, file),
                CustomKind::Sheet(columns) => {
                    formats::export_sheet_custom(&self.editor, config, columns, file)
                }
            },
        })?;
        if matches!(output, Output::Project) {
            self.files.source = Some(path.to_owned());
            self.files.saved = Some(self.save_point());
            self.clear_recovery();
            self.recent.record(path);
        }
        self.status = format!("Wrote {}", path.display());
        Ok(())
    }

    pub fn save(&mut self, save_as: bool) -> bool {
        if !save_as && let Some(path) = self.files.source.clone().filter(|p| extension(p) == "pxf")
        {
            return self.write_or_report(Output::Project, &path);
        }
        self.export(Output::Project)
    }

    fn write_or_report(&mut self, output: Output, path: &Path) -> bool {
        if let Err(err) = self.write_path(output, path) {
            self.dialog = Some(Dialog::Notice(
                "Could not write file".into(),
                format!("{}\n{err:#}", path.display()),
            ));
            return false;
        }
        true
    }

    pub fn export(&mut self, output: Output) -> bool {
        self.timeline.stop();
        let (name, ext) = output.clone().format();
        let stem = self
            .files
            .source
            .as_deref()
            .and_then(Path::file_stem)
            .and_then(|s| s.to_str())
            .unwrap_or("untitled");
        let suffix = match output {
            Output::Sheet(_) => "-sheet".into(),
            Output::Png => format!("-{}", self.editor.active_frame() + 1),
            Output::Custom { kind, .. } => match kind {
                CustomKind::Sheet(_) => "-sheet".into(),
                CustomKind::Png => format!("-{}", self.editor.active_frame() + 1),
                CustomKind::Gif => String::new(),
            },
            _ => String::new(),
        };
        let path = rfd::FileDialog::new()
            .set_title(name)
            .add_filter(name, &[ext])
            .set_file_name(format!("{stem}{suffix}.{ext}"))
            .save_file();
        path.is_some_and(|p| self.write_or_report(output, &p))
    }

    pub fn file_events(&mut self, ctx: &egui::Context) {
        self.texture_limit = ctx.input(|i| i.max_texture_side);
        if !self.files.closing && ctx.input(|i| i.viewport().close_requested()) {
            if matches!(self.dialog, Some(Dialog::CloseWarning(_))) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                return;
            }
            self.commit_duration();
            if self.any_dirty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.request(Replace::CloseWindow);
            }
        } else if self.dialog.is_none()
            && let Some(path) = ctx.input(|i| i.raw.dropped_files.first()?.path.clone())
        {
            self.request(Replace::Open(path));
        }
    }
}
