//! Layer compositing, frame editing and document-wide history.

use super::{
    BlendMode, Cel, Command, Effect, EngineError, Frame, FrameCel, LayerInfo,
    MAX_COMMANDS_PER_BATCH, MAX_DOCUMENT_PIXELS, MAX_FRAMES, MAX_HISTORY_BYTES,
    MAX_HISTORY_ENTRIES, MAX_LAYER_NAME_CHARS, MAX_LAYERS, MAX_RASTER_WORK_PER_BATCH, MAX_TAGS,
    Point, Project, Rgba, Selection, Tag, Transform,
    project::{valid_name, validate_duration},
    render_command, render_tiled_command, validate_dimensions,
};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

/// A layer as seen in one frame. Its name, visibility, lock and opacity are
/// shared by every frame. Only the pixels and cel opacity vary by frame.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Layer {
    info: Arc<LayerInfo>,
    cel: Arc<Cel>,
    cel_opacity: u8,
}

impl Layer {
    fn new(name: String, cel: Cel) -> Self {
        Self {
            info: Arc::new(LayerInfo {
                name,
                blend_mode: BlendMode::default(),
                visible: true,
                locked: false,
                opacity: 255,
                clipped: false,
            }),
            cel: Arc::new(cel),
            cel_opacity: 255,
        }
    }
    pub const fn cel_opacity(&self) -> u8 {
        self.cel_opacity
    }

    pub fn combined_opacity(&self) -> u8 {
        ((u16::from(self.info.opacity) * u16::from(self.cel_opacity) + 127) / 255) as u8
    }
    pub fn name(&self) -> &str {
        &self.info.name
    }
    pub fn visible(&self) -> bool {
        self.info.visible
    }
    pub fn locked(&self) -> bool {
        self.info.locked
    }
    pub fn opacity(&self) -> u8 {
        self.info.opacity
    }
    pub fn blend_mode(&self) -> BlendMode {
        self.info.blend_mode
    }
    pub fn clipped(&self) -> bool {
        self.info.clipped
    }
    pub fn cel(&self) -> &Cel {
        &self.cel
    }
}

/// A rectangular patch of pixels lifted from a selection. Unselected cells keep
/// their mask bit clear so a sparse wand selection pastes back with its holes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Clipboard {
    origin: Point,
    width: u32,
    height: u32,
    pixels: Vec<Rgba>,
    mask: Vec<bool>,
}

impl Clipboard {
    /// The document position the patch was copied from.
    pub const fn origin(&self) -> Point {
        self.origin
    }
    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }
    pub fn mask(&self) -> &[bool] {
        &self.mask
    }
}

/// An atomic document edit applied to the current layer unless stated otherwise.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Draw(Vec<Command>),
    /// Draw commands with toroidal wrapping: a stroke crossing a canvas edge
    /// continues on the opposite edge, so tiles stay seamless.
    DrawTiled(Vec<Command>),
    /// Replace the selection without changing pixels. Useful for proposals that
    /// select a region before a later edit in the same batch.
    SetSelection(Option<Selection>),
    /// Copy a canvas-space rectangle of the active cel to another position.
    /// The source is read before anything is written, so overlapping copies
    /// behave like a clipboard paste.
    CopyRegion {
        from: Point,
        to: Point,
        width: u32,
        height: u32,
    },
    /// Replace exact RGBA matches in the active cel, clipped to any selection.
    ReplaceColor {
        from: Rgba,
        to: Rgba,
    },
    /// Outline nontransparent selected pixels into four-connected transparent
    /// neighbors on the canvas. Without a selection, outline the entire cel.
    Outline(Rgba),
    /// Move the selection, or translate the entire cel if nothing is selected.
    MovePixels(Point),
    AddLayer,
    DuplicateLayer,
    DeleteLayer,
    /// Move the active layer to its final bottom-to-top index.
    MoveLayer(usize),
    MergeDown,
    SetVisible(bool),
    SetLocked(bool),
    SetOpacity(u8),
    /// Change the layer blend mode.
    SetBlendMode(BlendMode),
    /// Clip this layer to the alpha of the nearest unclipped layer below it.
    SetClipped(bool),
    /// Adjust hue (degrees) and saturation (multiplier) of nontransparent
    /// pixels, clipped to any selection.
    AdjustColor {
        hue_degrees: i32,
        saturation_multiplier: f32,
    },
    /// Scale brightness and contrast of nontransparent pixels, clipped to any
    /// selection. Brightness is a -100..100 percentage shift; contrast is a
    /// -100..100 percentage around mid grey.
    AdjustBrightnessContrast {
        brightness: i32,
        contrast: i32,
    },
    /// Shift red, green and blue independently, clipped to any selection.
    /// Each channel is a -100..100 percentage of its own range.
    AdjustColorBalance {
        red: i32,
        green: i32,
        blue: i32,
    },
    RenameLayer(String),
    SetCelOpacity(u8),
    /// Insert a blank frame after the current one, inheriting its duration.
    AddFrame,
    DuplicateFrame,
    DeleteFrame,
    /// Move pixels and duration to a new position. Tags mark timeline positions.
    MoveFrame(usize),
    SetDuration(u32),
    AddTag(Tag),
    UpdateTag(usize, Tag),
    DeleteTag(usize),
    Transform(Transform),
    ClearSelectionPixels,
    /// Replace the active cel's pixels under the clipboard mask with the copied
    /// patch, anchored at `at`. Pixels outside the canvas are dropped, and the
    /// pasted region becomes the selection so it can be moved right away.
    Paste {
        clipboard: Clipboard,
        at: Point,
    },
    /// Shrink the canvas to an inclusive document-space rectangle and re-origin
    /// every cel so the rectangle's top-left becomes (0, 0). Pixels outside the
    /// rectangle are discarded; pixels inside keep their exact RGBA bytes.
    Crop {
        origin: Point,
        width: u32,
        height: u32,
    },
    /// Stamp `text` with the built-in 5x7 pixel font, top-left at `at`, scaled
    /// by `scale`. Newlines start a new line; unsupported characters are skipped.
    Text {
        text: String,
        at: Point,
        color: Rgba,
        scale: u32,
    },
    /// Select every pixel in the active cel within `tolerance` of the color at
    /// `at`, whether or not it is connected to the seed.
    ColorSelect {
        at: Point,
        tolerance: u8,
    },
    /// Select every canvas pixel the current selection does not cover.
    InvertSelection,
    /// Apply a whole-cel image effect to the active cel, clipped to any selection.
    Effect(Effect),
    /// Resize the canvas without scaling pixels. Existing artwork keeps its
    /// position relative to `anchor` (0 = top-left, 1 = center, 2 = bottom-right).
    ResizeCanvas {
        width: u32,
        height: u32,
        anchor: u8,
    },
    /// Scale the whole document by an integer factor with nearest neighbor.
    ScaleCanvas {
        factor: u32,
    },
}

