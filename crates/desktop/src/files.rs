use crate::i18n::tr;
use crate::panels::ACCENT;
use crate::{Document, PixelForgeApp, recovery::Draft, timeline::TagForm};
use eframe::egui::{self, Ui, ViewportCommand};
use pixelforge_engine::Point;
use pixelforge_formats::{self as formats, ExportConfig, Result};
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

#[derive(Clone)]
#[expect(dead_code)]
pub enum Output {
    Project,
    Png,
    Sheet(usize),
    Gif,
    Apng,
    Custom {
        kind: CustomKind,
        config: ExportConfig,
    },
}

/// What kind of custom export to produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomKind {
    Png,
    Gif,
    Sheet(usize),
}

impl Output {
    fn format(self) -> (&'static str, &'static str) {
        match self {
            Self::Project => ("PixelForge project", "pxf"),
            Self::Png => ("Frame PNG", "png"),
            Self::Sheet(_) => ("Sprite sheet", "png"),
            Self::Gif => ("Animated GIF", "gif"),
            Self::Apng => ("Animated PNG", "png"),
            Self::Custom { kind, .. } => match kind {
                CustomKind::Png => ("Frame PNG", "png"),
                CustomKind::Gif => ("Animated GIF", "gif"),
                CustomKind::Sheet(_) => ("Sprite sheet", "png"),
            },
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
    Welcome,
    Recover(Draft),
    CloseWarning(String),
    New([u32; 2]),
    Confirm(Replace),
    Notice(String, String),
    Sheet(usize),
    Tags(TagForm),
    CustomExport {
        kind: CustomKind,
        config: ExportConfig,
    },
    AdjustColor(ColorAdjust),
    /// Pick the color for a one-pixel outline around the selection.
    Outline([f32; 4]),
    /// Pick the color to replace and the color to replace it with.
    ReplaceColor {
        from: [f32; 4],
        to: [f32; 4],
    },
    /// Type the text to stamp with the built-in pixel font.
    Text {
        text: String,
        scale: u32,
        at: Point,
        color: [u8; 4],
    },
    /// Pick a whole-cel image effect and its parameter.
    Effects(EffectChoice),
    /// Resize the canvas without scaling pixels.
    ResizeCanvas {
        width: u32,
        height: u32,
        anchor: u8,
    },
    /// Scale the whole document by an integer factor.
    ScaleCanvas {
        factor: u32,
    },
}

/// The four colour adjustments offered by the Adjust Color dialog. Defaults
/// leave every pixel unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorAdjust {
    pub hue_degrees: i32,
    pub saturation_multiplier: f32,
    pub brightness: i32,
    pub contrast: i32,
    pub red: i32,
    pub green: i32,
    pub blue: i32,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        Self {
            hue_degrees: 0,
            saturation_multiplier: 1.0,
            brightness: 0,
            contrast: 0,
            red: 0,
            green: 0,
            blue: 0,
        }
    }
}

/// Which image effect the Effects dialog will apply, plus its parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectKind {
    Invert,
    Desaturate,
    Posterize,
    Threshold,
    Blur,
    Sharpen,
    Noise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectChoice {
    pub kind: EffectKind,
    /// Posterize levels, threshold level, blur radius or noise amount.
    pub amount: u32,
    pub seed: u64,
}

impl Default for EffectChoice {
    fn default() -> Self {
        Self {
            kind: EffectKind::Invert,
            amount: 4,
            seed: 1,
        }
    }
}

