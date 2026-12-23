use super::{DocumentState, Edit, Layer, RasterWork};
use crate::{
    Cel, EngineError, LayerContent, MAX_CEL_PIXELS, MAX_DOCUMENT_PIXELS, MAX_HISTORY_BYTES,
    MAX_LAYERS, Point, Scene3d, Tile, TileCell, Tilemap,
};
use std::collections::HashMap;
use std::sync::Arc;

pub(super) fn apply_structured(
    state: &mut DocumentState,
    edit: &Edit,
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    let active = state.active_layer;
    match edit {
        Edit::AddScene3dLayer => {
            add_layer(
                state,
                LayerContent::Scene3d(Scene3d::default()),
                "3D Layer",
                work,
            )?;
        }
        Edit::AddTilemapLayer { tile_size } => {
            add_layer(
                state,
                LayerContent::Tilemap(Tilemap::new(state.canvas, *tile_size)?),
                "Tilemap Layer",
                work,
            )?;
        }
        Edit::RasterizeLayer => {
            for frame in &mut state.frames {
                Arc::make_mut(&mut frame.layers)[active].content = Arc::new(LayerContent::Raster);
            }
        }
        Edit::SetScene3d(scene) => {
            if !matches!(
                state.layers()[active].content.as_ref(),
                LayerContent::Scene3d(_)
            ) {
                return Err(EngineError::WrongLayerType);
            }
            let content = LayerContent::Scene3d(scene.clone());
            let cel = render_content(&content, state.canvas, work)?;
            state.replace_active(cel)?;
            state.active_mut().content = Arc::new(content);
        }
        Edit::SetTilemap(tilemap) => {
            set_tilemap(state, tilemap, work)?;
        }
        Edit::ConvertToTilemap { tile_size } => {
            convert_to_tilemap(state, *tile_size, work)?;
        }
        Edit::PaintTileTerrain { samples, terrain } => {
            let LayerContent::Tilemap(current) = state.layers()[active].content.as_ref() else {
                return Err(EngineError::WrongLayerType);
            };
            if *terrain < -1 || (*terrain >= 0 && *terrain as usize >= current.terrains.len()) {
                return Err(EngineError::InvalidTilemap);
            }
            super::validate_command_count(samples.len())?;
            work.charge(samples.len() as u64)?;
            let mut tilemap = current.clone();
            for sample in samples {
                if !tilemap.terrain_mode.enables(sample.bit) {
                    return Err(EngineError::InvalidTilemap);
                }
                let tile = tilemap
                    .tiles
                    .get_mut(sample.tile as usize)
                    .ok_or(EngineError::InvalidTilemap)?;
                tile.terrain[sample.bit as usize] = *terrain;
            }
            set_tilemap(state, &tilemap, work)?;
        }
        Edit::PaintTileCells { cells, tile } => {
            let LayerContent::Tilemap(current) = state.layers()[active].content.as_ref() else {
                return Err(EngineError::WrongLayerType);
            };
            super::validate_command_count(cells.len())?;
            work.charge(cells.len() as u64)?;
            let mut tilemap = current.clone();
            for &[x, y] in cells {
                if x >= tilemap.columns || y >= tilemap.rows {
                    return Err(EngineError::InvalidTilemap);
                }
                tilemap.cells[(y * tilemap.columns + x) as usize] = *tile;
            }
            set_tilemap(state, &tilemap, work)?;
        }
        _ => unreachable!("only structured edits are routed here"),
    }
    Ok(())
}

fn render_content(
    content: &LayerContent,
    canvas: [u32; 2],
    work: &mut RasterWork,
) -> Result<Cel, EngineError> {
    work.charge(content.estimated_work(canvas)?)?;
    content.render(canvas)
}