impl Edit {
    fn writes_pixels(&self) -> bool {
        matches!(
            self,
            Self::Draw(_)
                | Self::ReplaceColor { .. }
                | Self::Outline(_)
                | Self::MovePixels(_)
                | Self::Transform(_)
                | Self::AdjustColor { .. }
                | Self::AdjustBrightnessContrast { .. }
                | Self::AdjustColorBalance { .. }
                | Self::ClearSelectionPixels
                | Self::Paste { .. }
                | Self::DrawTiled(_)
                | Self::CopyRegion { .. }
                | Self::Text { .. }
                | Self::Effect(_)
                | Self::ResizeCanvas { .. }
                | Self::ScaleCanvas { .. }
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TimelineFrame {
    duration_ms: u32,
    // Copy just the active frame's list on ordinary draw operations.
    layers: Arc<Vec<Layer>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DocumentState {
    content_id: u64,
    canvas: [u32; 2],
    frames: Vec<TimelineFrame>,
    tags: Arc<Vec<Tag>>,
    active_frame: usize,
    active_layer: usize,
    next_layer_id: u64,
}

impl DocumentState {
    /// Composite only the output sample points, avoiding a full-size temporary.
    fn thumbnail(&self, canvas: [u32; 2], index: usize, max_side: u32) -> Result<Cel, EngineError> {
        let frame = self.frame(index)?;
        let [w, h] = canvas;
        let longest = w.max(h);
        let limit = max_side.clamp(1, longest);
        if limit == longest {
            return self.composite_frame(index, canvas);
        }
        let scaled = |size: u32| {
            ((u64::from(size) * u64::from(limit) + u64::from(longest / 2)) / u64::from(longest))
                .max(1) as u32
        };
        let (width, height) = (scaled(w), scaled(h));
        let mut image = Cel::new(width, height, Point::default())?;
        let sample = |p: u32, src: u32, dst: u32| {
            ((2 * u64::from(p) + 1) * u64::from(src) / (2 * u64::from(dst))) as i32
        };
        for layer in frame.layers.iter() {
            let opacity = layer.combined_opacity();
            if !layer.visible() || opacity == 0 {
                continue;
            }
            let mode = layer.blend_mode();
            for y in 0..height {
                let sy = sample(y, h, height);
                for x in 0..width {
                    let point = Point::new(sample(x, w, width), sy);
                    if let Some(pixel) = layer.cel.get(point) {
                        let out = &mut image.pixels[(y * width + x) as usize];
                        *out = blend_pixel(*out, pixel, opacity, mode);
                    }
                }
            }
        }
        Ok(image)
    }

    fn frame(&self, index: usize) -> Result<&TimelineFrame, EngineError> {
        self.frames.get(index).ok_or(EngineError::InvalidFrame)
    }

    fn composite_frame(&self, index: usize, [width, height]: [u32; 2]) -> Result<Cel, EngineError> {
        Ok(composite_layers(&self.frame(index)?.layers, width, height))
    }

    // A batch may add and then remove a layer. Ignore internal counters when
    // deciding whether the result warrants an undo entry and a new save point.
    fn same_content(&self, other: &Self) -> bool {
        self.canvas == other.canvas
            && self.active_frame == other.active_frame
            && self.active_layer == other.active_layer
            && self.tags == other.tags
            && self.frames == other.frames
    }

    fn layers(&self) -> &[Layer] {
        &self.frames[self.active_frame].layers
    }

    fn active_mut(&mut self) -> &mut Layer {
        &mut Arc::make_mut(&mut self.frames[self.active_frame].layers)[self.active_layer]
    }

    fn update_layer_info(&mut self, update: impl FnOnce(&mut LayerInfo)) {
        let mut info = self.layers()[self.active_layer].info.clone();
        update(Arc::make_mut(&mut info));
        for frame in &mut self.frames {
            Arc::make_mut(&mut frame.layers)[self.active_layer].info = info.clone();
        }
    }

    fn all_layers(&self) -> impl Iterator<Item = &Layer> {
        self.frames.iter().flat_map(|frame| frame.layers.iter())
    }

    fn pixel_count(&self) -> usize {
        self.all_layers().map(|layer| layer.cel.pixels.len()).sum()
    }

    fn check_active_size(&self, cel: &Cel) -> Result<(), EngineError> {
        let previous = self.layers()[self.active_layer].cel.pixels.len();
        if cel.pixels.len() > previous
            && self.pixel_count() - previous + cel.pixels.len() > MAX_DOCUMENT_PIXELS
        {
            return Err(EngineError::LayerLimit);
        }
        Ok(())
    }

    fn replace_active(&mut self, cel: Cel) -> Result<(), EngineError> {
        self.check_active_size(&cel)?;
        self.active_mut().cel = Arc::new(cel);
        Ok(())
    }
}

#[derive(Debug)]
struct Change {
    before: DocumentState,
    after: DocumentState,
    selection: Option<(Option<Selection>, Option<Selection>)>,
    bytes: usize,
}

/// Preview of a complete edit. It leaves the editor and its history untouched.
#[derive(Debug)]
pub struct EditPreview {
    state: DocumentState,
    selection: Option<Selection>,
    canvas: Cel,
}

impl EditPreview {
    pub fn composite(&self) -> &Cel {
        &self.canvas
    }
    pub fn active_cel(&self) -> &Cel {
        self.state.layers()[self.state.active_layer].cel()
    }
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }
}

/// Capture this before an asynchronous request. Navigation and selection
/// changes affect an edit's destination even though they leave revision intact.
#[derive(Clone, Debug, Eq)]
pub struct EditTarget {
    document: Arc<()>,
    revision: u64,
    frame: usize,
    layer: usize,
    selection: Option<Selection>,
}

impl PartialEq for EditTarget {
    fn eq(&self, other: &Self) -> bool {
        self.matches(
            &other.document,
            other.revision,
            other.frame,
            other.layer,
            other.selection.as_ref(),
        )
    }
}

impl EditTarget {
    fn matches(
        &self,
        document: &Arc<()>,
        revision: u64,
        frame: usize,
        layer: usize,
        selection: Option<&Selection>,
    ) -> bool {
        Arc::ptr_eq(&self.document, document)
            && self.revision == revision
            && self.frame == frame
            && self.layer == layer
            && self.selection.as_ref() == selection
    }
}

/// A read-only copy of the current document for preparing proposals on another
/// thread. Shares pixel buffers and masks, without retaining the undo history.
#[derive(Debug)]
pub struct EditSnapshot {
    state: DocumentState,
    canvas: [u32; 2],
    target: EditTarget,
}

impl EditSnapshot {
    pub const fn canvas_size(&self) -> [u32; 2] {
        self.canvas
    }

    pub fn thumbnail(&self, index: usize, max_side: u32) -> Result<Cel, EngineError> {
        self.state.thumbnail(self.canvas, index, max_side)
    }

    pub fn prepare_batch(&self, edits: &[Edit]) -> Result<PreparedBatch, EngineError> {
        PreparedBatch::prepare(&self.state, self.target.clone(), edits)
    }
}

/// A validated, immutable result. Drop it to reject the proposal, or pass it
/// to [`Editor::accept_batch`] to commit exactly the pixels shown here.
#[derive(Debug)]
pub struct PreparedBatch {
    target: EditTarget,
    canvas: [u32; 2],
    state: DocumentState,
    selection_delta: Option<(Option<Selection>, Option<Selection>)>,
    history_bytes: Option<usize>,
}

impl PreparedBatch {
    fn prepare(
        before: &DocumentState,
        target: EditTarget,
        edits: &[Edit],
    ) -> Result<PreparedBatch, EngineError> {
        if target.revision == u64::MAX {
            return Err(EngineError::RevisionExhausted);
        }
        validate_command_count(edits.len())?;
        let mut count = 0usize;
        let mut transforms_selection = false;
        for edit in edits {
            count = count.saturating_add(match edit {
                Edit::Draw(commands) | Edit::DrawTiled(commands) => commands.len().max(1),
                _ => 1,
            });
            transforms_selection |= matches!(
                edit,
                Edit::Transform(_)
                    | Edit::MovePixels(_)
                    | Edit::Crop { .. }
                    | Edit::Paste { .. }
                    | Edit::SetSelection(_)
                    | Edit::ColorSelect { .. }
                    | Edit::InvertSelection
                    | Edit::ResizeCanvas { .. }
                    | Edit::ScaleCanvas { .. }
            );
        }
        validate_command_count(count)?;

        let mut state = before.clone();
        let mut selection = target.selection.clone();
        let mut work = RasterWork::default();
        for edit in edits {
            apply_edit(&mut state, &mut selection, edit, &mut work)?;
        }
        let changed = !before.same_content(&state) || target.selection != selection;
        let selection_delta = if transforms_selection {
            Some((target.selection.clone(), selection))
        } else {
            None
        };
        let history_bytes =
            changed.then(|| history_cost(before, &state, edits, selection_delta.as_ref()));
        if history_bytes.is_some_and(|bytes| bytes > MAX_HISTORY_BYTES) {
            return Err(EngineError::HistoryLimit);
        }
        Ok(PreparedBatch {
            target,
            canvas: state.canvas,
            state,
            selection_delta,
            history_bytes,
        })
    }

    pub fn edit_target(&self) -> &EditTarget {
        &self.target
    }

    pub const fn has_changes(&self) -> bool {
        self.history_bytes.is_some()
    }
    pub const fn canvas_size(&self) -> [u32; 2] {
        self.canvas
    }
    pub const fn active_frame(&self) -> usize {
        self.state.active_frame
    }
    pub const fn active_layer(&self) -> usize {
        self.state.active_layer
    }
    pub fn frame_count(&self) -> usize {
        self.state.frames.len()
    }
    pub fn frame_duration(&self, index: usize) -> Result<u32, EngineError> {
        Ok(self.state.frame(index)?.duration_ms)
    }
    pub fn composite_frame(&self, index: usize) -> Result<Cel, EngineError> {
        self.state.composite_frame(index, self.canvas)
    }
    pub fn layers(&self) -> &[Layer] {
        self.state.layers()
    }
    pub fn selection(&self) -> Option<&Selection> {
        match &self.selection_delta {
            Some((_, after)) => after.as_ref(),
            None => self.target.selection.as_ref(),
        }
    }
}

/// Layered pixel editor with bounded, exact, document-wide snapshot history.
#[derive(Debug)]
pub struct Editor {
    // Each live editor and its outstanding requests share this allocation.
    // Moving the editor preserves its identity. Reopening a project creates a new one.
    document: Arc<()>,
    state: DocumentState,
    selection: Option<Selection>,
    revision: u64,
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    history_bytes: usize,
}

impl Editor {
    pub fn new(cel: Cel) -> Self {
        let (width, height) = (cel.width(), cel.height());
        Self::from_state(DocumentState {
            canvas: [width, height],
            frames: vec![TimelineFrame {
                duration_ms: 100,
                layers: Arc::new(vec![Layer::new("Layer 1".to_owned(), cel)]),
            }],
            active_layer: 0,
            active_frame: 0,
            tags: Arc::default(),
            next_layer_id: 2,
            content_id: 0,
        })
    }

    /// Validate a complete document before making any of its cels editable.
    pub fn from_project(project: Project) -> Result<Self, EngineError> {
        project.validate()?;
        let infos: Vec<_> = project.layers.into_iter().map(Arc::new).collect();
        let frames = project
            .frames
            .into_iter()
            .map(|frame| {
                let layers = frame
                    .cels
                    .into_iter()
                    .enumerate()
                    .map(|(i, entry)| Layer {
                        info: infos[i].clone(),
                        cel: entry.cel,
                        cel_opacity: entry.opacity,
                    })
                    .collect();
                TimelineFrame {
                    duration_ms: frame.duration_ms,
                    layers: Arc::new(layers),
                }
            })
            .collect();
        Ok(Self::from_state(DocumentState {
            canvas: [project.width, project.height],
            frames,
            tags: Arc::new(project.tags),
            active_layer: project.active_layer,
            active_frame: project.active_frame,
            next_layer_id: infos.len() as u64 + 1,
            content_id: 0,
        }))
    }

    fn from_state(state: DocumentState) -> Self {
        Self {
            document: Arc::new(()),
            state,
            selection: None,
            revision: 0,
            undo: VecDeque::new(),
            redo: Vec::new(),
            history_bytes: 0,
        }
    }

    /// A saveable snapshot sharing the immutable pixel buffers with the editor.
    pub fn project(&self) -> Project {
        Project {
            width: self.state.canvas[0],
            height: self.state.canvas[1],
            active_layer: self.active_layer(),
            active_frame: self.active_frame(),
            layers: self
                .layers()
                .iter()
                .map(|layer| (*layer.info).clone())
                .collect(),
            frames: self
                .state
                .frames
                .iter()
                .map(|frame| Frame {
                    duration_ms: frame.duration_ms,
                    cels: frame
                        .layers
                        .iter()
                        .map(|layer| FrameCel {
                            cel: layer.cel.clone(),
                            opacity: layer.cel_opacity,
                        })
                        .collect(),
                })
                .collect(),
            tags: self.tags().to_vec(),
        }
    }

    pub const fn canvas_size(&self) -> [u32; 2] {
        self.state.canvas
    }
    pub fn tags(&self) -> &[Tag] {
        &self.state.tags
    }
    pub fn frame_count(&self) -> usize {
        self.state.frames.len()
    }
    pub const fn active_frame(&self) -> usize {
        self.state.active_frame
    }
    pub fn frame_duration(&self, index: usize) -> Result<u32, EngineError> {
        Ok(self.state.frame(index)?.duration_ms)
    }
    /// Timeline navigation (including playback) never changes revision or history.
    pub fn select_frame(&mut self, index: usize) -> Result<(), EngineError> {
        if index >= self.frame_count() {
            return Err(EngineError::InvalidFrame);
        }
        self.state.active_frame = index;
        Ok(())
    }
    pub fn composite_frame(&self, index: usize) -> Result<Cel, EngineError> {
        self.state.composite_frame(index, self.canvas_size())
    }
    /// Select transparent canvas space around a cropped cel without modifying it.
    pub fn wand(&self, at: Point, tolerance: u8) -> Result<Selection, EngineError> {
        let cel = self.cel();
        let canvas = self.canvas_size();
        if cel.covers_canvas(canvas[0], canvas[1]) {
            Selection::wand(cel, at, tolerance)
        } else {
            Selection::wand(&cel.expanded_to_canvas(canvas)?, at, tolerance)
        }
    }
    /// Select every pixel in the active cel within `tolerance` of the seed
    /// color, whether or not it is connected to the seed.
    pub fn color_select(&self, at: Point, tolerance: u8) -> Result<Selection, EngineError> {
        let cel = self.cel();
        let canvas = self.canvas_size();
        if cel.covers_canvas(canvas[0], canvas[1]) {
            Selection::color(cel, at, tolerance)
        } else {
            Selection::color(&cel.expanded_to_canvas(canvas)?, at, tolerance)
        }
    }
    pub fn cel(&self) -> &Cel {
        self.active_layer_ref().cel()
    }
    pub fn layers(&self) -> &[Layer] {
        self.state.layers()
    }
    pub const fn active_layer(&self) -> usize {
        self.state.active_layer
    }
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    pub fn edit_target(&self) -> EditTarget {
        EditTarget {
            document: self.document.clone(),
            revision: self.revision,
            frame: self.active_frame(),
            layer: self.active_layer(),
            selection: self.selection.clone(),
        }
    }

    pub fn matches_target(&self, target: &EditTarget) -> bool {
        target.matches(
            &self.document,
            self.revision,
            self.active_frame(),
            self.active_layer(),
            self.selection(),
        )
    }

    pub fn snapshot(&self) -> EditSnapshot {
        EditSnapshot {
            state: self.state.clone(),
            canvas: self.canvas_size(),
            target: self.edit_target(),
        }
    }

    /// A save-point identity local to this editor. Undo/redo restore it, while
    /// revision keeps advancing to invalidate stale external edit proposals.
    pub const fn content_id(&self) -> u64 {
        self.state.content_id
    }

    pub fn thumbnail(&self, index: usize, max_side: u32) -> Result<Cel, EngineError> {
        self.state.thumbnail(self.canvas_size(), index, max_side)
    }

    /// Changes the active layer without adding a document history entry.
    pub fn select_layer(&mut self, index: usize) -> Result<(), EngineError> {
        if index >= self.layers().len() {
            return Err(EngineError::InvalidLayer);
        }
        self.state.active_layer = index;
        Ok(())
    }

    /// Selection changes are transient. Their pixels and mask are captured by a Transform edit.
    pub fn set_selection(&mut self, selection: Option<Selection>) -> Result<(), EngineError> {
        if let Some(selection) = &selection {
            let len =
                validate_dimensions(selection.width(), selection.height(), selection.origin())
                    .map_err(|_| EngineError::InvalidSelection)?;
            if selection.mask().len() != len || !selection.mask().iter().any(|selected| *selected) {
                return Err(EngineError::InvalidSelection);
            }
        }
        self.selection = selection;
        Ok(())
    }

    /// Lift the selected pixels of the active cel into a clipboard patch. Returns
    /// None when nothing is selected. Unselected cells come back transparent.
    pub fn copy_selection(&self) -> Option<Clipboard> {
        let selection = self.selection.as_ref()?;
        let cel = self.cel();
        let (width, height) = (selection.width(), selection.height());
        let mut pixels = vec![[0; 4]; (width as usize) * (height as usize)];
        for (i, &selected) in selection.mask().iter().enumerate() {
            if !selected {
                continue;
            }
            let point = Point::new(
                selection.origin().x + (i as u32 % width) as i32,
                selection.origin().y + (i as u32 / width) as i32,
            );
            pixels[i] = cel.get(point).unwrap_or_default();
        }
        Some(Clipboard {
            origin: selection.origin(),
            width,
            height,
            pixels,
            mask: selection.mask().to_vec(),
        })
    }

    /// Draws visible layers bottom-to-top, clipping signed-offset pixels to the fixed canvas.
    pub fn composite(&self) -> Cel {
        composite_layers(self.layers(), self.state.canvas[0], self.state.canvas[1])
    }

    /// Applies one validated edit and records its complete effects as one undo step.
    pub fn edit(&mut self, edit: &Edit) -> Result<bool, EngineError> {
        let batch = self.prepare_batch(std::slice::from_ref(edit))?;
        self.accept_batch(batch)
    }

    /// Stage edits in order on a single copy-on-write snapshot. Each edit sees
    /// earlier frame, layer and selection changes. Any error discards all of them.
    pub fn prepare_batch(&self, edits: &[Edit]) -> Result<PreparedBatch, EngineError> {
        PreparedBatch::prepare(&self.state, self.edit_target(), edits)
    }

    /// Commit the validated preview once, provided its destination is unchanged.
    /// Stale and unchanged results preserve revision, save point and redo history.
    pub fn accept_batch(&mut self, batch: PreparedBatch) -> Result<bool, EngineError> {
        if !self.matches_target(&batch.target) {
            return Err(EngineError::StaleBatch);
        }
        let Some(bytes) = batch.history_bytes else {
            return Ok(false);
        };
        // Preparation checked revision exhaustion, and the target still matches.
        self.revision += 1;
        self.clear_redo();
        let before = std::mem::replace(&mut self.state, batch.state);
        self.state.content_id = self.revision;
        if let Some((_, after)) = &batch.selection_delta {
            self.selection = after.clone();
        }
        self.undo.push_back(Change {
            before,
            after: self.state.clone(),
            selection: batch.selection_delta,
            bytes,
        });
        self.history_bytes = self.history_bytes.saturating_add(bytes);
        while self.history_bytes > MAX_HISTORY_BYTES || self.history_len() > MAX_HISTORY_ENTRIES {
            if let Some(oldest) = self.undo.pop_front() {
                self.history_bytes = self.history_bytes.saturating_sub(oldest.bytes);
            } else {
                break;
            }
        }
        Ok(true)
    }

    /// Validates and rasterizes a complete command batch on the active layer.
    pub fn apply(&mut self, commands: &[Command]) -> Result<bool, EngineError> {
        validate_command_count(commands.len())?;
        self.edit(&Edit::Draw(commands.to_vec()))
    }

    /// Previews a batch on the active layer without changing document or history state.
    pub fn preview(&self, commands: &[Command]) -> Result<Cel, EngineError> {
        let cel = render_batch(
            self.active_layer_ref(),
            commands,
            self.selection.as_ref(),
            self.canvas_size(),
            &mut RasterWork::default(),
        )?;
        self.state.check_active_size(&cel)?;
        Ok(cel)
    }

    /// Previews any edit and returns its layer composite and resulting selection.
    pub fn preview_edit(&self, edit: &Edit) -> Result<EditPreview, EngineError> {
        let mut state = self.state.clone();
        let mut selection = self.selection.clone();
        apply_edit(&mut state, &mut selection, edit, &mut RasterWork::default())?;
        if matches!(
            edit,
            Edit::DeleteLayer | Edit::DeleteFrame | Edit::MergeDown
        ) && history_cost(&self.state, &state, std::slice::from_ref(edit), None)
            > MAX_HISTORY_BYTES
        {
            return Err(EngineError::HistoryLimit);
        }
        let canvas = composite_layers(state.layers(), state.canvas[0], state.canvas[1]);
        Ok(EditPreview {
            state,
            selection,
            canvas,
        })
    }

    pub fn undo(&mut self) -> bool {
        if self.revision == u64::MAX {
            return false;
        }
        let Some(change) = self.undo.pop_back() else {
            return false;
        };
        self.state = change.before.clone();
        if let Some((before, _)) = &change.selection {
            self.selection = before.clone();
        }
        self.revision += 1;
        self.redo.push(change);
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.revision == u64::MAX {
            return false;
        }
        let Some(change) = self.redo.pop() else {
            return false;
        };
        self.state = change.after.clone();
        if let Some((_, after)) = &change.selection {
            self.selection = after.clone();
        }
        self.revision += 1;
        self.undo.push_back(change);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn active_layer_ref(&self) -> &Layer {
        &self.layers()[self.state.active_layer]
    }

    fn clear_redo(&mut self) {
        for change in self.redo.drain(..) {
            self.history_bytes = self.history_bytes.saturating_sub(change.bytes);
        }
    }

    fn history_len(&self) -> usize {
        self.undo.len() + self.redo.len()
    }
}

// Count each distinct buffer no longer reachable from the neighboring state once.
// Duplicate frames and layers share pixel storage until first written.
fn history_cost(
    before: &DocumentState,
    after: &DocumentState,
    edits: &[Edit],
    selection: Option<&(Option<Selection>, Option<Selection>)>,
) -> usize {
    fn extra_bytes(state: &DocumentState, other: &DocumentState) -> usize {
        let mut layers: HashSet<_> = other
            .frames
            .iter()
            .map(|f| Arc::as_ptr(&f.layers))
            .collect();
        let mut pixels: HashSet<_> = other.all_layers().map(|l| Arc::as_ptr(&l.cel)).collect();
        let mut bytes = 0;
        for frame in &state.frames {
            if layers.insert(Arc::as_ptr(&frame.layers)) {
                bytes += frame.layers.capacity() * size_of::<Layer>();
                for layer in frame.layers.iter() {
                    if pixels.insert(Arc::as_ptr(&layer.cel)) {
                        bytes += layer.cel.pixels.len() * size_of::<Rgba>();
                    }
                }
            }
        }
        if !Arc::ptr_eq(&state.tags, &other.tags) {
            bytes += state.tags.len() * size_of::<Tag>()
                + state.tags.iter().map(|t| t.name.len()).sum::<usize>();
        }
        bytes
    }
    let masks = selection.map_or(0, |(a, b)| {
        a.as_ref().map_or(0, |s| s.mask().len()) + b.as_ref().map_or(0, |s| s.mask().len())
    });
    let frames = (before.frames.len() + after.frames.len()) * size_of::<TimelineFrame>();
    // A stroke can replace just one cel and its frame's layer list. Charge
    // their full size instead of walking every cel of a long animation.
    if let [edit] = edits
        && (edit.writes_pixels() || matches!(edit, Edit::SetCelOpacity(_)))
    {
        let cost = |state: &DocumentState| {
            let layers = &state.frames[state.active_frame].layers;
            let pixels = if matches!(edit, Edit::SetCelOpacity(_)) {
                0
            } else {
                layers[state.active_layer].cel.pixels.len()
            };
            layers.capacity() * size_of::<Layer>() + pixels * size_of::<Rgba>()
        };
        return cost(before).max(cost(after)) + masks + frames;
    }
    if matches!(edits, [Edit::SetDuration(_) | Edit::MoveFrame(_)]) {
        return frames;
    }
    extra_bytes(before, after).max(extra_bytes(after, before)) + masks + frames
}

#[derive(Default)]
struct RasterWork(u64);

impl RasterWork {
    fn charge(&mut self, visits: u64) -> Result<(), EngineError> {
        self.0 = self.0.saturating_add(visits);
        if self.0 > MAX_RASTER_WORK_PER_BATCH {
            return Err(EngineError::RasterWorkLimitExceeded {
                estimated: self.0,
                maximum: MAX_RASTER_WORK_PER_BATCH,
            });
        }
        Ok(())
    }
}

fn apply_edit(
    state: &mut DocumentState,
    selection: &mut Option<Selection>,
    edit: &Edit,
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    let [canvas_width, canvas_height] = state.canvas;
    let active = state.active_layer;
    let layer = &state.layers()[active];
    if layer.locked()
        && (edit.writes_pixels()
            || matches!(
                edit,
                Edit::MoveLayer(_)
                    | Edit::DeleteLayer
                    | Edit::MergeDown
                    | Edit::SetOpacity(_)
                    | Edit::SetCelOpacity(_)
                    | Edit::RenameLayer(_)
            ))
    {
        return Err(EngineError::LockedLayer);
    }
    if !layer.visible() && edit.writes_pixels() {
        return Err(EngineError::HiddenLayer);
    }
    match edit {
        Edit::Draw(commands) => {
            let cel = render_batch(layer, commands, selection.as_ref(), state.canvas, work)?;
            state.replace_active(cel)?;
        }
        Edit::DrawTiled(commands) => {
            let cel = render_tiled_batch(layer, commands, selection.as_ref(), state.canvas, work)?;
            state.replace_active(cel)?;
        }
        Edit::CopyRegion {
            from,
            to,
            width,
            height,
        } => {
            if *width == 0 || *height == 0 {
                return Err(EngineError::InvalidTransform);
            }
            work.charge(u64::from(*width) * u64::from(*height))?;
            let mut cel = layer.cel.expanded_to_canvas(state.canvas)?;
            let mut copied = Vec::with_capacity((*width as usize) * (*height as usize));
            for y in 0..*height as i32 {
                for x in 0..*width as i32 {
                    let point = Point::new(from.x + x, from.y + y);
                    copied.push(cel.get(point).unwrap_or_default());
                }
            }
            let mut wrote = false;
            for y in 0..*height as i32 {
                for x in 0..*width as i32 {
                    let point = Point::new(to.x + x, to.y + y);
                    if point.x < 0
                        || point.y < 0
                        || point.x >= canvas_width as i32
                        || point.y >= canvas_height as i32
                    {
                        continue;
                    }
                    if let Some(index) = cel.index_of(point) {
                        cel.pixels[index] = copied[(y as u32 * *width + x as u32) as usize];
                        wrote = true;
                    }
                }
            }
            if wrote {
                state.replace_active(cel)?;
            }
        }
        Edit::SetSelection(value) => {
            if let Some(mask) = value {
                let len = validate_dimensions(mask.width(), mask.height(), mask.origin())
                    .map_err(|_| EngineError::InvalidSelection)?;
                if mask.mask().len() != len || !mask.mask().iter().any(|selected| *selected) {
                    return Err(EngineError::InvalidSelection);
                }
            }
            *selection = value.clone();
        }
        Edit::ReplaceColor { from, to } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = Arc::make_mut(&mut state.active_mut().cel);
            cel.replace_color(*from, *to, selection.as_ref());
        }
        Edit::Outline(color) => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = layer
                .cel
                .outlined(*color, selection.as_ref(), state.canvas)?;
            if cel.pixels.len() > layer.cel.pixels.len() {
                work.charge(cel.pixels.len() as u64)?;
            }
            state.replace_active(cel)?;
        }
        Edit::MovePixels(delta) => {
            if selection.is_some() {
                return apply_edit(
                    state,
                    selection,
                    &Edit::Transform(Transform::Move(*delta)),
                    work,
                );
            }
            work.charge(layer.cel.pixels.len() as u64)?;
            Arc::make_mut(&mut state.active_mut().cel).translate(*delta)?;
        }
        Edit::AddLayer | Edit::DuplicateLayer => {
            if state.layers().len() >= MAX_LAYERS {
                return Err(EngineError::LayerLimit);
            }
            let duplicate = matches!(edit, Edit::DuplicateLayer);
            let additional = if duplicate {
                state
                    .frames
                    .iter()
                    .map(|frame| frame.layers[active].cel.pixels.len())
                    .sum()
            } else {
                (canvas_width as usize * canvas_height as usize).saturating_mul(state.frames.len())
            };
            if state.pixel_count().saturating_add(additional) > MAX_DOCUMENT_PIXELS {
                return Err(EngineError::LayerLimit);
            }
            let id = state.next_layer_id;
            let new = if duplicate {
                let mut copy = layer.clone();
                let info = Arc::make_mut(&mut copy.info);
                info.name = copied_layer_name(&info.name);
                info.locked = false;
                copy
            } else {
                work.charge(u64::from(canvas_width) * u64::from(canvas_height))?;
                Layer::new(
                    format!("Layer {id}"),
                    Cel::new(canvas_width, canvas_height, Point::default())?,
                )
            };
            state.next_layer_id = id.checked_add(1).ok_or(EngineError::LayerLimit)?;
            for frame in &mut state.frames {
                let layers = Arc::make_mut(&mut frame.layers);
                let mut entry = new.clone();
                if duplicate {
                    entry.cel = layers[active].cel.clone();
                    entry.cel_opacity = layers[active].cel_opacity;
                }
                layers.insert(active + 1, entry);
            }
            state.active_layer += 1;
        }
        Edit::DeleteLayer => {
            if state.layers().len() == 1 {
                return Err(EngineError::LastLayer);
            }
            for frame in &mut state.frames {
                Arc::make_mut(&mut frame.layers).remove(active);
            }
            state.active_layer = active.min(state.layers().len() - 1);
        }
        Edit::MoveLayer(target) => {
            if *target >= state.layers().len() {
                return Err(EngineError::InvalidLayer);
            }
            for frame in &mut state.frames {
                let layers = Arc::make_mut(&mut frame.layers);
                let layer = layers.remove(active);
                layers.insert(*target, layer);
            }
            state.active_layer = *target;
        }
        Edit::MergeDown => merge_frames(state, work)?,
        Edit::SetVisible(value) => state.update_layer_info(|info| info.visible = *value),
        Edit::SetLocked(value) => state.update_layer_info(|info| info.locked = *value),
        Edit::SetOpacity(value) => state.update_layer_info(|info| info.opacity = *value),
        Edit::SetBlendMode(mode) => state.update_layer_info(|info| info.blend_mode = *mode),
        Edit::SetClipped(value) => state.update_layer_info(|info| info.clipped = *value),
        Edit::AdjustColor {
            hue_degrees,
            saturation_multiplier,
        } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = layer.cel();
            let pixels = cel.pixels();
            let width = cel.width() as usize;
            let offset_x = cel.offset().x;
            let offset_y = cel.offset().y;
            let mut new_pixels = Vec::with_capacity(pixels.len());
            for (i, &pixel) in pixels.iter().enumerate() {
                if pixel[3] == 0 {
                    new_pixels.push(pixel);
                    continue;
                }
                let x = offset_x + (i % width) as i32;
                let y = offset_y + (i / width) as i32;
                if selection
                    .as_ref()
                    .is_none_or(|mask| mask.contains(Point::new(x, y)))
                {
                    new_pixels.push(adjust_hue_saturation(
                        pixel,
                        *hue_degrees,
                        *saturation_multiplier,
                    ));
                } else {
                    new_pixels.push(pixel);
                }
            }
            let new_cel = Cel::from_pixels(cel.width(), cel.height(), cel.offset(), new_pixels)?;
            state.replace_active(new_cel)?;
        }
        Edit::AdjustBrightnessContrast {
            brightness,
            contrast,
        } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = layer.cel();
            let pixels = cel.pixels();
            let width = cel.width() as usize;
            let offset_x = cel.offset().x;
            let offset_y = cel.offset().y;
            let mut new_pixels = Vec::with_capacity(pixels.len());
            for (i, &pixel) in pixels.iter().enumerate() {
                if pixel[3] == 0 {
                    new_pixels.push(pixel);
                    continue;
                }
                let x = offset_x + (i % width) as i32;
                let y = offset_y + (i / width) as i32;
                if selection
                    .as_ref()
                    .is_none_or(|mask| mask.contains(Point::new(x, y)))
                {
                    new_pixels.push(adjust_brightness_contrast(pixel, *brightness, *contrast));
                } else {
                    new_pixels.push(pixel);
                }
            }
            let new_cel = Cel::from_pixels(cel.width(), cel.height(), cel.offset(), new_pixels)?;
            state.replace_active(new_cel)?;
        }
        Edit::AdjustColorBalance { red, green, blue } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = layer.cel();
            let pixels = cel.pixels();
            let width = cel.width() as usize;
            let offset_x = cel.offset().x;
            let offset_y = cel.offset().y;
            let mut new_pixels = Vec::with_capacity(pixels.len());
            for (i, &pixel) in pixels.iter().enumerate() {
                if pixel[3] == 0 {
                    new_pixels.push(pixel);
                    continue;
                }
                let x = offset_x + (i % width) as i32;
                let y = offset_y + (i / width) as i32;
                if selection
                    .as_ref()
                    .is_none_or(|mask| mask.contains(Point::new(x, y)))
                {
                    new_pixels.push(adjust_color_balance(pixel, *red, *green, *blue));
                } else {
                    new_pixels.push(pixel);
                }
            }
            let new_cel = Cel::from_pixels(cel.width(), cel.height(), cel.offset(), new_pixels)?;
            state.replace_active(new_cel)?;
        }
        Edit::RenameLayer(name) => {
            if !valid_name(name) {
                return Err(EngineError::InvalidLayerName);
            }
            state.update_layer_info(|info| info.name.clone_from(name));
        }
        Edit::SetCelOpacity(value) => state.active_mut().cel_opacity = *value,
        Edit::AddFrame | Edit::DuplicateFrame => {
            if matches!(edit, Edit::AddFrame) {
                work.charge(u64::from(canvas_width) * u64::from(canvas_height))?;
            }
            insert_frame(state, state.canvas, matches!(edit, Edit::DuplicateFrame))?
        }
        Edit::DeleteFrame => delete_frame(state)?,
        Edit::MoveFrame(target) => {
            if *target >= state.frames.len() {
                return Err(EngineError::InvalidFrame);
            }
            let frame = state.frames.remove(state.active_frame);
            state.frames.insert(*target, frame);
            state.active_frame = *target;
        }
        Edit::SetDuration(value) => {
            validate_duration(*value)?;
            state.frames[state.active_frame].duration_ms = *value;
        }
        Edit::AddTag(tag) => {
            if state.tags.len() >= MAX_TAGS {
                return Err(EngineError::TagLimit);
            }
            tag.validate(state.frames.len())?;
            Arc::make_mut(&mut state.tags).push(tag.clone());
        }
        Edit::UpdateTag(index, tag) => {
            tag.validate(state.frames.len())?;
            *Arc::make_mut(&mut state.tags)
                .get_mut(*index)
                .ok_or(EngineError::InvalidTag)? = tag.clone();
        }
        Edit::DeleteTag(index) => {
            if *index >= state.tags.len() {
                return Err(EngineError::InvalidTag);
            }
            Arc::make_mut(&mut state.tags).remove(*index);
        }
        Edit::Transform(transform) => {
            let current = selection.as_ref().ok_or(EngineError::InvalidSelection)?;
            if matches!(transform, Transform::Move(Point { x: 0, y: 0 }))
                || matches!(transform, Transform::Resize {width, height} if (*width, *height)==(current.width(),current.height()))
            {
                return Ok(());
            }
            work.charge(current.mask().len() as u64)?;
            let (cel, moved) = current.transform(layer.cel(), *transform)?;
            work.charge(cel.pixels.len() as u64)?;
            state.replace_active(cel)?;
            *selection = Some(moved);
        }
        Edit::ClearSelectionPixels => {
            let current = selection.as_ref().ok_or(EngineError::InvalidSelection)?;
            work.charge(current.mask().len().max(layer.cel.pixels.len()) as u64)?;
            current.clear(Arc::make_mut(&mut state.active_mut().cel));
        }
        Edit::Paste { clipboard, at } => {
            work.charge(clipboard.pixels.len() as u64)?;
            let mut cel = layer.cel.expanded_to_canvas(state.canvas)?;
            let mut mask = vec![false; clipboard.mask.len()];
            let width = clipboard.width as usize;
            for (i, &selected) in clipboard.mask.iter().enumerate() {
                if !selected {
                    continue;
                }
                let point = Point::new(at.x + (i % width) as i32, at.y + (i / width) as i32);
                if point.x < 0
                    || point.y < 0
                    || point.x >= canvas_width as i32
                    || point.y >= canvas_height as i32
                {
                    continue;
                }
                if let Some(index) = cel.index_of(point) {
                    cel.pixels[index] = clipboard.pixels[i];
                    mask[i] = true;
                }
            }
            // A paste that lands entirely off canvas leaves the document alone.
            if !mask.iter().any(|selected| *selected) {
                return Ok(());
            }
            state.replace_active(cel)?;
            *selection = Selection::from_mask(*at, clipboard.width, clipboard.height, mask).ok();
        }
        Edit::Crop {
            origin,
            width,
            height,
        } => {
            let [canvas_width, canvas_height] = state.canvas;
            let inside = origin.x >= 0
                && origin.y >= 0
                && *width > 0
                && *height > 0
                && i64::from(origin.x) + i64::from(*width) <= i64::from(canvas_width)
                && i64::from(origin.y) + i64::from(*height) <= i64::from(canvas_height);
            if !inside {
                return Err(EngineError::InvalidCrop);
            }
            if *origin == Point::default() && [*width, *height] == state.canvas {
                return Ok(());
            }
            let visits: u64 = state
                .all_layers()
                .map(|layer| layer.cel.pixels.len() as u64)
                .sum();
            work.charge(visits)?;
            for frame in &mut state.frames {
                let layers = Arc::make_mut(&mut frame.layers);
                for layer in layers.iter_mut() {
                    layer.cel = Arc::new(layer.cel.cropped_to(*origin, *width, *height)?);
                }
            }
            state.canvas = [*width, *height];
            *selection = selection
                .as_ref()
                .and_then(|mask| mask.cropped(*origin, *width, *height));
        }
        Edit::Text {
            text,
            at,
            color,
            scale,
        } => {
            if text.is_empty() || *scale == 0 || *scale > 64 {
                return Err(EngineError::InvalidTransform);
            }
            let mut cel = layer.cel.expanded_to_canvas(state.canvas)?;
            let mut cursor_x = at.x;
            let mut cursor_y = at.y;
            for ch in text.chars() {
                if ch == '\n' {
                    cursor_x = at.x;
                    cursor_y += super::font::LINE_HEIGHT * *scale as i32;
                    continue;
                }
                if let Some(glyph) = super::font::glyph(ch) {
                    for (row, bits) in glyph.iter().enumerate().take(super::font::ROWS as usize) {
                        for column in 0..super::font::COLUMNS {
                            if bits & (1 << (super::font::COLUMNS - 1 - column)) == 0 {
                                continue;
                            }
                            for sy in 0..*scale as i32 {
                                for sx in 0..*scale as i32 {
                                    let x = cursor_x + column * *scale as i32 + sx;
                                    let y = cursor_y + row as i32 * *scale as i32 + sy;
                                    if x < 0
                                        || y < 0
                                        || x >= canvas_width as i32
                                        || y >= canvas_height as i32
                                    {
                                        continue;
                                    }
                                    if let Some(index) = cel.index_of(Point::new(x, y)) {
                                        cel.pixels[index] = *color;
                                    }
                                }
                            }
                        }
                    }
                }
                cursor_x += super::font::ADVANCE * *scale as i32;
            }
            state.replace_active(cel)?;
        }
        Edit::ColorSelect { at, tolerance } => {
            let cel = layer.cel.expanded_to_canvas(state.canvas)?;
            *selection = Some(Selection::color(&cel, *at, *tolerance)?);
        }
        Edit::InvertSelection => {
            let inverted = selection
                .as_ref()
                .and_then(|mask| mask.invert(state.canvas));
            *selection = inverted;
        }
        Edit::Effect(effect) => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = super::effects::apply(layer.cel(), *effect, selection.as_ref())?;
            state.replace_active(cel)?;
        }
        Edit::ResizeCanvas {
            width,
            height,
            anchor,
        } => {
            if *width == 0 || *height == 0 || *anchor > 2 {
                return Err(EngineError::InvalidCrop);
            }
            let [old_width, old_height] = state.canvas;
            if [*width, *height] == state.canvas {
                return Ok(());
            }
            let shift = |old: u32, new: u32| -> i32 {
                let delta = new as i32 - old as i32;
                match anchor {
                    0 => 0,
                    1 => delta / 2,
                    _ => delta,
                }
            };
            let (dx, dy) = (shift(old_width, *width), shift(old_height, *height));
            let visits: u64 = state
                .all_layers()
                .map(|layer| layer.cel.pixels.len() as u64)
                .sum();
            work.charge(visits)?;
            for frame in &mut state.frames {
                let layers = Arc::make_mut(&mut frame.layers);
                for layer in layers.iter_mut() {
                    let mut cel = (*layer.cel).clone();
                    cel.translate(Point::new(dx, dy))?;
                    layer.cel = Arc::new(cel);
                }
            }
            state.canvas = [*width, *height];
            *selection = selection
                .as_ref()
                .and_then(|mask| mask.translated(Point::new(dx, dy)));
        }
        Edit::ScaleCanvas { factor } => {
            if !(2..=16).contains(factor) {
                return Err(EngineError::InvalidTransform);
            }
            let [old_width, old_height] = state.canvas;
            let new_width =
                old_width
                    .checked_mul(*factor)
                    .ok_or(EngineError::InvalidDimensions {
                        width: u32::MAX,
                        height: u32::MAX,
                    })?;
            let new_height =
                old_height
                    .checked_mul(*factor)
                    .ok_or(EngineError::InvalidDimensions {
                        width: u32::MAX,
                        height: u32::MAX,
                    })?;
            let visits: u64 = state
                .all_layers()
                .map(|layer| layer.cel.pixels.len() as u64)
                .sum();
            work.charge(visits.saturating_mul(u64::from(*factor) * u64::from(*factor)))?;
            for frame in &mut state.frames {
                let layers = Arc::make_mut(&mut frame.layers);
                for layer in layers.iter_mut() {
                    layer.cel = Arc::new(layer.cel.scaled(*factor)?);
                }
            }
            state.canvas = [new_width, new_height];
            *selection = selection.as_ref().and_then(|mask| mask.scaled(*factor));
        }
    }
    Ok(())
}

