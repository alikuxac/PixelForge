use crate::{PixelForgeApp, Tool};
use eframe::egui::{self, Color32, Rect, Stroke, StrokeKind, Ui};
use pixelforge_engine::{Edit, LayerContent, Tilemap};
use pixelforge_renderer::CanvasTransform;
use std::collections::HashMap;

impl PixelForgeApp {
    pub fn paint_structured_overlay(&self, ui: &Ui, transform: CanvasTransform) {
        if !self.layer().visible() {
            return;
        }
        let clip = transform
            .rect
            .intersect(transform.clip_rect)
            .intersect(ui.clip_rect());
        if !clip.is_positive() {
            return;
        }
        let gesture_edit = self.gesture.as_ref().and_then(|gesture| gesture.edit(self));
        let edit = gesture_edit
            .as_ref()
            .or_else(|| self.structured_preview_ref());
        let content = self.layer().content();
        let scene = match edit {
            Some(Edit::SetScene3d(scene)) => Some(scene),
            _ => match content {
                LayerContent::Scene3d(scene) => Some(scene),
                _ => None,
            },
        };
        let painter = ui.painter().with_clip_rect(clip);
        let scale = transform.physical_zoom as f32 / transform.pixels_per_point;
        let pos = |x: f32, y: f32| transform.rect.min + egui::vec2(x, y) * scale;
        if let Some(scene) = scene {
            if self.tools.contains(&Tool::Shape3d)
                && let Some(shape) = scene
                    .objects
                    .iter()
                    .find(|shape| Some(shape.id) == self.selected_shape() && shape.visible)
            {
                let origin = scene.project(self.size, shape.position);
                let center = pos(origin.x as f32 + 0.5, origin.y as f32 + 0.5);
                for (axis, color) in [
                    (0, Color32::from_rgb(255, 110, 100)),
                    (1, Color32::from_rgb(130, 235, 145)),
                    (2, Color32::from_rgb(105, 175, 255)),
                ] {
                    let mut endpoint = shape.position;
                    endpoint[axis] = endpoint[axis].saturating_add(12);
                    let endpoint = scene.project(self.size, endpoint);
                    let end = pos(endpoint.x as f32 + 0.5, endpoint.y as f32 + 0.5);
                    painter.line_segment([center, end], Stroke::new(1.5, color));
                    painter.text(
                        end,
                        egui::Align2::CENTER_CENTER,
                        ["X", "Y", "Z"][axis],
                        egui::FontId::monospace(10.),
                        color,
                    );
                }
                painter.circle_stroke(center, 4., Stroke::new(1.5, Color32::WHITE));
            }
            return;
        }
        if !self.structured.overlay {
            return;
        }
        let map = match edit {
            Some(Edit::SetTilemap(map)) => map,
            _ => match content {
                LayerContent::Tilemap(map) => map,
                _ => return,
            },
        };
        let [tw, th] = map.tile_size;
        let from = (clip.min - transform.rect.min) / scale;
        let to = (clip.max - transform.rect.min) / scale;
        let column = |x: f32| {
            ((x - map.offset[0] as f32) / tw as f32)
                .floor()
                .clamp(0., map.columns as f32) as u32
        };
        let row = |y: f32| {
            ((y - map.offset[1] as f32) / th as f32)
                .floor()
                .clamp(0., map.rows as f32) as u32
        };
        let (left, right) = (
            column(from.x),
            column(to.x).saturating_add(1).min(map.columns),
        );
        let (top, bottom) = (row(from.y), row(to.y).saturating_add(1).min(map.rows));
        let grid = Stroke::new(1., Color32::from_rgba_unmultiplied(160, 205, 240, 130));
        let x = |column: u32| map.offset[0] as f32 + column as f32 * tw as f32;
        let y = |row: u32| map.offset[1] as f32 + row as f32 * th as f32;
        if tw as f32 * scale >= 4. {
            for column in (left..=right).step_by(((right - left) / 512 + 1) as usize) {
                painter.line_segment([pos(x(column), y(top)), pos(x(column), y(bottom))], grid);
            }
        }
        if th as f32 * scale >= 4. {
            for row in (top..=bottom).step_by(((bottom - top) / 512 + 1) as usize) {
                painter.line_segment([pos(x(left), y(row)), pos(x(right), y(row))], grid);
            }
        }
        if !self.tools.contains(&Tool::TileProperties)
            || tw.min(th) as f32 * scale < 12.
            || u64::from(right - left) * u64::from(bottom - top) > 1024
        {
            return;
        }
        // Sparse preview overrides keep large tilesets borrowed during painting.
        let mut terrains = HashMap::new();
        let mut cells = HashMap::new();
        match edit {
            Some(Edit::PaintTileTerrain { samples, terrain }) => {
                terrains.extend(
                    samples
                        .iter()
                        .map(|sample| ((sample.tile, sample.bit), *terrain)),
                );
            }
            Some(Edit::PaintTileCells {
                cells: samples,
                tile,
            }) => {
                cells.extend(samples.iter().map(|&cell| (cell, *tile)));
            }
            _ => (),
        }
        let hover = self.view.hover.and_then(|point| map.terrain_sample(point));
        for row in top..bottom {
            for column in left..right {
                let cell = cells
                    .get(&[column, row])
                    .copied()
                    .unwrap_or(map.cells[(row * map.columns + column) as usize]);
                let Some(cell) = cell else {
                    continue;
                };
                let Some(tile) = map.tiles.get(cell.tile as usize) else {
                    continue;
                };
                for bit in 0..9u8 {
                    if !map.terrain_mode.enables(bit) {
                        continue;
                    }
                    let bounds = terrain_bounds(map, cell, bit);
                    let rect = Rect::from_min_max(
                        pos(x(column) + bounds[0] as f32, y(row) + bounds[1] as f32),
                        pos(x(column) + bounds[2] as f32, y(row) + bounds[3] as f32),
                    );
                    if !rect.is_positive() {
                        continue;
                    }
                    let terrain = terrains
                        .get(&(cell.tile, bit))
                        .copied()
                        .unwrap_or(tile.terrain[bit as usize]);
                    if let Some(terrain) = map.terrains.get(terrain as usize) {
                        painter.rect_filled(
                            rect.shrink(0.5),
                            0,
                            Color32::from_rgba_unmultiplied(
                                terrain.color[0],
                                terrain.color[1],
                                terrain.color[2],
                                100,
                            ),
                        );
                    }
                    if hover.is_some_and(|sample| sample.tile == cell.tile && sample.bit == bit) {
                        painter.rect_stroke(
                            rect,
                            0,
                            Stroke::new(1.5, Color32::WHITE),
                            StrokeKind::Inside,
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn terrain_bounds(
    map: &Tilemap,
    cell: pixelforge_engine::TileCell,
    bit: u8,
) -> [u32; 4] {
    let [tw, th] = map.tile_size;
    let (bx, by) = (u32::from(bit % 3), u32::from(bit / 3));
    let (mut lx, mut hx) = ((bx * tw).div_ceil(3), ((bx + 1) * tw).div_ceil(3));
    let (mut ly, mut hy) = ((by * th).div_ceil(3), ((by + 1) * th).div_ceil(3));
    if cell.transpose {
        std::mem::swap(&mut lx, &mut ly);
        std::mem::swap(&mut hx, &mut hy);
    }
    if cell.flip_x {
        (lx, hx) = (tw - hx, tw - lx);
    }
    if cell.flip_y {
        (ly, hy) = (th - hy, th - ly);
    }
    [lx, ly, hx, hy]
}
