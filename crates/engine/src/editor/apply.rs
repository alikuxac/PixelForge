use super::color::{
    adjust_brightness_contrast, adjust_color_balance, adjust_hue_saturation, map_selected,
};
use super::frames::{copied_layer_name, delete_frame, insert_frame, merge_frames};
use super::raster::{render_batch, render_tiled_batch};
use super::structured::apply_structured;
use super::{DocumentState, Edit, Layer, RasterWork};
use crate::{
    Cel, EngineError, MAX_DOCUMENT_PIXELS, MAX_LAYERS, MAX_TAGS, Point, Selection, Transform,
    project::{valid_name, validate_duration},
    validate_dimensions,
};
use std::sync::Arc;

pub(super) fn apply_edit(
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
    if edit.writes_raster() && !layer.content.is_raster() {
        return Err(EngineError::WrongLayerType);
    }
    if matches!(
        edit,
        Edit::Crop { .. } | Edit::ResizeCanvas { .. } | Edit::ScaleCanvas { .. }
    ) {
        state.require_raster_layers()?;
    }
    match edit {
        Edit::AddScene3dLayer
        | Edit::AddTilemapLayer { .. }
        | Edit::ConvertToTilemap { .. }
        | Edit::RasterizeLayer
        | Edit::SetScene3d(_)
        | Edit::SetTilemap(_)
        | Edit::PaintTileTerrain { .. }
        | Edit::PaintTileCells { .. } => {
            apply_structured(state, edit, work)?;
        }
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
                    entry.content = layers[active].content.clone();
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
            let cel = map_selected(layer.cel(), selection.as_ref(), |pixel| {
                adjust_hue_saturation(pixel, *hue_degrees, *saturation_multiplier)
            })?;
            state.replace_active(cel)?;
        }
        Edit::AdjustBrightnessContrast {
            brightness,
            contrast,
        } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = map_selected(layer.cel(), selection.as_ref(), |pixel| {
                adjust_brightness_contrast(pixel, *brightness, *contrast)
            })?;
            state.replace_active(cel)?;
        }
        Edit::AdjustColorBalance { red, green, blue } => {
            work.charge(layer.cel.pixels.len() as u64)?;
            let cel = map_selected(layer.cel(), selection.as_ref(), |pixel| {
                adjust_color_balance(pixel, *red, *green, *blue)
            })?;
            state.replace_active(cel)?;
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
                    cursor_y += crate::font::LINE_HEIGHT * *scale as i32;
                    continue;
                }
                if let Some(glyph) = crate::font::glyph(ch) {
                    for (row, bits) in glyph.iter().enumerate().take(crate::font::ROWS as usize) {
                        for column in 0..crate::font::COLUMNS {
                            if bits & (1 << (crate::font::COLUMNS - 1 - column)) == 0 {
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
                cursor_x += crate::font::ADVANCE * *scale as i32;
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
            let cel = crate::effects::apply(layer.cel(), *effect, selection.as_ref())?;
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