fn insert_frame(
    state: &mut DocumentState,
    [width, height]: [u32; 2],
    duplicate: bool,
) -> Result<(), EngineError> {
    if state.frames.len() >= MAX_FRAMES {
        return Err(EngineError::FrameLimit);
    }
    let additional = if duplicate {
        state
            .layers()
            .iter()
            .map(|layer| layer.cel.pixels.len())
            .sum()
    } else {
        (width as usize * height as usize).saturating_mul(state.layers().len())
    };
    if state.pixel_count().saturating_add(additional) > MAX_DOCUMENT_PIXELS {
        return Err(EngineError::LayerLimit);
    }
    let mut frame = state.frames[state.active_frame].clone();
    if !duplicate {
        let blank = Arc::new(Cel::new(width, height, Point::default())?);
        for layer in Arc::make_mut(&mut frame.layers) {
            layer.cel = blank.clone();
            layer.cel_opacity = 255;
        }
    }
    let index = state.active_frame + 1;
    state.frames.insert(index, frame);
    for tag in Arc::make_mut(&mut state.tags) {
        if tag.from >= index {
            tag.from += 1;
        }
        if tag.to >= index || (duplicate && tag.to == state.active_frame) {
            tag.to += 1;
        }
    }
    state.active_frame = index;
    Ok(())
}

