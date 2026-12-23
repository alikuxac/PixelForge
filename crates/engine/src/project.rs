use crate::{
    BlendMode, Cel, EngineError, LayerContent, MAX_DOCUMENT_PIXELS, MAX_DURATION_MS, MAX_FRAMES,
    MAX_HISTORY_BYTES, MAX_LAYER_NAME_CHARS, MAX_LAYERS, MAX_RASTER_WORK_PER_BATCH, MAX_TAGS,
    Point, validate_dimensions,
};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LayerInfo {
    pub blend_mode: BlendMode,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
    pub clipped: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameCel {
    pub cel: Arc<Cel>,
    pub opacity: u8,
    pub content: Arc<LayerContent>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub duration_ms: u32,
    pub cels: Vec<FrameCel>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
}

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
        let mut retained_bytes = 0usize;
        let mut retained_work = 0u64;
        for frame in &self.frames {
            validate_duration(frame.duration_ms)?;
            if frame.cels.len() != self.layers.len() {
                return Err(EngineError::InvalidCelCount);
            }
            for (index, entry) in frame.cels.iter().enumerate() {
                entry.content.validate([self.width, self.height])?;
                let first = &self.frames[0].cels[index].content;
                if !entry.content.same_kind(first) {
                    return Err(EngineError::WrongLayerType);
                }
                if let (LayerContent::Tilemap(a), LayerContent::Tilemap(b)) =
                    (entry.content.as_ref(), first.as_ref())
                    && !a.same_tileset(b)
                {
                    return Err(EngineError::InvalidTilemap);
                }
                retained_work = retained_work
                    .saturating_add(entry.content.estimated_work([self.width, self.height])?);
                if retained_work > MAX_RASTER_WORK_PER_BATCH {
                    return Err(EngineError::RasterWorkLimitExceeded {
                        estimated: retained_work,
                        maximum: MAX_RASTER_WORK_PER_BATCH,
                    });
                }
                retained_bytes = retained_bytes.saturating_add(entry.content.heap_bytes());
                if retained_bytes > MAX_HISTORY_BYTES {
                    return Err(EngineError::HistoryLimit);
                }
                pixels += entry.cel.pixels().len();
                if pixels > MAX_DOCUMENT_PIXELS {
                    return Err(EngineError::LayerLimit);
                }
            }
        }
        // Validate every allocation and aggregate regeneration budget before
        // rasterizing caches from an untrusted project manifest.
        for frame in &self.frames {
            for entry in &frame.cels {
                if !entry.content.is_raster()
                    && entry.content.render([self.width, self.height])? != *entry.cel
                {
                    return Err(EngineError::WrongLayerType);
                }
            }
        }
        Ok(())
    }
}
