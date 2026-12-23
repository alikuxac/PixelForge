mod apply;
mod batch;
mod color;
mod composite;
mod edit;
mod frames;
mod layer;
mod raster;
mod structured;

pub use batch::{EditPreview, EditSnapshot, EditTarget, PreparedBatch};
pub use color::{adjust_brightness_contrast, adjust_color_balance, adjust_hue_saturation};
pub use composite::{blend_pixel, source_over};
pub use edit::Edit;
pub use layer::{Clipboard, Layer};

use super::{
    Cel, Command, EngineError, Frame, FrameCel, LayerInfo, MAX_COMMANDS_PER_BATCH,
    MAX_DOCUMENT_PIXELS, MAX_HISTORY_BYTES, MAX_HISTORY_ENTRIES, MAX_RASTER_WORK_PER_BATCH, Point,
    Project, Rgba, Selection, Tag, validate_dimensions,
};
use apply::apply_edit;
use composite::composite_layers;
use raster::render_batch;
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
struct TimelineFrame {
    duration_ms: u32,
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

    fn require_raster_layers(&self) -> Result<(), EngineError> {
        if self.all_layers().any(|layer| !layer.content.is_raster()) {
            return Err(EngineError::WrongLayerType);
        }
        Ok(())
    }

    fn check_retained_budget(&self) -> Result<(), EngineError> {
        let mut work = RasterWork::default();
        for layer in self.all_layers() {
            work.charge(layer.content.estimated_work(self.canvas)?)?;
        }
        let bytes = self.all_layers().fold(0usize, |bytes, layer| {
            bytes.saturating_add(layer.content.heap_bytes())
        });
        if bytes > MAX_HISTORY_BYTES {
            return Err(EngineError::HistoryLimit);
        }
        Ok(())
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

#[derive(Debug)]
pub struct Editor {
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
                        content: entry.content,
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
                            content: layer.content.clone(),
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
    pub fn wand(&self, at: Point, tolerance: u8) -> Result<Selection, EngineError> {
        let cel = self.cel();
        let canvas = self.canvas_size();
        if cel.covers_canvas(canvas[0], canvas[1]) {
            Selection::wand(cel, at, tolerance)
        } else {
            Selection::wand(&cel.expanded_to_canvas(canvas)?, at, tolerance)
        }
    }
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

    pub const fn content_id(&self) -> u64 {
        self.state.content_id
    }

    pub fn thumbnail(&self, index: usize, max_side: u32) -> Result<Cel, EngineError> {
        self.state.thumbnail(self.canvas_size(), index, max_side)
    }

    pub fn select_layer(&mut self, index: usize) -> Result<(), EngineError> {
        if index >= self.layers().len() {
            return Err(EngineError::InvalidLayer);
        }
        self.state.active_layer = index;
        Ok(())
    }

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

    pub fn composite(&self) -> Cel {
        composite_layers(self.layers(), self.state.canvas[0], self.state.canvas[1])
    }

    pub fn edit(&mut self, edit: &Edit) -> Result<bool, EngineError> {
        let batch = self.prepare_batch(std::slice::from_ref(edit))?;
        self.accept_batch(batch)
    }

    pub fn prepare_batch(&self, edits: &[Edit]) -> Result<PreparedBatch, EngineError> {
        PreparedBatch::prepare(&self.state, self.edit_target(), edits)
    }

    pub fn accept_batch(&mut self, batch: PreparedBatch) -> Result<bool, EngineError> {
        if !self.matches_target(&batch.target) {
            return Err(EngineError::StaleBatch);
        }
        let Some(bytes) = batch.history_bytes else {
            return Ok(false);
        };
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

    pub fn apply(&mut self, commands: &[Command]) -> Result<bool, EngineError> {
        validate_command_count(commands.len())?;
        self.edit(&Edit::Draw(commands.to_vec()))
    }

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

    pub fn preview_edit(&self, edit: &Edit) -> Result<EditPreview, EngineError> {
        let mut state = self.state.clone();
        let mut selection = self.selection.clone();
        apply_edit(&mut state, &mut selection, edit, &mut RasterWork::default())?;
        if edit.changes_retained() {
            state.check_retained_budget()?;
        }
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
        let mut contents: HashSet<_> = other
            .all_layers()
            .map(|l| Arc::as_ptr(&l.content))
            .collect();
        let mut bytes = 0;
        for frame in &state.frames {
            if layers.insert(Arc::as_ptr(&frame.layers)) {
                bytes += frame.layers.capacity() * size_of::<Layer>();
                for layer in frame.layers.iter() {
                    if pixels.insert(Arc::as_ptr(&layer.cel)) {
                        bytes += layer.cel.pixels.len() * size_of::<Rgba>();
                    }
                    if contents.insert(Arc::as_ptr(&layer.content)) {
                        bytes = bytes.saturating_add(layer.content.heap_bytes());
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
    if let [edit] = edits
        && (edit.writes_raster() || matches!(edit, Edit::SetCelOpacity(_)))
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

fn validate_command_count(actual: usize) -> Result<(), EngineError> {
    if actual > MAX_COMMANDS_PER_BATCH {
        return Err(EngineError::TooManyCommands {
            actual,
            maximum: MAX_COMMANDS_PER_BATCH,
        });
    }
    Ok(())
}