fn delete_frame(state: &mut DocumentState) -> Result<(), EngineError> {
    if state.frames.len() == 1 {
        return Err(EngineError::LastFrame);
    }
    let index = state.active_frame;
    state.frames.remove(index);
    Arc::make_mut(&mut state.tags).retain_mut(|tag| {
        if tag.from == index && tag.to == index {
            return false;
        }
        if tag.from > index {
            tag.from -= 1;
        }
        if tag.to >= index {
            tag.to -= 1;
        }
        true
    });
    state.active_frame = index.min(state.frames.len() - 1);
    Ok(())
}

fn merge_frames(state: &mut DocumentState, work: &mut RasterWork) -> Result<(), EngineError> {
    let active = state.active_layer;
    if active == 0 {
        return Err(EngineError::InvalidLayer);
    }
    let bottom = &state.layers()[active - 1];
    if bottom.locked() {
        return Err(EngineError::LockedLayer);
    }
    if !state.layers()[active].visible() || !bottom.visible() {
        return Err(EngineError::HiddenLayer);
    }
    let mut info = bottom.info.clone();
    Arc::make_mut(&mut info).opacity = 255;
    // Count retained layers plus the unions as they are created. A later
    // merge can shrink the document, so exclude both input columns up front.
    let mut pixels: usize = state
        .frames
        .iter()
        .map(|frame| {
            frame
                .layers
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != active && *i != active - 1)
                .map(|(_, layer)| layer.cel.pixels.len())
                .sum::<usize>()
        })
        .sum();
    for frame in &mut state.frames {
        let layers = Arc::make_mut(&mut frame.layers);
        let top = layers.remove(active);
        let bottom = &mut layers[active - 1];
        let merged = merge_cels(bottom, &top)?;
        pixels += merged.pixels.len();
        if pixels > MAX_DOCUMENT_PIXELS {
            return Err(EngineError::LayerLimit);
        }
        work.charge(merged.pixels.len() as u64)?;
        bottom.cel = Arc::new(merged);
        bottom.info = info.clone();
        bottom.cel_opacity = 255;
    }
    state.active_layer -= 1;
    Ok(())
}

