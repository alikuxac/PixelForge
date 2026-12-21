//! Lossless, editable document data shared with importers and native project storage.

use crate::{
    BlendMode, Cel, EngineError, MAX_DOCUMENT_PIXELS, MAX_DURATION_MS, MAX_FRAMES,
    MAX_LAYER_NAME_CHARS, MAX_LAYERS, MAX_TAGS, Point, validate_dimensions,
};
use std::sync::Arc;

/// Metadata common to all cels on a layer. Layers are ordered bottom to top.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LayerInfo {
    pub blend_mode: BlendMode,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
    /// When true, this layer is clipped to the alpha of the nearest unclipped
    /// layer below it: only pixels where that base layer is opaque show through.
    pub clipped: bool,
}

/// The full (possibly off-canvas) RGBA buffer and its independent opacity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameCel {
    pub cel: Arc<Cel>,
    pub opacity: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub duration_ms: u32,
    /// Exactly one cel for every layer, in the same order.
    pub cels: Vec<FrameCel>,
}

/// A named, inclusive, zero-based range of frames.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
}

/// Snapshot of the editable project, excluding transient selections and undo history.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Project {
    pub width: u32,
    pub height: u32,
    pub active_frame: usize,
    pub active_layer: usize,
    pub layers: Vec<LayerInfo>,
    pub frames: Vec<Frame>,
    pub tags: Vec<Tag>,
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= MAX_LAYER_NAME_CHARS
}

pub(super) fn validate_duration(duration_ms: u32) -> Result<(), EngineError> {
    if !(1..=MAX_DURATION_MS).contains(&duration_ms) {
        return Err(EngineError::InvalidDuration);
    }
    Ok(())
}

impl Tag {
    pub(super) fn validate(&self, frame_count: usize) -> Result<(), EngineError> {
        if self.from > self.to || self.to >= frame_count || !valid_name(&self.name) {
            return Err(EngineError::InvalidTag);
        }
        Ok(())
    }
}

impl Project {
    pub fn validate(&self) -> Result<(), EngineError> {
        validate_dimensions(self.width, self.height, Point::default())?;
        if self.layers.len() > MAX_LAYERS {
            return Err(EngineError::LayerLimit);
        }
        if self.active_layer >= self.layers.len() {
            return Err(EngineError::InvalidLayer);
        }
        if self.frames.len() > MAX_FRAMES {
            return Err(EngineError::FrameLimit);
        }
        if self.active_frame >= self.frames.len() {
            return Err(EngineError::InvalidFrame);
        }
        if self.layers.iter().any(|layer| !valid_name(&layer.name)) {
            return Err(EngineError::InvalidLayerName);
        }
        if self.tags.len() > MAX_TAGS {
            return Err(EngineError::TagLimit);
        }
        for tag in &self.tags {
            tag.validate(self.frames.len())?;
        }
        let mut pixels = 0;
        for frame in &self.frames {
            validate_duration(frame.duration_ms)?;
            if frame.cels.len() != self.layers.len() {
                return Err(EngineError::InvalidCelCount);
            }
            for entry in &frame.cels {
                pixels += entry.cel.pixels().len();
                if pixels > MAX_DOCUMENT_PIXELS {
                    return Err(EngineError::LayerLimit);
                }
            }
        }
        Ok(())
    }
}
