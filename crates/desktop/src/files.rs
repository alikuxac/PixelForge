use crate::panels::ACCENT;
use crate::{Document, PixelForgeApp, recovery::Draft, timeline::TagForm};
use eframe::egui::{self, Ui, ViewportCommand};
use pixelforge_formats::{self as formats, Result};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
};

pub struct Files {
    source: Option<PathBuf>,
    saved: Option<(u64, usize)>,
    closing: bool,
    title: String,
    #[expect(dead_code)]
    label: String,
}
impl Default for Files {
    fn default() -> Self {
        Self {
            source: None,
            saved: Some((0, 0)),
            closing: false,
            title: String::new(),
            label: String::new(),
        }
    }
}

impl Files {
    pub fn document_name(&self) -> String {
        self.source
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(
                || "Untitled".into(),
                |name| name.to_string_lossy().into_owned(),
            )
    }

    pub fn has_path(&self) -> bool {
        self.source.is_some()
    }

    pub fn closing(&self) -> bool {
        self.closing
    }

    pub fn saved(&self) -> Option<(u64, usize)> {
        self.saved
    }
}

#[derive(Clone, Copy)]
pub enum Output {
    Project,
    Png,
    Sheet(usize),
    Gif,
}

impl Output {
    fn format(self) -> (&'static str, &'static str) {
        match self {
            Self::Project => ("PixelForge project", "pxf"),
            Self::Png => ("Frame PNG", "png"),
            Self::Sheet(_) => ("Sprite sheet", "png"),
            Self::Gif => ("Animated GIF", "gif"),
        }
    }
}

pub enum Replace {
    New([u32; 2]),
    Open(PathBuf),
    OpenDialog,
    #[expect(dead_code)]
    CloseTab(usize),
    CloseWindow,
    Update,
}

pub enum Dialog {
    About,
    Shortcuts,
    Updates,
    Recover(Draft),
    CloseWarning(String),
    New([u32; 2]),
    Confirm(Replace),
    Notice(String, String),
    Sheet(usize),
    Tags(TagForm),
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

impl PixelForgeApp {
    pub(super) fn any_dirty(&self) -> bool {
        self.documents.iter().any(Document::dirty)
    }

    pub fn file_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("File", |ui| {
            let mut item = |text, shortcut| {
                let clicked = ui
                    .add(egui::Button::new(text).shortcut_text(crate::help::shortcut(shortcut)))
                    .clicked();
                if clicked {
                    ui.close();
                }
                clicked
            };
            if item("New canvas\u{2026}", "Ctrl+N") {
                self.new_dialog();
            }
            if item("Open / Import\u{2026}", "Ctrl+O") {
                self.open_dialog();
            }
            if item("Save", "Ctrl+S") {
                self.save(false);
            }
            if item("Save as\u{2026}", "Ctrl+Shift+S") {
                self.save(true);
            }
            ui.separator();
            if ui.button("Export frame as PNG\u{2026}").clicked() {
                ui.close();
                self.export(Output::Png);
            }
            if ui.button("Export sprite sheet\u{2026}").clicked() {
                ui.close();
                self.dialog = Some(Dialog::Sheet(self.editor.frame_count().isqrt().max(1)));
            }
            if ui.button("Export animated GIF\u{2026}").clicked() {
                ui.close();
                self.export(Output::Gif);
            }
        });
    }

    pub fn new_dialog(&mut self) {
        self.dialog = Some(Dialog::New(self.size.map(|n| n.min(1024))));
    }

    pub fn open_dialog(&mut self) {
        self.timeline.stop();
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open project or import artwork")
            .add_filter("PixelForge, Pixelorama or PNG", &["pxf", "pxo", "png"])
            .pick_file()
        {
            self.request(Replace::Open(path));
        }
    }

    pub fn request(&mut self, action: Replace) {
        self.commit_duration();
        self.timeline.cel_opacity = None;
        self.gesture = None;
        self.opacity = None;
        self.timeline.stop();
        let confirm = match action {
            Replace::CloseTab(index) => {
                if self.documents.get(index).is_some_and(Document::dirty) {
                    self.activate_tab(index);
                    true
                } else {
                    false
                }
            }
            Replace::CloseWindow | Replace::Update => self.any_dirty(),
            Replace::New(_) | Replace::Open(_) => self.dirty(),
            Replace::OpenDialog => false,
        };
        if confirm {
            self.dialog = Some(Dialog::Confirm(action));
        } else {
            self.perform(action);
        }
    }