fn copied_layer_name(name: &str) -> String {
    let suffix = " copy";
    let prefix = name
        .chars()
        .take(MAX_LAYER_NAME_CHARS - suffix.chars().count())
        .collect::<String>();
    format!("{prefix}{suffix}")
}

fn validate_command_count(actual: usize) -> Result<(), EngineError> {
    if actual > MAX_COMMANDS_PER_BATCH {
        return Err(EngineError::TooManyCommands {
            actual,
            maximum: MAX_COMMANDS_PER_BATCH,
        });
    }
    Ok(())
}

fn render_batch(
    layer: &Layer,
    commands: &[Command],
    selection: Option<&Selection>,
    canvas: [u32; 2],
    work: &mut RasterWork,
) -> Result<Cel, EngineError> {
    if layer.locked() {
        return Err(EngineError::LockedLayer);
    }
    if !layer.visible() {
        return Err(EngineError::HiddenLayer);
    }
    validate_command_count(commands.len())?;
    let cel = layer.cel();

    let mut expand = false;
    for command in commands {
        expand |= command.needs_expansion(cel, canvas)?;
    }
    let mut result = if expand {
        cel.expanded_to_canvas(canvas)?
    } else {
        cel.clone()
    };
    let visits = commands.iter().fold(0_u64, |sum, command| {
        sum.saturating_add(command.estimated_work(&result))
    });
    // Separate draw groups each copy the cel, even for a single dot.
    work.charge(visits.max(result.pixels.len() as u64))?;
    for &command in commands {
        render_command(&mut result, command, selection);
    }
    // A flood fill or masked stroke can use temporary padding without leaving
    // any pixels in it. Preserve the original bounds in that case.
    if expand
        && result.pixels.iter().enumerate().all(|(i, &pixel)| {
            pixel == [0; 4]
                || cel
                    .index_of(Point::new(
                        result.offset.x + (i % result.width as usize) as i32,
                        result.offset.y + (i / result.width as usize) as i32,
                    ))
                    .is_some()
        })
    {
        let start = result
            .index_of(cel.offset)
            .expect("expanded cel covers original bounds");
        let mut cropped = cel.clone();
        for (y, row) in cropped
            .pixels
            .chunks_exact_mut(cel.width as usize)
            .enumerate()
        {
            let base = start + y * result.width as usize;
            row.copy_from_slice(&result.pixels[base..base + row.len()]);
        }
        return Ok(cropped);
    }
    Ok(result)
}

