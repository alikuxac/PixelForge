//! Layer compositing, frame editing and document-wide history.

use super::{
    Cel, Command, EngineError, Frame, FrameCel, LayerInfo, MAX_COMMANDS_PER_BATCH,
    MAX_DOCUMENT_PIXELS, MAX_FRAMES, MAX_HISTORY_BYTES, MAX_HISTORY_ENTRIES, MAX_LAYER_NAME_CHARS,
    MAX_LAYERS, MAX_RASTER_WORK_PER_BATCH, MAX_TAGS, Point, Project, Rgba, Selection, Tag,
    Transform,
    project::{valid_name, validate_duration},
    render_command, validate_dimensions,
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
                visible: true,
                locked: false,
                opacity: 255,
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
    pub fn cel(&self) -> &Cel {
        &self.cel
    }
}

/// An atomic document edit applied to the current layer unless stated otherwise.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edit {
    Draw(Vec<Command>),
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
                | Self::ClearSelectionPixels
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
            for y in 0..height {
                let sy = sample(y, h, height);
                for x in 0..width {
                    let point = Point::new(sample(x, w, width), sy);
                    if let Some(pixel) = layer.cel.get(point) {
                        let out = &mut image.pixels[(y * width + x) as usize];
                        *out = source_over(*out, pixel, opacity);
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
        self.active_frame == other.active_frame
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
    selection: Option<(Selection, Selection)>,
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
        PreparedBatch::prepare(&self.state, self.canvas, self.target.clone(), edits)
    }
}

/// A validated, immutable result. Drop it to reject the proposal, or pass it
/// to [`Editor::accept_batch`] to commit exactly the pixels shown here.
#[derive(Debug)]
pub struct PreparedBatch {
    target: EditTarget,
    canvas: [u32; 2],
    state: DocumentState,
    selection_delta: Option<(Selection, Selection)>,
    history_bytes: Option<usize>,
}

impl PreparedBatch {
    fn prepare(
        before: &DocumentState,
        canvas: [u32; 2],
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
                Edit::Draw(commands) => commands.len().max(1),
                _ => 1,
            });
            transforms_selection |= matches!(edit, Edit::Transform(_) | Edit::MovePixels(_));
        }
        validate_command_count(count)?;

        let mut state = before.clone();
        let mut selection = target.selection.clone();
        let mut work = RasterWork::default();
        for edit in edits {
            apply_edit(&mut state, &mut selection, canvas, edit, &mut work)?;
        }
        let changed = !before.same_content(&state) || target.selection != selection;
        let selection_delta = if transforms_selection {
            target.selection.clone().zip(selection)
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
            canvas,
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
        self.selection_delta
            .as_ref()
            .map(|(_, after)| after)
            .or(self.target.selection.as_ref())
    }
}

/// Layered pixel editor with bounded, exact, document-wide snapshot history.
#[derive(Debug)]
pub struct Editor {
    // Each live editor and its outstanding requests share this allocation.
    // Moving the editor preserves its identity. Reopening a project creates a new one.
    document: Arc<()>,
    canvas_width: u32,
    canvas_height: u32,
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
        Self::from_state(
            width,
            height,
            DocumentState {
                frames: vec![TimelineFrame {
                    duration_ms: 100,
                    layers: Arc::new(vec![Layer::new("Layer 1".to_owned(), cel)]),
                }],
                active_layer: 0,
                active_frame: 0,
                tags: Arc::default(),
                next_layer_id: 2,
                content_id: 0,
            },
        )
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
        Ok(Self::from_state(
            project.width,
            project.height,
            DocumentState {
                frames,
                tags: Arc::new(project.tags),
                active_layer: project.active_layer,
                active_frame: project.active_frame,
                next_layer_id: infos.len() as u64 + 1,
                content_id: 0,
            },
        ))
    }

    fn from_state(canvas_width: u32, canvas_height: u32, state: DocumentState) -> Self {
        Self {
            document: Arc::new(()),
            canvas_width,
            canvas_height,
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
            width: self.canvas_width,
            height: self.canvas_height,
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
        [self.canvas_width, self.canvas_height]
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
    pub fn wand(&self, at: Point) -> Result<Selection, EngineError> {
        let cel = self.cel();
        if cel.covers_canvas(self.canvas_width, self.canvas_height) {
            Selection::wand(cel, at)
        } else {
            Selection::wand(&cel.expanded_to_canvas(self.canvas_size())?, at)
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

    /// Draws visible layers bottom-to-top, clipping signed-offset pixels to the fixed canvas.
    pub fn composite(&self) -> Cel {
        composite_layers(self.layers(), self.canvas_width, self.canvas_height)
    }

    /// Applies one validated edit and records its complete effects as one undo step.
    pub fn edit(&mut self, edit: &Edit) -> Result<bool, EngineError> {
        let batch = self.prepare_batch(std::slice::from_ref(edit))?;
        self.accept_batch(batch)
    }

    /// Stage edits in order on a single copy-on-write snapshot. Each edit sees
    /// earlier frame, layer and selection changes. Any error discards all of them.
    pub fn prepare_batch(&self, edits: &[Edit]) -> Result<PreparedBatch, EngineError> {
        PreparedBatch::prepare(&self.state, self.canvas_size(), self.edit_target(), edits)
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
            self.selection = Some(after.clone());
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
        apply_edit(
            &mut state,
            &mut selection,
            self.canvas_size(),
            edit,
            &mut RasterWork::default(),
        )?;
        if matches!(
            edit,
            Edit::DeleteLayer | Edit::DeleteFrame | Edit::MergeDown
        ) && history_cost(&self.state, &state, std::slice::from_ref(edit), None)
            > MAX_HISTORY_BYTES
        {
            return Err(EngineError::HistoryLimit);
        }
        let canvas = composite_layers(state.layers(), self.canvas_width, self.canvas_height);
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
            self.selection = Some(before.clone());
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
            self.selection = Some(after.clone());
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
    selection: Option<&(Selection, Selection)>,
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
    let masks = selection.map_or(0, |(a, b)| a.mask().len() + b.mask().len());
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
    canvas: [u32; 2],
    edit: &Edit,
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    let [canvas_width, canvas_height] = canvas;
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
            let cel = render_batch(layer, commands, selection.as_ref(), canvas, work)?;
            state.replace_active(cel)?;
        }
        Edit::ReplaceColor { from, to } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = Arc::make_mut(&mut state.active_mut().cel);
            cel.replace_color(*from, *to, selection.as_ref());
        }
        Edit::Outline(color) => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = layer.cel.outlined(*color, selection.as_ref(), canvas)?;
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
                    canvas,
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
            insert_frame(state, canvas, matches!(edit, Edit::DuplicateFrame))?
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

fn composite_layers(layers: &[Layer], width: u32, height: u32) -> Cel {
    let mut output =
        Cel::new(width, height, Point::default()).expect("validated canvas dimensions");
    for layer in layers {
        blend_layer(&mut output, layer);
    }
    output
}

fn blend_layer(output: &mut Cel, layer: &Layer) {
    let opacity = layer.combined_opacity();
    if !layer.visible() || opacity == 0 {
        return;
    }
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
            *dst = source_over(*dst, *src, opacity);
        }
    }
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
    blend_layer(&mut merged, top);
    Ok(merged)
}