    #[allow(dead_code)]
    pub fn replace(&mut self, action: Replace) {
        self.request(action);
    }

    fn perform(&mut self, action: Replace) {
        match action {
            Replace::New(size) => {
                let mut next = Document::new(size);
                next.colors = self.colors.fresh_document();
                self.install(next);
            }
            Replace::Open(path) => {
                if let Err(err) = self.open_path(&path) {
                    self.dialog = Some(Dialog::Notice(
                        "Could not open file".into(),
                        format!("{}\n{err:#}", path.display()),
                    ));
                }
            }
            Replace::OpenDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open project or import artwork")
                    .add_filter("PixelForge, Pixelorama or PNG", &["pxf", "pxo", "png"])
                    .pick_file()
                {
                    self.perform(Replace::Open(path));
                }
            }
            Replace::CloseTab(index) => {
                if index >= self.documents.len() {
                    return;
                }
                self.clear_recovery();
                let closing_active = index == self.active;
                self.documents.remove(index);
                if self.documents.is_empty() {
                    if let Some(message) = self.take_cleanup_warning() {
                        self.dialog = Some(Dialog::CloseWarning(message));
                    } else {
                        self.files.closing = true;
                    }
                    return;
                }
                if index < self.active {
                    self.active -= 1;
                } else if closing_active {
                    self.active = self.active.min(self.documents.len() - 1);
                }
                self.dialog = None;
            }
            Replace::CloseWindow => {
                self.clear_recovery();
                if let Some(message) = self.take_cleanup_warning() {
                    self.dialog = Some(Dialog::CloseWarning(message));
                } else {
                    self.files.closing = true;
                }
            }
            Replace::Update => {
                self.clear_recovery();
                let result = if let Some(message) = self.take_cleanup_warning() {
                    Err(message)
                } else {
                    self.updates.launch_update()
                };
                match result {
                    Ok(()) => self.files.closing = true,
                    Err(message) => {
                        self.dialog =
                            Some(Dialog::Notice("Could not start the update".into(), message))
                    }
                }
            }
        }
    }

    pub(super) fn install(&mut self, next: Document) {
        self.clear_recovery();
        self.sharing.close_session();
        #[cfg(feature = "builtin-ai")]
        {
            self.assistant = self.assistant.next_document();
        }
        self.documents.push(next);
        self.active = self.documents.len() - 1;
        self.dialog = None;
    }

    /// Switch tabs without changing either editor. Transient gestures are
    /// committed before the old canvas is hidden.
    pub(super) fn activate_tab(&mut self, index: usize) {
        if index >= self.documents.len() || index == self.active {
            return;
        }
        self.commit_duration();
        self.timeline.stop();
        self.timeline.cel_opacity = None;
        self.gesture = None;
        self.opacity = None;
        self.clear_recovery();
        self.active = index;
        self.dialog = None;
    }

    pub fn open_path(&mut self, path: &Path) -> Result<()> {
        if let Some(draft) = self.claim_recovery(path)? {
            return self.restore(draft);
        }
        self.open_document(path, false)
    }

    // Fully decode and validate before replacing any part of the live editor.
    pub(super) fn open_document(&mut self, path: &Path, recovered: bool) -> Result<()> {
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
        self.install(next);
        if let Some(notes) = notes {
            self.dialog = Some(Dialog::Notice("Import notes".into(), notes));
        }
        Ok(())
    }

    pub fn write_path(&mut self, output: Output, path: &Path) -> Result<()> {
        self.commit_duration();
        let (name, ext) = output.format();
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
        })?;
        if matches!(output, Output::Project) {
            self.files.source = Some(path.to_owned());
            self.files.saved = Some(self.save_point());
            self.clear_recovery();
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
        let (name, ext) = output.format();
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

    pub fn show_dialog(&mut self, ctx: &egui::Context) {
        let name = self
            .files
            .source
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        let title = format!(
            "{}{name} \u{2014} {}",
            if self.dirty() { "*" } else { "" },
            crate::help::app_name()
        );
        if self.files.title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.files.title = title;
        }
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        self.timeline.stop();
        let mut proceed = false;
        let mut save = false;
        let mut discard_draft = None;
        let response =
            egui::Modal::new(egui::Id::new(std::mem::discriminant(&dialog))).show(ctx, |ui| {
                ui.set_width(350.);
                match &mut dialog {
                    Dialog::About | Dialog::Shortcuts | Dialog::Updates => self.help_dialog(ui, &mut dialog),
                    Dialog::CloseWarning(message) => {
                        ui.heading("Recovery file cleanup failed");
                        ui.label(message.as_str());
                        proceed = ui.button("Close anyway").clicked();
                    }
                    Dialog::Recover(draft) => {
                        ui.heading("Recover unsaved artwork?");
                        ui.label(draft.description());
                        ui.label("Recover opens an untitled copy. Save it as a new project. Later keeps the recovery file for the next launch.");
                        ui.horizontal_wrapped(|ui| {
                            proceed = ui.button("Recover").clicked();
                            if self.more_drafts() && ui.button("Skip this file").clicked() {
                                discard_draft = Some(false);
                            }
                            if ui.button("Discard recovery file").clicked() {
                                discard_draft = Some(true);
                            }
                        });
                    }
                    Dialog::New(size) => {
                        ui.heading("New canvas");
                        ui.horizontal(|ui| {
                            for (label, value) in ["Width", "Height"].into_iter().zip(size) {
                                ui.label(label);
                                ui.add(egui::DragValue::new(value).range(1..=1024).suffix(" px"));
                            }
                        });
                        proceed = ui.button("Create").clicked();
                    }
                    Dialog::Sheet(columns) => {
                        ui.heading("Export sprite sheet");
                        let count = self.editor.frame_count();
                        ui.horizontal(|ui| {
                            ui.label("Columns");
                            ui.add(egui::DragValue::new(columns).range(1..=count));
                            ui.label(format!(
                                "{} \u{00d7} {} px",
                                self.size[0] as usize * *columns,
                                self.size[1] as usize * count.div_ceil(*columns)
                            ));
                        });
                        ui.label("Frames run left to right, then top to bottom.");
                        proceed = ui.button("Export PNG\u{2026}").clicked();
                    }
                    Dialog::Notice(title, message) => {
                        ui.heading(title.as_str());
                        egui::ScrollArea::vertical()
                            .max_height(260.)
                            .show(ui, |ui| {
                                ui.label(message.as_str());
                            });
                    }
                    Dialog::Confirm(_) => {
                        ui.heading("Save changes?");
                        ui.label(
                            "Unsaved artwork and palette changes will be lost if you discard them.",
                        );
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.set_min_width(0.0);
                            if ui.button("Cancel").clicked() {
                                ui.close();
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new("Save changes").fill(ACCENT),
                                        )
                                        .clicked()
                                    {
                                        save = true;
                                        ui.close();
                                    }
                                    if ui.button("Don't save").clicked() {
                                        proceed = true;
                                        ui.close();
                                    }
                                },
                            );
                        });
                    }
                    Dialog::Tags(form) => self.tag_dialog(ui, form),
                }
                if !matches!(dialog, Dialog::Confirm(_))
                    && ui
                        .button(match dialog {
                            Dialog::Notice(..) | Dialog::Tags(_) | Dialog::About | Dialog::Shortcuts | Dialog::Updates => "Close",
                            Dialog::Recover(_) => "Later",
                            _ => "Cancel",
                        })
                        .clicked()
                {
                    ui.close();
                }
            });
        if proceed || save || discard_draft.is_some() {
            match dialog {
                Dialog::CloseWarning(_) => self.files.closing = true,
                Dialog::Recover(draft) => {
                    if let Some(discard) = discard_draft {
                        self.next_draft(draft, discard);
                    } else if let Err(error) = self.restore(draft) {
                        self.dialog = Some(Dialog::Notice(
                            "Could not recover artwork".into(),
                            format!("The recovery file was kept.\n{error:#}"),
                        ));
                    }
                }
                Dialog::New(size) => self.replace(Replace::New(size)),
                Dialog::Confirm(action) => {
                    if !save || self.save(false) {
                        self.perform(action);
                    }
                }
                Dialog::Sheet(columns) => {
                    self.export(Output::Sheet(columns));
                }
                _ => (),
            }
        } else if !response.should_close() {
            self.dialog = Some(dialog);
        }
        if self.files.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