/// Draw on a canvas-sized copy so wrapped strokes cannot touch off-canvas
/// pixels, then write the canvas area back into the layer's cel.
fn render_tiled_batch(
    layer: &Layer,
    commands: &[Command],
    selection: Option<&Selection>,
    canvas: [u32; 2],
    work: &mut RasterWork,
) -> Result<Cel, EngineError> {
    if layer.locked() {
        return Err(EngineError::LockedLayer);
    }
    if !layer.visible() {
        return Err(EngineError::HiddenLayer);
    }
    validate_command_count(commands.len())?;
    let cel = layer.cel();
    // Tiled strokes are allowed to cross the canvas edge, so coordinates
    // outside the canvas are expected rather than rejected.
    let [width, height] = canvas;
    let mut surface = Cel::new(width, height, Point::default())?;
    for y in 0..height {
        for x in 0..width {
            let point = Point::new(x as i32, y as i32);
            if let Some(pixel) = cel.get(point) {
                surface.pixels[(y * width + x) as usize] = pixel;
            }
        }
    }
    let visits = commands.iter().fold(0_u64, |sum, command| {
        sum.saturating_add(command.estimated_work(&surface))
    });
    work.charge(visits.max(surface.pixels.len() as u64))?;
    for &command in commands {
        render_tiled_command(&mut surface, command, selection);
    }
    let mut result = cel.expanded_to_canvas(canvas)?;
    let start = result
        .index_of(Point::default())
        .expect("expanded cel covers the canvas");
    for y in 0..height as usize {
        let row = start + y * result.width as usize;
        let source = y * width as usize;
        result.pixels[row..row + width as usize]
            .copy_from_slice(&surface.pixels[source..source + width as usize]);
    }
    Ok(result)
}

