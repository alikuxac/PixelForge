use super::composite::merge_cels;
use super::{DocumentState, RasterWork};
use crate::{
    Cel, EngineError, LayerContent, MAX_DOCUMENT_PIXELS, MAX_FRAMES, MAX_LAYER_NAME_CHARS, Point,
};
use std::sync::Arc;

pub(super) fn insert_frame(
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
            match layer.content.as_ref() {
                LayerContent::Raster => layer.cel = blank.clone(),
                LayerContent::Scene3d(_) => {}
                LayerContent::Tilemap(tilemap) => {
                    let mut tilemap = tilemap.clone();
                    tilemap.cells.fill(None);
                    layer.cel = blank.clone();
                    layer.content = Arc::new(LayerContent::Tilemap(tilemap));
                }
            }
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

pub(super) fn delete_frame(state: &mut DocumentState) -> Result<(), EngineError> {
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

pub(super) fn merge_frames(
    state: &mut DocumentState,
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    let active = state.active_layer;
    if active == 0 {
        return Err(EngineError::InvalidLayer);
    }
    let bottom = &state.layers()[active - 1];
    if !bottom.content.is_raster() || !state.layers()[active].content.is_raster() {
        return Err(EngineError::WrongLayerType);
    }
    if bottom.locked() {
        return Err(EngineError::LockedLayer);
    }
    if !state.layers()[active].visible() || !bottom.visible() {
        return Err(EngineError::HiddenLayer);
    }
    let mut info = bottom.info.clone();
    Arc::make_mut(&mut info).opacity = 255;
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

pub(super) fn copied_layer_name(name: &str) -> String {
    let suffix = " copy";
    let prefix = name
        .chars()
        .take(MAX_LAYER_NAME_CHARS - suffix.chars().count())
        .collect::<String>();
    format!("{prefix}{suffix}")
}