impl EffectChoice {
    pub fn effect(self) -> pixelforge_engine::Effect {
        use pixelforge_engine::Effect;
        match self.kind {
            EffectKind::Invert => Effect::Invert,
            EffectKind::Desaturate => Effect::Desaturate,
            EffectKind::Posterize => Effect::Posterize {
                levels: self.amount.clamp(2, 8) as u8,
            },
            EffectKind::Threshold => Effect::Threshold {
                level: self.amount.clamp(0, 255) as u8,
            },
            EffectKind::Blur => Effect::Blur {
                radius: self.amount.clamp(1, 32),
            },
            EffectKind::Sharpen => Effect::Sharpen,
            EffectKind::Noise => Effect::Noise {
                amount: self.amount.clamp(1, 128) as u8,
                seed: self.seed,
            },
        }
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

impl PixelForgeApp {
    /// Load a palette file into the project swatches, replacing them.
    pub(super) fn import_palette(&mut self) {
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

    /// Save the project swatches to a palette file.
    pub(super) fn export_palette(&mut self) {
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

    /// Apply every adjusted section of the dialog as one undoable edit, so a
    /// combined hue, brightness and balance change undoes in a single step.
    pub(super) fn apply_color_adjust(&mut self, adjust: ColorAdjust) {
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

    pub(super) fn any_dirty(&self) -> bool {
        self.documents.iter().any(Document::dirty)
    }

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

    /// Import a PNG as a display-only tracing reference. It never enters the
    /// document, history, or save file.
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
        // The blank canvas created at launch is a placeholder: the first
        // project opened from the start screen takes its place.
        if self.documents.len() == 1
            && self.documents[0].launch_canvas
            && !self.documents[0].dirty()
        {
            self.documents[0] = next;
            self.active = 0;
            self.dialog = None;
            return;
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
        let mut welcome: Option<crate::welcome::Choice> = None;
        let response =
            egui::Modal::new(egui::Id::new(std::mem::discriminant(&dialog))).show(ctx, |ui| {
                ui.set_width(350.);
                match &mut dialog {
                    Dialog::About | Dialog::Shortcuts | Dialog::Updates => self.help_dialog(ui, &mut dialog),
                    Dialog::Welcome => {
                        ui.set_width(460.);
                        welcome = crate::welcome::ui(self, ui);
                    }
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
                        ui.heading(tr("dialog.new.heading"));
                        ui.horizontal(|ui| {
                            for (label, value) in ["Width", "Height"].into_iter().zip(size) {
                                ui.label(label);
                                ui.add(egui::DragValue::new(value).range(1..=1024).suffix(" px"));
                            }
                        });
                        proceed = ui.button(tr("action.create")).clicked();
                    }
                    Dialog::Sheet(columns) => {
                        ui.heading(tr("dialog.sheet.heading"));
                        let count = self.editor.frame_count();
                        ui.horizontal(|ui| {
                            ui.label(tr("label.columns"));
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
                    Dialog::CustomExport {
                        kind,
                        config,
                    } => {
                        ui.heading(tr("dialog.custom_export.heading"));
                        ui.horizontal(|ui| {
                            ui.label(tr("label.format"));
                            ui.radio_value(kind, CustomKind::Png, "PNG sequence");
                            ui.radio_value(kind, CustomKind::Gif, "Animated GIF");
                            ui.radio_value(kind, CustomKind::Sheet(1), "Sprite sheet");
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.custom_export.scale"));
                        let mut is_percent = matches!(config.scale, formats::ScaleMode::Percent(_));
                            ui.radio_value(&mut is_percent, true, tr("dialog.custom_export.scale_percent"));
                            ui.radio_value(&mut is_percent, false, tr("dialog.custom_export.scale_size"));
                        if is_percent {
                            let mut percent = match config.scale {
                                formats::ScaleMode::Percent(p) => p,
                                _ => 100,
                            };
                            ui.add(egui::DragValue::new(&mut percent).range(1..=1000).suffix("%"));
                            config.scale = formats::ScaleMode::Percent(percent);
                        } else {
                            let (w, h) = match config.scale {
                                formats::ScaleMode::Custom { width, height } => (width, height),
                                _ => (100, 100),
                            };
                            config.scale = formats::ScaleMode::Custom { width: w, height: h };
                        }
                        });
                        if let formats::ScaleMode::Custom { width, height } = &mut config.scale {
                            ui.horizontal(|ui| {
                                ui.label(tr("dialog.custom_export.scale_size"));
                                ui.add(egui::DragValue::new(width).range(1..=4096).suffix(" px"));
                                ui.add(
                                    egui::DragValue::new(height).range(1..=4096).suffix(" px"),
                                );
                            });
                        }
                        let mut bg = config.background.map(|c| c as f32 / 255.0);
                        ui.color_edit_button_rgba_unmultiplied(&mut bg);
                        config.background = bg.map(|c| (c * 255.0) as u8);
                        ui.label(tr("dialog.custom_export.background"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.custom_export.frames"));
                            ui.radio_value(
                                &mut config.frame_range,
                                formats::FrameRange::All,
                                tr("dialog.custom_export.frames_all"),
                            );
                            ui.radio_value(
                                &mut config.frame_range,
                                formats::FrameRange::Range { from: 0, to: 0 },
                                tr("dialog.custom_export.frames_range"),
                            );
                        });
                        if let formats::FrameRange::Range { from, to } = &mut config.frame_range {
                            let count = self.editor.frame_count();
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(from).range(0..=count.saturating_sub(1)));
                                ui.label("\u{2026}");
                                ui.add(egui::DragValue::new(to).range(0..=count.saturating_sub(1)));
                            });
                        }
                        ui.label(tr("dialog.custom_export.naming"));
                        ui.text_edit_singleline(&mut config.naming);
                        let frame_count = config.frame_indices(self.editor.frame_count()).len();
                        ui.label(format!("{} {}", frame_count, tr("dialog.custom_export.export")));
                        proceed = ui.button("Choose folder\u{2026}").clicked();
                    }
                    Dialog::AdjustColor(adjust) => {
                        let ColorAdjust {
                            hue_degrees,
                            saturation_multiplier,
                            brightness,
                            contrast,
                            red,
                            green,
                            blue,
                        } = adjust;
                        ui.heading(tr("dialog.adjust_color.heading"));
                        ui.label(tr("dialog.adjust_color.hue_saturation"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.hue"));
                            ui.add(
                                egui::DragValue::new(hue_degrees)
                                    .range(-180..=180)
                                    .suffix("\u{00b0}"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.saturation"));
                            ui.add(
                                egui::DragValue::new(saturation_multiplier)
                                    .range(0.0..=3.0)
                                    .speed(0.01),
                            );
                        });
                        ui.separator();
                        ui.label(tr("dialog.adjust_color.brightness_contrast"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.brightness"));
                            ui.add(egui::DragValue::new(brightness).range(-100..=100));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.contrast"));
                            ui.add(egui::DragValue::new(contrast).range(-100..=100));
                        });
                        ui.separator();
                        ui.label(tr("dialog.adjust_color.color_balance"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.red"));
                            ui.add(egui::DragValue::new(red).range(-100..=100));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.green"));
                            ui.add(egui::DragValue::new(green).range(-100..=100));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.adjust_color.blue"));
                            ui.add(egui::DragValue::new(blue).range(-100..=100));
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.adjust_color.apply")).clicked();
                    }
                    Dialog::Outline(color) => {
                        ui.heading(tr("dialog.outline.heading"));
                        ui.label(tr("dialog.outline.color"));
                        ui.color_edit_button_rgba_unmultiplied(color);
                        ui.separator();
                        proceed = ui.button(tr("dialog.outline.apply")).clicked();
                    }
                    Dialog::ReplaceColor { from, to } => {
                        ui.heading(tr("dialog.replace_color.heading"));
                        ui.label(tr("dialog.replace_color.from"));
                        ui.color_edit_button_rgba_unmultiplied(from);
                        ui.label(tr("dialog.replace_color.to"));
                        ui.color_edit_button_rgba_unmultiplied(to);
                        ui.separator();
                        proceed = ui.button(tr("dialog.replace_color.apply")).clicked();
                    }
                    Dialog::Text { text, scale, .. } => {
                        ui.heading(tr("dialog.text.heading"));
                        ui.label(tr("dialog.text.content"));
                        ui.text_edit_multiline(text);
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.text.scale"));
                            ui.add(egui::DragValue::new(scale).range(1..=16));
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.text.apply")).clicked();
                    }
                    Dialog::Effects(choice) => {
                        ui.heading(tr("dialog.effects.heading"));
                        for (kind, label) in [
                            (EffectKind::Invert, tr("effect.invert")),
                            (EffectKind::Desaturate, tr("effect.desaturate")),
                            (EffectKind::Posterize, tr("effect.posterize")),
                            (EffectKind::Threshold, tr("effect.threshold")),
                            (EffectKind::Blur, tr("effect.blur")),
                            (EffectKind::Sharpen, tr("effect.sharpen")),
                            (EffectKind::Noise, tr("effect.noise")),
                        ] {
                            ui.radio_value(&mut choice.kind, kind, label);
                        }
                        ui.separator();
                        match choice.kind {
                            EffectKind::Posterize => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.levels"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(2..=8));
                                });
                            }
                            EffectKind::Threshold => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.level"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(0..=255));
                                });
                            }
                            EffectKind::Blur => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.radius"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(1..=32));
                                });
                            }
                            EffectKind::Noise => {
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.amount"));
                                    ui.add(egui::DragValue::new(&mut choice.amount).range(1..=128));
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tr("dialog.effects.seed"));
                                    ui.add(egui::DragValue::new(&mut choice.seed));
                                });
                            }
                            _ => (),
                        }
                        ui.separator();
                        proceed = ui.button(tr("dialog.effects.apply")).clicked();
                    }
                    Dialog::ResizeCanvas {
                        width,
                        height,
                        anchor,
                    } => {
                        ui.heading(tr("dialog.resize_canvas.heading"));
                        ui.horizontal(|ui| {
                            ui.label(tr("label.width"));
                            ui.add(egui::DragValue::new(width).range(1..=4096));
                            ui.label(tr("label.height"));
                            ui.add(egui::DragValue::new(height).range(1..=4096));
                        });
                        ui.label(tr("dialog.resize_canvas.anchor"));
                        ui.horizontal(|ui| {
                            for (value, label) in [
                                (0u8, tr("dialog.resize_canvas.top_left")),
                                (1, tr("dialog.resize_canvas.center")),
                                (2, tr("dialog.resize_canvas.bottom_right")),
                            ] {
                                ui.radio_value(anchor, value, label);
                            }
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.resize_canvas.apply")).clicked();
                    }
                    Dialog::ScaleCanvas { factor } => {
                        ui.heading(tr("dialog.scale_canvas.heading"));
                        ui.horizontal(|ui| {
                            ui.label(tr("dialog.scale_canvas.factor"));
                            ui.add(egui::DragValue::new(factor).range(2..=16));
                        });
                        ui.separator();
                        proceed = ui.button(tr("dialog.scale_canvas.apply")).clicked();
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
                        ui.heading(tr("dialog.confirm.heading"));
                        ui.label(
                            "Unsaved artwork and palette changes will be lost if you discard them.",
                        );
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.set_min_width(0.0);
                            if ui.button(tr("action.cancel")).clicked() {
                                ui.close();
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(tr("action.save_changes")).fill(ACCENT),
                                        )
                                        .clicked()
                                    {
                                        save = true;
                                        ui.close();
                                    }
                                    if ui.button(tr("action.dont_save")).clicked() {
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
                            Dialog::Notice(..) | Dialog::Tags(_) | Dialog::About | Dialog::Shortcuts | Dialog::Updates | Dialog::Welcome => tr("action.close"),
                            Dialog::Recover(_) => "Later",
                            _ => tr("action.cancel"),
                        })
                        .clicked()
                {
                    ui.close();
                }
            });
        if let Some(choice) = welcome {
            match choice {
                crate::welcome::Choice::New => self.new_dialog(),
                crate::welcome::Choice::Open => self.open_dialog(),
                crate::welcome::Choice::Recent(path) => {
                    self.request(Replace::Open(path));
                }
                crate::welcome::Choice::ClearRecent => {
                    self.recent.clear();
                    self.dialog = Some(Dialog::Welcome);
                }
            }
            return;
        }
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
                Dialog::CustomExport { kind, ref config } => {
                    let Some(folder) = rfd::FileDialog::new().pick_folder() else {
                        return;
                    };
                    let frames = config.frame_indices(self.editor.frame_count());
                    let padding = frames.len().max(1).to_string().len();
                    for (seq, &frame_index) in frames.iter().enumerate() {
                        let name = config.naming.replace("{n}", &format!("{:0padding$}", seq));
                        let ext = match kind {
                            CustomKind::Png | CustomKind::Sheet(_) => "png",
                            CustomKind::Gif => "gif",
                        };
                        let path = folder.join(format!("{name}.{ext}"));
                        match kind {
                            CustomKind::Png => {
                                let Ok(file) = std::fs::File::create(&path) else {
                                    continue;
                                };
                                if let Err(err) = formats::export_png_custom(
                                    &self.editor,
                                    config,
                                    frame_index,
                                    file,
                                ) {
                                    self.dialog = Some(Dialog::Notice(
                                        "Export failed".into(),
                                        err.to_string(),
                                    ));
                                    return;
                                }
                            }
                            CustomKind::Gif => {
                                let Ok(file) = std::fs::File::create(&path) else {
                                    continue;
                                };
                                if let Err(err) =
                                    formats::export_gif_custom(&self.editor, config, file)
                                {
                                    self.dialog = Some(Dialog::Notice(
                                        "Export failed".into(),
                                        err.to_string(),
                                    ));
                                    return;
                                }
                            }
                            CustomKind::Sheet(columns) => {
                                let Ok(file) = std::fs::File::create(&path) else {
                                    continue;
                                };
                                if let Err(err) = formats::export_sheet_custom(
                                    &self.editor,
                                    config,
                                    columns,
                                    file,
                                ) {
                                    self.dialog = Some(Dialog::Notice(
                                        "Export failed".into(),
                                        err.to_string(),
                                    ));
                                    return;
                                }
                            }
                        }
                    }
                }
                Dialog::AdjustColor(adjust) => self.apply_color_adjust(adjust),
                Dialog::Outline(color) => {
                    let rgba = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    self.apply(pixelforge_engine::Edit::Outline(rgba));
                }
                Dialog::ReplaceColor { from, to } => {
                    let rgba = |c: [f32; 4]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                    self.apply(pixelforge_engine::Edit::ReplaceColor {
                        from: rgba(from),
                        to: rgba(to),
                    });
                }
                Dialog::Text {
                    text,
                    scale,
                    at,
                    color,
                } => {
                    self.apply(pixelforge_engine::Edit::Text {
                        text,
                        at,
                        color,
                        scale,
                    });
                }
                Dialog::Effects(choice) => {
                    self.apply(pixelforge_engine::Edit::Effect(choice.effect()));
                }
                Dialog::ResizeCanvas {
                    width,
                    height,
                    anchor,
                } => {
                    self.apply(pixelforge_engine::Edit::ResizeCanvas {
                        width,
                        height,
                        anchor,
                    });
                }
                Dialog::ScaleCanvas { factor } => {
                    self.apply(pixelforge_engine::Edit::ScaleCanvas { factor });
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