fn composite_layers(layers: &[Layer], width: u32, height: u32) -> Cel {
    let mut output =
        Cel::new(width, height, Point::default()).expect("validated canvas dimensions");
    // Alpha of the nearest unclipped layer below, used as the clip mask for
    // every clipped layer stacked on top of it.
    let mut clip: Option<Vec<u8>> = None;
    for layer in layers {
        if layer.clipped() {
            if let Some(mask) = &clip {
                blend_layer_clipped(&mut output, layer, mask);
            }
            continue;
        }
        blend_layer(&mut output, layer);
        clip = Some(layer_alpha(layer, width, height));
    }
    output
}

/// Canvas-sized alpha of one layer, zero where the layer has no pixel.
fn layer_alpha(layer: &Layer, width: u32, height: u32) -> Vec<u8> {
    if !layer.visible() {
        return vec![0u8; width as usize * height as usize];
    }
    cel_alpha_at(layer.cel(), Point::default(), width, height)
}

/// Alpha of a cel placed at `origin` in a `width` x `height` mask, zero outside.
fn cel_alpha_at(cel: &Cel, origin: Point, width: u32, height: u32) -> Vec<u8> {
    let mut alpha = vec![0u8; width as usize * height as usize];
    let dx = i64::from(cel.offset.x) - i64::from(origin.x);
    let dy = i64::from(cel.offset.y) - i64::from(origin.y);
    let x0 = dx.max(0);
    let x1 = (dx + i64::from(cel.width)).min(i64::from(width));
    let y0 = dy.max(0);
    let y1 = (dy + i64::from(cel.height)).min(i64::from(height));
    if x1 <= x0 || y1 <= y0 {
        return alpha;
    }
    for y in y0..y1 {
        let src = (y - dy) as usize * cel.width as usize + (x0 - dx) as usize;
        let dst = y as usize * width as usize + x0 as usize;
        for (out, pixel) in alpha[dst..dst + (x1 - x0) as usize]
            .iter_mut()
            .zip(&cel.pixels[src..src + (x1 - x0) as usize])
        {
            *out = pixel[3];
        }
    }
    alpha
}

/// Blend a layer whose alpha is multiplied by the clip mask of its base layer.
fn blend_layer_clipped(output: &mut Cel, layer: &Layer, mask: &[u8]) {
    let opacity = layer.combined_opacity();
    if !layer.visible() || opacity == 0 {
        return;
    }
    let mode = layer.blend_mode();
    let input = layer.cel();
    let dx = i64::from(input.offset.x) - i64::from(output.offset.x);
    let dy = i64::from(input.offset.y) - i64::from(output.offset.y);
    let x0 = dx.max(0);
    let x1 = (dx + i64::from(input.width)).min(i64::from(output.width));
    let y0 = dy.max(0);
    let y1 = (dy + i64::from(input.height)).min(i64::from(output.height));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let len = (x1 - x0) as usize;
    for y in y0..y1 {
        let start = (y - dy) as usize * input.width as usize + (x0 - dx) as usize;
        let dest = y as usize * output.width as usize + x0 as usize;
        let mask_start = y as usize * output.width as usize + x0 as usize;
        let row = &mut output.pixels[dest..dest + len];
        let mask_row = &mask[mask_start..mask_start + len];
        for ((dst, src), &clip) in row
            .iter_mut()
            .zip(&input.pixels[start..start + len])
            .zip(mask_row)
        {
            if clip == 0 {
                continue;
            }
            let mut pixel = *src;
            pixel[3] = ((u16::from(pixel[3]) * u16::from(clip) + 127) / 255) as u8;
            *dst = blend_pixel(*dst, pixel, opacity, mode);
        }
    }
}

