use pixelforge_engine::{LayerContent, Tilemap};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Maximum serialized retained-layer context shared with an assistant or MCP client.
pub const MAX_STRUCTURED_CONTEXT_BYTES: usize = 64 * 1024;
const TILEMAP_CONTEXT_BYTES: usize = 32 * 1024;
const MAX_CONTEXT_CELLS: usize = 256;
const MAX_CONTEXT_TILES: usize = 16;
const MAX_CONTEXT_TERRAINS: usize = 32;
const MAX_CONTEXT_TILE_PIXELS: usize = 128;

#[cfg(test)]
mod tests;

pub const fn layer_kind(content: &LayerContent) -> &'static str {
    match content {
        LayerContent::Raster => "raster",
        LayerContent::Scene3d(_) => "scene3d",
        LayerContent::Tilemap(_) => "tilemap",
    }
}

/// Describe validated retained content after the caller has obtained artwork consent.
/// Tile and terrain IDs are the original indices, even when their lists are truncated.
pub fn structured_context(content: &LayerContent) -> Option<Value> {
    match content {
        LayerContent::Raster => None,
        LayerContent::Scene3d(scene) => {
            let value = json!({"kind":"scene3d","scene":scene,"truncated":false});
            if value.to_string().len() <= MAX_STRUCTURED_CONTEXT_BYTES {
                Some(value)
            } else {
                // Future engine limits must not silently remove the context size limit.
                Some(json!({"kind":"scene3d","objects_total":scene.objects.len(),
                    "camera":scene.camera,"truncated":true}))
            }
        }
        LayerContent::Tilemap(map) => Some(tilemap_context(map)),
    }
}

fn append(context: &mut Value, key: &str, entry: Value, remaining: &mut usize) -> bool {
    let bytes = entry.to_string().len() + 1;
    if bytes > *remaining {
        return false;
    }
    *remaining -= bytes;
    context[key]
        .as_array_mut()
        .expect("context array")
        .push(entry);
    true
}

fn tilemap_context(map: &Tilemap) -> Value {
    let mut context = json!({
        "kind":"tilemap","tile_size":map.tile_size,"columns":map.columns,"rows":map.rows,
        "offset":map.offset,"terrain_mode":map.terrain_mode,
        "tiles":[],"tiles_total":map.tiles.len(),"tiles_truncated":true,
        "cells":[],"cells_total":map.cells.len(),"cells_truncated":true,
        "terrains":[],"terrains_total":map.terrains.len(),"terrains_truncated":true,
        "truncated":true
    });
    // Reserve room for counters and flags before adding bounded samples.
    let available = TILEMAP_CONTEXT_BYTES.saturating_sub(context.to_string().len() + 256);
    let mut cell_budget = available / 4;
    let mut tile_budget = available / 2;
    let mut terrain_budget = available / 4;
    let mut tile_ids = BTreeSet::new();
    for (index, cell) in map.cells.iter().take(MAX_CONTEXT_CELLS).enumerate() {
        if !append(
            &mut context,
            "cells",
            json!({"index":index,"position":[index % map.columns as usize,index / map.columns as usize],"cell":cell}),
            &mut cell_budget,
        ) {
            break;
        }
        if let Some(cell) = cell {
            tile_ids.insert(cell.tile as usize);
        }
    }
    // Referenced tiles come first; unused tiles can still be painted by ID.
    let tile_ids = tile_ids
        .iter()
        .copied()
        .chain((0..map.tiles.len()).filter(|index| !tile_ids.contains(index)))
        .take(MAX_CONTEXT_TILES);
    let mut terrain_ids = BTreeSet::new();
    let mut pixels_truncated = false;
    for id in tile_ids {
        let Some(tile) = map.tiles.get(id) else {
            continue;
        };
        let pixels = tile
            .pixels
            .iter()
            .take(MAX_CONTEXT_TILE_PIXELS)
            .collect::<Vec<_>>();
        if !append(
            &mut context,
            "tiles",
            json!({"id":id,"name":tile.name,"terrain":tile.terrain,"pixels":pixels,
                "pixels_total":tile.pixels.len(),"pixels_truncated":pixels.len()<tile.pixels.len()}),
            &mut tile_budget,
        ) {
            break;
        }
        pixels_truncated |= pixels.len() < tile.pixels.len();
        terrain_ids.extend(
            tile.terrain
                .iter()
                .filter(|&&id| id >= 0)
                .map(|&id| id as usize),
        );
    }
    let terrain_ids = terrain_ids
        .iter()
        .copied()
        .chain((0..map.terrains.len()).filter(|index| !terrain_ids.contains(index)))
        .take(MAX_CONTEXT_TERRAINS);
    for id in terrain_ids {
        let Some(terrain) = map.terrains.get(id) else {
            continue;
        };
        if !append(
            &mut context,
            "terrains",
            json!({"id":id,"name":terrain.name,"color":terrain.color}),
            &mut terrain_budget,
        ) {
            break;
        }
    }
    let tiles_truncated = context["tiles"].as_array().unwrap().len() < map.tiles.len();
    let cells_truncated = context["cells"].as_array().unwrap().len() < map.cells.len();
    let terrains_truncated = context["terrains"].as_array().unwrap().len() < map.terrains.len();
    context["tiles_truncated"] = json!(tiles_truncated);
    context["cells_truncated"] = json!(cells_truncated);
    context["terrains_truncated"] = json!(terrains_truncated);
    context["truncated"] =
        json!(tiles_truncated || cells_truncated || terrains_truncated || pixels_truncated);
    context
}