fn add_layer(
    state: &mut DocumentState,
    content: LayerContent,
    name: &str,
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    if state.layers().len() >= MAX_LAYERS {
        return Err(EngineError::LayerLimit);
    }
    let cel = render_content(&content, state.canvas, work)?;
    if state
        .pixel_count()
        .saturating_add(cel.pixels.len().saturating_mul(state.frames.len()))
        > MAX_DOCUMENT_PIXELS
    {
        return Err(EngineError::LayerLimit);
    }
    let id = state.next_layer_id;
    state.next_layer_id = id.checked_add(1).ok_or(EngineError::LayerLimit)?;
    let mut layer = Layer::new(format!("{name} {id}"), cel);
    layer.content = Arc::new(content);
    for frame in &mut state.frames {
        Arc::make_mut(&mut frame.layers).insert(state.active_layer + 1, layer.clone());
    }
    state.active_layer += 1;
    Ok(())
}

// A tileset belongs to the layer. SetTilemap replaces the active frame's grid
// and synchronizes tile artwork, terrain definitions and mode across frames.
// Other grids retain cell indices and transforms; deleting a referenced tile
// fails validation rather than silently changing or losing their contents.
fn set_tilemap(
    state: &mut DocumentState,
    tilemap: &Tilemap,
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    let active = state.active_layer;
    if !matches!(
        state.layers()[active].content.as_ref(),
        LayerContent::Tilemap(_)
    ) {
        return Err(EngineError::WrongLayerType);
    }
    tilemap.validate(state.canvas)?;
    let tileset_bytes = tilemap.heap_bytes() - tilemap.cells.len() * size_of::<Option<TileCell>>();
    let mut retained_bytes = 0usize;
    for (index, frame) in state.frames.iter().enumerate() {
        for (layer_index, layer) in frame.layers.iter().enumerate() {
            let bytes = if layer_index != active {
                layer.content.heap_bytes()
            } else if index == state.active_frame {
                tilemap.heap_bytes()
            } else {
                let LayerContent::Tilemap(current) = layer.content.as_ref() else {
                    return Err(EngineError::WrongLayerType);
                };
                current.cells.len() * size_of::<Option<TileCell>>() + tileset_bytes
            };
            retained_bytes = retained_bytes.saturating_add(bytes);
        }
    }
    if retained_bytes > MAX_HISTORY_BYTES {
        return Err(EngineError::HistoryLimit);
    }
    let mut replacements = Vec::with_capacity(state.frames.len());
    let mut pixels = state.pixel_count();
    for (index, frame) in state.frames.iter().enumerate() {
        let previous = &frame.layers[active];
        let LayerContent::Tilemap(current) = previous.content.as_ref() else {
            return Err(EngineError::WrongLayerType);
        };
        let next = if index == state.active_frame {
            tilemap.clone()
        } else {
            let mut next = current.clone();
            next.tile_size = tilemap.tile_size;
            next.tiles.clone_from(&tilemap.tiles);
            next.terrains.clone_from(&tilemap.terrains);
            next.terrain_mode = tilemap.terrain_mode;
            next
        };
        if &next == current {
            replacements.push(None);
            continue;
        }
        next.validate(state.canvas)?;
        if next.same_image(current) {
            replacements.push(Some((
                Arc::new(LayerContent::Tilemap(next)),
                previous.cel.clone(),
            )));
            continue;
        }
        let content = LayerContent::Tilemap(next);
        let rendered = render_content(&content, state.canvas, work)?;
        pixels = pixels - previous.cel.pixels.len() + rendered.pixels.len();
        if pixels > MAX_DOCUMENT_PIXELS {
            return Err(EngineError::LayerLimit);
        }
        let cel = if rendered == *previous.cel {
            previous.cel.clone()
        } else {
            Arc::new(rendered)
        };
        replacements.push(Some((Arc::new(content), cel)));
    }
    for (frame, replacement) in state.frames.iter_mut().zip(replacements) {
        if let Some((content, cel)) = replacement {
            let layer = &mut Arc::make_mut(&mut frame.layers)[active];
            layer.content = content;
            layer.cel = cel;
        }
    }
    Ok(())
}