fn blend_layer(output: &mut Cel, layer: &Layer) {
    let opacity = layer.combined_opacity();
    if !layer.visible() || opacity == 0 {
        return;
    }
    let mode = layer.blend_mode();
    let input = layer.cel();
    let dx = i64::from(input.offset.x) - i64::from(output.offset.x);
    let dy = i64::from(input.offset.y) - i64::from(output.offset.y);
    let x0 = dx.max(0);
    let x1 = (dx + i64::from(input.width)).min(i64::from(output.width));
    let y0 = dy.max(0);
    let y1 = (dy + i64::from(input.height)).min(i64::from(output.height));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let len = (x1 - x0) as usize;
    for y in y0..y1 {
        let start = (y - dy) as usize * input.width as usize + (x0 - dx) as usize;
        let dest = y as usize * output.width as usize + x0 as usize;
        let row = &mut output.pixels[dest..dest + len];
        for (dst, src) in row.iter_mut().zip(&input.pixels[start..start + len]) {
            *dst = blend_pixel(*dst, *src, opacity, mode);
        }
    }
}

/// One channel of a separable blend function, both inputs and the result in 0..=255.
fn blend_channel(backdrop: u8, source: u8, mode: BlendMode) -> u32 {
    let cb = u32::from(backdrop);
    let cs = u32::from(source);
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => cb * cs / 255,
        BlendMode::Screen => 255 - (255 - cb) * (255 - cs) / 255,
        BlendMode::Overlay => {
            if cb < 128 {
                2 * cb * cs / 255
            } else {
                255 - 2 * (255 - cb) * (255 - cs) / 255
            }
        }
        BlendMode::Darken => cb.min(cs),
        BlendMode::Lighten => cb.max(cs),
        BlendMode::ColorDodge => {
            if cs == 255 {
                255
            } else {
                (cb * 255 / (255 - cs)).min(255)
            }
        }
        BlendMode::ColorBurn => {
            if cs == 0 {
                0
            } else {
                255 - ((255 - cb) * 255 / cs).min(255)
            }
        }
        BlendMode::Difference => cb.abs_diff(cs),
        BlendMode::Exclusion => cb + cs - 2 * cb * cs / 255,
    }
}

/// Blend a straight-alpha source over a destination using a layer blend mode.
/// The source alpha is scaled by `opacity` first. Colours are mixed by the
/// blend function and the result is then composited source-over, so the output
/// alpha matches [`source_over`] for every mode.
pub fn blend_pixel(destination: Rgba, mut source: Rgba, opacity: u8, mode: BlendMode) -> Rgba {
    source[3] = ((u16::from(source[3]) * u16::from(opacity) + 127) / 255) as u8;
    let sa = u32::from(source[3]);
    if sa == 0 {
        return destination;
    }
    if mode == BlendMode::Normal {
        return source_over(destination, source, 255);
    }
    let da = u32::from(destination[3]);
    let inverse = 255 - sa;
    let alpha_numerator = sa * 255 + da * inverse;
    let out_alpha = (alpha_numerator + 127) / 255;
    let mut output = [0; 4];
    for channel in 0..3 {
        let cs = u32::from(source[channel]);
        let cb = u32::from(destination[channel]);
        let blended = blend_channel(destination[channel], source[channel], mode);
        let numerator = sa * (255 - da) * cs + sa * da * blended + inverse * da * cb;
        output[channel] = ((numerator + alpha_numerator / 2) / alpha_numerator).min(255) as u8;
    }
    output[3] = out_alpha as u8;
    output
}

/// Straight-alpha source-over compositing, scaling the source alpha by opacity.
pub fn source_over(destination: Rgba, mut source: Rgba, opacity: u8) -> Rgba {
    source[3] = ((u16::from(source[3]) * u16::from(opacity) + 127) / 255) as u8;
    let sa = u32::from(source[3]);
    let da = u32::from(destination[3]);
    if sa == 0 {
        return destination;
    }
    let inverse = 255 - sa;
    let alpha_numerator = sa * 255 + da * inverse;
    let out_alpha = (alpha_numerator + 127) / 255;
    if sa == 255 || da == 0 {
        return source;
    }
    let mut output = [0; 4];
    for channel in 0..3 {
        let numerator =
            u32::from(source[channel]) * sa * 255 + u32::from(destination[channel]) * da * inverse;
        output[channel] = ((numerator + alpha_numerator / 2) / alpha_numerator).min(255) as u8;
    }
    output[3] = out_alpha as u8;
    output
}

/// Shift hue (degrees, wraps at 360) and scale saturation on a straight-alpha
/// pixel. Fully transparent pixels are returned unchanged.
pub fn adjust_hue_saturation(pixel: Rgba, hue_degrees: i32, saturation_multiplier: f32) -> Rgba {
    let r = pixel[0] as f32 / 255.0;
    let g = pixel[1] as f32 / 255.0;
    let b = pixel[2] as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let mut h = 0.0;
    let mut s = 0.0;
    let l = (max + min) / 2.0;

    if max != min {
        let d = max - min;
        s = if l < 0.5 {
            d / (max + min)
        } else {
            d / (2.0 - max - min)
        };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
        if h < 0.0 {
            h += 360.0;
        }
    }

    h = (h + hue_degrees as f32).rem_euclid(360.0);
    s = (s * saturation_multiplier).clamp(0.0, 1.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;

    let (r2, g2, b2) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    let mut out = [0u8; 4];
    out[0] = ((r2 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    out[1] = ((g2 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    out[2] = ((b2 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    out[3] = pixel[3];
    out
}

/// Shift brightness and contrast on a straight-alpha pixel. Brightness is a
/// percentage of the channel range; contrast pivots around mid grey. Fully
/// transparent pixels are returned unchanged.
pub fn adjust_brightness_contrast(pixel: Rgba, brightness: i32, contrast: i32) -> Rgba {
    if pixel[3] == 0 {
        return pixel;
    }
    // Standard contrast factor: -100 flattens to mid grey, 0 is identity.
    let c = (contrast.clamp(-100, 100) as f32 / 100.0).clamp(-1.0, 1.0);
    let factor = if c >= 0.0 {
        1.0 / (1.0 - c).max(1e-6)
    } else {
        1.0 + c
    };
    let shift = brightness.clamp(-100, 100) as f32 / 100.0 * 255.0;
    let mut out = [0u8; 4];
    for channel in 0..3 {
        let value = pixel[channel] as f32 + shift;
        let adjusted = (value - 127.5) * factor + 127.5;
        out[channel] = adjusted.round().clamp(0.0, 255.0) as u8;
    }
    out[3] = pixel[3];
    out
}

/// Shift each colour channel independently. Each value is a percentage of the
/// channel's own range, so +100 pushes that channel to full and -100 to zero.
/// Fully transparent pixels are returned unchanged.
pub fn adjust_color_balance(pixel: Rgba, red: i32, green: i32, blue: i32) -> Rgba {
    if pixel[3] == 0 {
        return pixel;
    }
    let shift = |value: i32| (value.clamp(-100, 100) as f32 / 100.0 * 255.0).round() as i32;
    let mut out = [0u8; 4];
    for (channel, delta) in [red, green, blue].into_iter().enumerate() {
        out[channel] = (i32::from(pixel[channel]) + shift(delta)).clamp(0, 255) as u8;
    }
    out[3] = pixel[3];
    out
}

fn merge_cels(bottom: &Layer, top: &Layer) -> Result<Cel, EngineError> {
    let end = |cel: &Cel| {
        Point::new(
            cel.offset.x + (cel.width - 1) as i32,
            cel.offset.y + (cel.height - 1) as i32,
        )
    };
    let (a, b) = (bottom.cel(), top.cel());
    let origin = Point::new(a.offset.x.min(b.offset.x), a.offset.y.min(b.offset.y));
    let width = origin
        .x
        .abs_diff(end(a).x.max(end(b).x))
        .checked_add(1)
        .ok_or(EngineError::InvalidTransform)?;
    let height = origin
        .y
        .abs_diff(end(a).y.max(end(b).y))
        .checked_add(1)
        .ok_or(EngineError::InvalidTransform)?;
    let mut merged = Cel::new(width, height, origin)?;
    blend_layer(&mut merged, bottom);
    if top.clipped() {
        // The merged layer inherits the bottom layer's alpha as its clip mask.
        // The mask lives in merged-cel space, which starts at the union origin.
        let mask = cel_alpha_at(bottom.cel(), origin, width, height);
        blend_layer_clipped(&mut merged, top, &mask);
    } else {
        blend_layer(&mut merged, top);
    }
    Ok(merged)
}
