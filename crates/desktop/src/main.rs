#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(feature = "builtin-ai")]
mod assistant;
mod colors;
mod files;
mod fonts;
mod help;
mod i18n;
mod icons;
mod panels;
mod recovery;
mod review;
mod sharing;
mod smoke;
#[cfg(test)]
mod tests;
mod timeline;
mod tools;
mod viewport;
mod welcome;
#[cfg(windows)]
mod windows_loop;
use colors::Colors;
use eframe::egui::{self, Key};
#[cfg(not(windows))]
use eframe::run_native;
use files::{Dialog, Files, Output};
use i18n::{Language, Translator};
use pixelforge_engine::{Cel, Clipboard, Edit, Editor, Layer, Point, Selection, Transform};
use timeline::Timeline;
use tools::{CropRegion, CurveDraft, Gesture, PolygonDraft, TOOLS, Tool};
use viewport::Viewport;
#[cfg(windows)]
use windows_loop::run_native;
/// Every open canvas owns its editor and transient UI state. Keeping this
/// separate from the application state makes tab switches lossless.
struct Document {
    #[expect(dead_code)]
    id: String,
    editor: Editor,
    size: [u32; 2],
    colors: Colors,
    filled: bool,
    /// Ordered dithering for the gradient tool.
    dither: bool,
    /// How a new selection combines with the existing one.
    combine: pixelforge_engine::Combine,
    /// Square brush side in pixels for the pencil and eraser. 1 draws single pixels.
    brush_size: u32,
    /// Per-channel color tolerance for the bucket fill and the wand, 0..=255.
    tolerance: u8,
    gesture: Option<Gesture>,
    /// A curve waiting for its control point.
    curve: Option<CurveDraft>,
    /// A polygon being built click by click.
    polygon: Option<PolygonDraft>,
    view: Viewport,
    status: String,
    name: String,
    opacity: Option<u8>,
    resize: [u32; 2],
    crop: Option<CropRegion>,
    files: Files,
    timeline: Timeline,
    /// True only for the blank canvas created at launch, so the first project
    /// opened from the start screen replaces it instead of adding a tab.
    launch_canvas: bool,
}
struct PixelForgeApp {
    documents: Vec<Document>,
    active: usize,
    translator: Translator,
    tools: [Tool; 2],
    mirror: [bool; 2],
    clipboard: Option<Clipboard>,
    recovery: Option<recovery::Recovery>,
    dialog: Option<Dialog>,
    texture_limit: usize,
    #[cfg(feature = "builtin-ai")]
    assistant: assistant::Assistant,
    sharing: sharing::Sharing,
    updates: help::Updates,
    recent: welcome::Recent,
    hide_panels: bool,
    show_tools: bool,
    show_colors: bool,
    show_layers: bool,
    show_frames: bool,
    #[expect(dead_code)]
    show_logo: bool,
}
impl std::ops::Deref for PixelForgeApp {
    type Target = Document;
    fn deref(&self) -> &Self::Target {
        &self.documents[self.active]
    }
}
impl std::ops::DerefMut for PixelForgeApp {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.documents[self.active]
    }
}
impl Document {
    fn new(size: [u32; 2]) -> Self {
        let cel = Cel::new(size[0], size[1], Point::default()).expect("bounded canvas dimensions");
        Self::from_editor(Editor::new(cel))
    }
    fn from_editor(editor: Editor) -> Self {
        let size = editor.canvas_size();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: editor.layers()[editor.active_layer()].name().to_owned(),
            editor,
            size,
            colors: Colors::default(),
            filled: false,
            dither: false,
            combine: pixelforge_engine::Combine::Replace,
            brush_size: 1,
            tolerance: 0,
            gesture: None,
            curve: None,
            polygon: None,
            view: Viewport::default(),
            status: "Ready".into(),
            resize: size,
            crop: None,
            opacity: None,
            files: Files::default(),
            timeline: Timeline::default(),
            launch_canvas: false,
        }
    }
    fn save_point(&self) -> (u64, usize) {
        (self.editor.content_id(), self.colors.custom.len())
    }
    fn dirty(&self) -> bool {
        self.files.saved() != Some(self.save_point())
    }
    fn layer(&self) -> &Layer {
        &self.editor.layers()[self.editor.active_layer()]
    }
    fn sync_dimensions(&mut self) {
        if let Some(selection) = self.editor.selection() {
            self.resize = [selection.width(), selection.height()];
        }
    }
    fn apply_crop(&mut self) {
        let Some(region) = self.crop.take() else {
            return;
        };
        self.apply(Edit::Crop {
            origin: region.origin,
            width: region.width,
            height: region.height,
        });
    }
    fn select(&mut self, mask: Option<Selection>) {
        self.crop = None;
        // A new mask combines with the existing selection when a combine mode
        // other than Replace is active.
        let mask = match (mask, self.combine) {
            (Some(new), mode)
                if mode != pixelforge_engine::Combine::Replace
                    && self.editor.selection().is_some() =>
            {
                self.editor
                    .selection()
                    .and_then(|old| old.combine(&new, mode))
            }
            (other, _) => other,
        };
        self.status = match self.editor.set_selection(mask) {
            Ok(()) => {
                self.sync_dimensions();
                if self.editor.selection().is_some() {
                    "Selection active"
                } else {
                    "Deselected"
                }
                .into()
            }
            Err(error) => error.to_string(),
        };
    }
    fn invert_selection(&mut self) {
        let Some(mask) = self.editor.selection() else {
            self.status = "Select something first".into();
            return;
        };
        let inverted = mask.invert(self.size);
        self.select(inverted);
    }
    fn select_all(&mut self) {
        let end = Point::new(self.size[0] as i32 - 1, self.size[1] as i32 - 1);
        self.select(Some(
            Selection::rectangle(Point::default(), end).expect("canvas bounds"),
        ));
    }
    fn apply(&mut self, edit: Edit) {
        self.commit_duration();
        self.commit(edit);
    }
    fn commit(&mut self, edit: Edit) -> bool {
        self.timeline.stop();
        self.timeline.cel_opacity = None;
        self.opacity = None;
        self.crop = None;
        match self.editor.edit(&edit) {
            Ok(true) => {
                if matches!(edit, Edit::Transform(_) | Edit::Paste { .. }) {
                    self.sync_dimensions();
                }
                if matches!(
                    edit,
                    Edit::Crop { .. } | Edit::ResizeCanvas { .. } | Edit::ScaleCanvas { .. }
                ) {
                    self.size = self.editor.canvas_size();
                    self.resize = self.size;
                    self.view.fit = true;
                }
                self.name = self.layer().name().to_owned();
                self.timeline.edited(&edit);
                self.status = format!("{} · Edit {}", self.name, self.editor.revision());
                true
            }
            Ok(false) => {
                self.status = "No changes".into();
                true
            }
            Err(error) => {
                self.status = error.to_string();
                false
            }
        }
    }
    fn history(&mut self, redo: bool) {
        self.commit_duration();
        self.timeline.stop();
        self.timeline.cel_opacity = None;
        self.gesture = None;
        self.opacity = None;
        self.crop = None;
        let changed = if redo {
            self.editor.redo()
        } else {
            self.editor.undo()
        };
        if changed {
            self.timeline.reset_loop();
            self.name = self.layer().name().to_owned();
            self.size = self.editor.canvas_size();
            self.resize = self.size;
            self.sync_dimensions();
            self.status = if redo { "Redone" } else { "Undone" }.into();
        }
    }
}
impl PixelForgeApp {
    /// Copy the selected pixels of the active cel. The clipboard outlives the
    /// document it came from, so it survives tab switches and undo.
    fn copy(&mut self) {
        match self.editor.copy_selection() {
            Some(patch) => {
                let (w, h) = (patch.width(), patch.height());
                self.clipboard = Some(patch);
                self.status = format!("Copied {w}×{h}");
            }
            None => self.status = "Select pixels to copy".into(),
        }
    }
    fn cut(&mut self) {
        let Some(patch) = self.editor.copy_selection() else {
            self.status = "Select pixels to cut".into();
            return;
        };
        let (w, h) = (patch.width(), patch.height());
        self.clipboard = Some(patch);
        let revision = self.editor.revision();
        self.apply(Edit::ClearSelectionPixels);
        if self.editor.revision() != revision {
            self.status = format!("Cut {w}×{h}");
        }
    }
    fn paste(&mut self) {
        let Some(clipboard) = self.clipboard.clone() else {
            self.status = "Clipboard is empty".into();
            return;
        };
        // Paste in place, pulled inside the canvas if the copied area has since
        // moved out of it (after a crop or undo).
        let [width, height] = self.size;
        let at = Point::new(
            clipboard
                .origin()
                .x
                .clamp(0, (width as i32 - clipboard.width() as i32).max(0)),
            clipboard
                .origin()
                .y
                .clamp(0, (height as i32 - clipboard.height() as i32).max(0)),
        );
        self.apply(Edit::Paste { clipboard, at });
    }
    /// Stop sharing the current document when it is replaced or closed.
    fn shortcut(&mut self, key: Key, mods: egui::Modifiers, ctx: &egui::Context) {
        if key == Key::Escape {
            if self.curve.take().is_some() {
                self.status = "Curve cancelled".into();
                return;
            }
            if self.cancel_polygon() {
                return;
            }
            if self.crop.take().is_some() {
                self.status = "Crop cancelled".into();
                return;
            }
            if self.timeline.playing() {
                self.timeline.stop();
                return;
            }
            if self.timeline.cancel_input() {
                ctx.stop_dragging();
                return;
            }
            if self.gesture.take().is_none() {
                self.select(None);
            }
            return;
        }
        if self.gesture.is_some() || self.opacity.is_some() || mods.alt {
            return;
        }
        if mods.command {
            match key {
                Key::Z => self.history(mods.shift),
                Key::Y => self.history(true),
                Key::D => self.select(None),
                Key::A => self.select_all(),
                Key::C => self.copy(),
                Key::X => self.cut(),
                Key::V => self.paste(),
                Key::N if mods.shift => self.apply(Edit::AddLayer),
                Key::N => self.request(files::Replace::New(self.size)),
                Key::O => self.request(files::Replace::OpenDialog),
                Key::S => {
                    self.save(mods.shift);
                }
                Key::E => {
                    self.export(Output::Png);
                }
                _ => (),
            }
            return;
        }
        if let Some((tool, _, _)) = TOOLS.iter().find(|row| row.2 == key) {
            self.tools[usize::from(mods.shift)] = *tool;
            self.crop = None;
            return;
        }
        match key {
            Key::F1 => self.dialog = Some(Dialog::Shortcuts),
            Key::F4 => self.hide_panels = !self.hide_panels,
            Key::Enter if self.polygon.is_some() => self.close_polygon(),
            Key::Enter if self.crop.is_some() => self.apply_crop(),
            Key::Enter => self.toggle_playback(),
            Key::F if mods.shift => self.apply(Edit::DuplicateFrame),
            Key::F => self.apply(Edit::AddFrame),
            Key::Comma => self.step_frame(false),
            Key::Period => self.step_frame(true),
            Key::X => self.colors.swap(),
            Key::G => self.view.grid = !self.view.grid,
            Key::T => self.view.tile = !self.view.tile,
            Key::Home => self.view.fit = true,
            Key::Minus => self.view.step(-1),
            Key::Plus | Key::Equals => self.view.step(1),
            _ if self.editor.selection().is_none() => (),
            Key::Delete => self.apply(Edit::ClearSelectionPixels),
            _ => {
                let delta = match key {
                    Key::ArrowRight => Point::new(1, 0),
                    Key::ArrowLeft => Point::new(-1, 0),
                    Key::ArrowDown => Point::new(0, 1),
                    Key::ArrowUp => Point::new(0, -1),
                    _ => return,
                };
                self.apply(Edit::Transform(Transform::Move(delta)));
            }
        }
    }
    fn new(size: [u32; 2]) -> Self {
        let mut app = Self::from_document(Document::new(size));
        app.documents[0].launch_canvas = true;
        app
    }
    fn from_document(document: Document) -> Self {
        Self {
            documents: vec![document],
            active: 0,
            tools: [Tool::Pencil, Tool::Eraser],
            mirror: [false; 2],
            clipboard: None,
            recovery: None,
            dialog: None,
            texture_limit: 4096,
            #[cfg(feature = "builtin-ai")]
            assistant: assistant::Assistant::default(),
            sharing: sharing::Sharing::default(),
            updates: help::Updates::default(),
            recent: welcome::Recent::default(),
            translator: Translator::new(Language::default()),
            hide_panels: false,
            show_tools: true,
            show_colors: true,
            show_layers: true,
            show_frames: true,
            show_logo: true,
        }
    }
    fn begin(&mut self, button: egui::PointerButton, point: Point) {
        let slot = usize::from(button == egui::PointerButton::Secondary);
        let tool = self.tools[slot];
        if tool == Tool::Text {
            self.dialog = Some(Dialog::Text {
                text: String::new(),
                scale: 1,
                at: point,
                color: self.colors.get(slot),
            });
            return;
        }
        if tool == Tool::Curve {
            self.curve_click(point, self.colors.get(slot));
            return;
        }
        if tool == Tool::PolygonSelect {
            self.polygon_click(point);
            return;
        }
        self.documents[self.active].begin_gesture(button, point, tool, self.mirror);
    }
    /// Three clicks: chord start, chord end, then the control point that bends
    /// it. Escape cancels the draft.
    fn curve_click(&mut self, point: Point, color: [u8; 4]) {
        if self.layer().locked() || !self.layer().visible() {
            self.status = "Unlock and show the active layer to edit it".into();
            return;
        }
        match &mut self.curve {
            None => {
                self.curve = Some(CurveDraft {
                    from: point,
                    to: point,
                    color,
                });
                self.status = "Click the curve end".into();
            }
            Some(draft) if draft.from == draft.to => {
                draft.to = point;
                self.status = "Click to bend the curve".into();
            }
            Some(draft) => {
                let draft = *draft;
                self.curve = None;
                self.apply(draft.edit(point));
            }
        }
    }
    /// Each click adds a vertex; Enter or a click on the first vertex closes
    /// the loop, Escape drops it.
    fn polygon_click(&mut self, point: Point) {
        let Some(draft) = &mut self.polygon else {
            self.polygon = Some(PolygonDraft {
                points: vec![point],
                preview: Some(point),
            });
            self.status = "Click to add points, Enter to close".into();
            return;
        };
        if draft.points.len() >= 3 && draft.points[0] == point {
            self.close_polygon();
            return;
        }
        if draft.points.last() != Some(&point) {
            draft.points.push(point);
        }
        self.status = "Click to add points, Enter to close".into();
    }
    fn close_polygon(&mut self) {
        let Some(draft) = self.polygon.take() else {
            return;
        };
        match Selection::lasso(&draft.points) {
            Ok(mask) => self.select(Some(mask)),
            Err(_) => self.status = "A polygon needs three points with area".into(),
        }
    }
    fn cancel_polygon(&mut self) -> bool {
        if self.polygon.take().is_some() {
            self.status = "Polygon cancelled".into();
            true
        } else {
            false
        }
    }
    fn finish(&mut self) {
        self.documents[self.active].finish_gesture();
    }
    fn show(&mut self, ctx: &egui::Context) {
        if self.background_frame(ctx) {
            return;
        }
        self.file_events(ctx);
        let popup_was_open = egui::Popup::is_any_open(ctx);
        if !popup_was_open && self.dialog.is_none() {
            for event in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } = event
                {
                    if repeat && matches!(key, Key::F1 | Key::F4) {
                        continue;
                    }
                    if !ctx.wants_keyboard_input()
                        || (self.timeline.editing_duration() && modifiers.command && key == Key::S)
                    {
                        self.shortcut(key, modifiers, ctx);
                    }
                    if self.dialog.is_some() {
                        break;
                    }
                }
            }
        }
        self.advance_playback(ctx);
        #[cfg(feature = "builtin-ai")]
        self.assistant.poll(&self.editor);
        self.poll_mcp(ctx);
        self.panels(ctx);
        let blocked = popup_was_open || egui::Popup::is_any_open(ctx) || self.dialog.is_some();
        self.canvas(ctx, blocked);
        self.show_dialog(ctx);
        if self.updates.take_install_requested() {
            self.request(files::Replace::Update);
        }
        if self.updates.auto_check && !self.updates.auto_check_done {
            self.updates.auto_check_done = true;
            self.updates.start(ctx);
        }
        if self.files.closing() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.poll_recovery(ctx, std::time::Instant::now());
    }
}
impl eframe::App for PixelForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show(ctx);
    }
}
fn main() -> eframe::Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke-test")) {
        return smoke::offline_edit().map_err(|err| eframe::Error::AppCreation(err.into()));
    }
    i18n::init_global(Language::default());
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_icon(icons::app_icon())
            .with_inner_size([1160.0, 780.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    let result = run_native(
        help::app_name(),
        options,
        Box::new(|cc| {
            panels::theme(&cc.egui_ctx);
            fonts::apply(&cc.egui_ctx, i18n::language());
            let mut app = PixelForgeApp::new([32, 32]);
            app.updates.load_preferences();
            app.enable_recovery(recovery::directory());
            app.welcome_on_start();
            Ok(Box::new(app))
        }),
    );
    if let Err(error) = &result {
        let backend = if cfg!(target_os = "macos") {
            "Metal"
        } else {
            "DirectX 12"
        };
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("PixelForge could not start")
            .set_description(format!(
                "Check that your graphics driver supports {backend}.\n{error}"
            ))
            .show();
    }
    result
}