fn convert_to_tilemap(
    state: &mut DocumentState,
    tile_size: [u32; 2],
    work: &mut RasterWork,
) -> Result<(), EngineError> {
    let active = state.active_layer;
    if !state.layers()[active].content.is_raster() {
        return Err(EngineError::WrongLayerType);
    }
    let template = Tilemap::new(state.canvas, tile_size)?;
    let other_bytes = state
        .all_layers()
        .enumerate()
        .filter(|(index, _)| index % state.layers().len() != active)
        .map(|(_, layer)| layer.content.heap_bytes())
        .sum::<usize>();
    let base_retained_bytes = template
        .heap_bytes()
        .saturating_mul(state.frames.len())
        .saturating_add(other_bytes);
    if base_retained_bytes > MAX_HISTORY_BYTES {
        return Err(EngineError::HistoryLimit);
    }
    let [tw, th] = tile_size;
    let mut tiles = Vec::<Tile>::new();
    let mut tileset_bytes = 0usize;
    let mut known = HashMap::<Vec<crate::Rgba>, u32>::new();
    let mut maps = Vec::with_capacity(state.frames.len());
    for frame in &state.frames {
        if !frame.layers[active].content.is_raster() {
            return Err(EngineError::WrongLayerType);
        }
        let cel = frame.layers[active].cel();
        let mut map = template.clone();
        work.charge(u64::from(map.columns) * u64::from(map.rows) * u64::from(tw) * u64::from(th))?;
        for y in 0..map.rows {
            for x in 0..map.columns {
                let mut pixels = Vec::with_capacity(tw as usize * th as usize);
                for sy in 0..th {
                    for sx in 0..tw {
                        let px = u64::from(x) * u64::from(tw) + u64::from(sx);
                        let py = u64::from(y) * u64::from(th) + u64::from(sy);
                        let pixel =
                            if px < u64::from(state.canvas[0]) && py < u64::from(state.canvas[1]) {
                                cel.get(Point::new(px as i32, py as i32))
                                    .unwrap_or_default()
                            } else {
                                [0; 4]
                            };
                        pixels.push(pixel);
                    }
                }
                if pixels.iter().all(|&pixel| pixel == [0; 4]) {
                    continue;
                }
                let index = if let Some(&index) = known.get(&pixels) {
                    index
                } else {
                    if tiles
                        .len()
                        .saturating_add(1)
                        .saturating_mul(tw as usize * th as usize)
                        > MAX_CEL_PIXELS
                    {
                        return Err(EngineError::InvalidTilemap);
                    }
                    let index =
                        u32::try_from(tiles.len()).map_err(|_| EngineError::InvalidTilemap)?;
                    let name = format!("Tile {}", index + 1);
                    tileset_bytes = tileset_bytes.saturating_add(
                        pixels.len() * size_of::<crate::Rgba>() + size_of::<Tile>() + name.len(),
                    );
                    if tileset_bytes
                        .saturating_mul(state.frames.len())
                        .saturating_add(base_retained_bytes)
                        > MAX_HISTORY_BYTES
                    {
                        return Err(EngineError::HistoryLimit);
                    }
                    known.insert(pixels.clone(), index);
                    tiles.push(Tile {
                        pixels,
                        terrain: [-1; 9],
                        name,
                    });
                    index
                };
                map.cells[(y * map.columns + x) as usize] = Some(TileCell {
                    tile: index,
                    ..TileCell::default()
                });
            }
        }
        maps.push(map);
    }
    let mut pixels = state.pixel_count();
    let mut replacements = Vec::with_capacity(maps.len());
    for (frame, mut map) in state.frames.iter().zip(maps) {
        map.tiles.clone_from(&tiles);
        let content = LayerContent::Tilemap(map);
        let cel = render_content(&content, state.canvas, work)?;
        pixels = pixels - frame.layers[active].cel.pixels.len() + cel.pixels.len();
        if pixels > MAX_DOCUMENT_PIXELS {
            return Err(EngineError::LayerLimit);
        }
        replacements.push((Arc::new(content), Arc::new(cel)));
    }
    for (frame, (content, cel)) in state.frames.iter_mut().zip(replacements) {
        let layer = &mut Arc::make_mut(&mut frame.layers)[active];
        layer.content = content;
        layer.cel = cel;
    }
    Ok(())
}
