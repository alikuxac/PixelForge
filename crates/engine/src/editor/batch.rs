use super::apply::apply_edit;
use super::history_cost;
use super::{DocumentState, Edit, Layer, RasterWork, validate_command_count};
use crate::{Cel, EngineError, MAX_HISTORY_BYTES, Selection};
use std::sync::Arc;

#[derive(Debug)]
pub struct EditPreview {
    pub(super) state: DocumentState,
    pub(super) selection: Option<Selection>,
    pub(super) canvas: Cel,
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

#[derive(Clone, Debug, Eq)]
pub struct EditTarget {
    pub(super) document: Arc<()>,
    pub(super) revision: u64,
    pub(super) frame: usize,
    pub(super) layer: usize,
    pub(super) selection: Option<Selection>,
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
    pub(super) fn matches(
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

#[derive(Debug)]
pub struct EditSnapshot {
    pub(super) state: DocumentState,
    pub(super) canvas: [u32; 2],
    pub(super) target: EditTarget,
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

#[derive(Debug)]
pub struct PreparedBatch {
    pub(super) target: EditTarget,
    pub(super) canvas: [u32; 2],
    pub(super) state: DocumentState,
    pub(super) selection_delta: Option<(Option<Selection>, Option<Selection>)>,
    pub(super) history_bytes: Option<usize>,
}

impl PreparedBatch {
    pub(super) fn prepare(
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
                Edit::PaintTileTerrain { samples, .. } => samples.len().max(1),
                Edit::PaintTileCells { cells, .. } => cells.len().max(1),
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
        if edits.iter().any(Edit::changes_retained) {
            state.check_retained_budget()?;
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
