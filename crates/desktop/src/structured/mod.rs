use crate::{Document, PixelForgeApp, Tool};
use eframe::egui::{self, PointerButton, Ui};
use pixelforge_engine::{
    Edit, EditTarget, LayerContent, Point, Scene3d, TerrainSample, TileCell, Tilemap, line_points,
};
use std::collections::HashSet;

mod overlay;
mod scene;
#[cfg(test)]
mod tests;
mod tiles;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum TransformMode {
    #[default]
    Move,
    Rotate,
    Scale,
}

type TileCacheKey = (u64, usize, usize);

pub struct Structured {
    pub draft: Option<(EditTarget, Edit)>,
    selected_shape: Option<(usize, usize, u32)>,
    mode: TransformMode,
    tile_size: [u32; 2],
    tile: u32,
    terrain: i16,
    erase_terrain: bool,
    flip_x: bool,
    flip_y: bool,
    transpose: bool,
    overlay: bool,
    tile_cache: Option<(TileCacheKey, Tilemap)>,
}

impl Default for Structured {
    fn default() -> Self {
        Self {
            draft: None,
            selected_shape: None,
            mode: TransformMode::Move,
            tile_size: [8, 8],
            tile: 0,
            terrain: 0,
            erase_terrain: false,
            flip_x: false,
            flip_y: false,
            transpose: false,
            overlay: true,
            tile_cache: None,
        }
    }
}

impl Structured {
    pub fn cancel_draft(&mut self) -> bool {
        self.tile_cache = None;
        self.draft.take().is_some()
    }
}

pub struct Stroke {
    target: EditTarget,
    kind: StrokeKind,
    visited: HashSet<u64>,
    invalid: bool,
    wrap: Option<[u32; 2]>,
}

enum StrokeKind {
    Shape {
        scene: Scene3d,
        id: u32,
        mode: TransformMode,
    },
    Terrain {
        map: Tilemap,
        samples: Vec<TerrainSample>,
        terrain: i16,
    },
    Tiles {
        map: Tilemap,
        cells: Vec<[u32; 2]>,
        tile: Option<TileCell>,
    },
}

impl Stroke {
    pub fn update(&mut self, from: Point, to: Point) {
        if self.invalid || matches!(self.kind, StrokeKind::Shape { .. }) {
            return;
        }
        if from.x.abs_diff(to.x).max(from.y.abs_diff(to.y)) > 65_536 {
            self.invalid = true;
            return;
        }
        line_points(from, to, |point| {
            if self.invalid {
                return;
            }
            let point = self.wrap.map_or(point, |[width, height]| {
                Point::new(
                    point.x.rem_euclid(width as i32),
                    point.y.rem_euclid(height as i32),
                )
            });
            match &mut self.kind {
                StrokeKind::Terrain { map, samples, .. } => {
                    if let Some(sample) = map.terrain_sample(point)
                        && self
                            .visited
                            .insert((u64::from(sample.tile) << 8) | u64::from(sample.bit))
                    {
                        samples.push(sample);
                    }
                }
                StrokeKind::Tiles { map, cells, .. } => {
                    if let Some(cell) = map.cell_at(point)
                        && self
                            .visited
                            .insert((u64::from(cell[0]) << 32) | u64::from(cell[1]))
                    {
                        cells.push(cell);
                    }
                }
                StrokeKind::Shape { .. } => (),
            }
            self.invalid = self.visited.len() > pixelforge_engine::MAX_COMMANDS_PER_BATCH;
        });
    }

    pub fn exceeded_limit(&self) -> bool {
        self.invalid
    }

    pub fn edit(&self, document: &Document, anchor: Point, current: Point) -> Option<Edit> {
        if self.invalid || !document.editor.matches_target(&self.target) {
            return None;
        }
        match &self.kind {
            StrokeKind::Shape { scene, id, mode } => {
                if anchor == current {
                    return None;
                }
                let mut edited = scene.clone();
                let shape = edited.objects.iter_mut().find(|shape| shape.id == *id)?;
                let delta = Point::new(
                    current.x.saturating_sub(anchor.x),
                    current.y.saturating_sub(anchor.y),
                );
                match mode {
                    TransformMode::Move => {
                        for (position, change) in
                            shape.position.iter_mut().zip(scene.screen_delta(delta))
                        {
                            *position = position.saturating_add(change).clamp(-8192, 8192);
                        }
                    }
                    TransformMode::Rotate => {
                        shape.rotation[0] = (i64::from(shape.rotation[0]) + i64::from(delta.y) * 3)
                            .rem_euclid(360) as i16;
                        shape.rotation[1] = (i64::from(shape.rotation[1]) + i64::from(delta.x) * 3)
                            .rem_euclid(360) as i16;
                    }
                    TransformMode::Scale => {
                        let factor =
                            (100 + i64::from(delta.x) - i64::from(delta.y)).clamp(5, 2000) as u64;
                        for size in &mut shape.size {
                            *size = ((u64::from(*size) * factor + 50) / 100).clamp(1, 4096) as u32;
                        }
                    }
                }
                Some(Edit::SetScene3d(edited))
            }
            StrokeKind::Terrain {
                samples, terrain, ..
            } => (!samples.is_empty()).then(|| Edit::PaintTileTerrain {
                samples: samples.clone(),
                terrain: *terrain,
            }),
            StrokeKind::Tiles { cells, tile, .. } => {
                (!cells.is_empty()).then(|| Edit::PaintTileCells {
                    cells: cells.clone(),
                    tile: *tile,
                })
            }
        }
    }
}

impl Document {
    fn tile_cache_key(&self) -> TileCacheKey {
        (
            self.editor.revision(),
            self.editor.active_frame(),
            self.editor.active_layer(),
        )
    }

    fn selected_shape(&self) -> Option<u32> {
        self.structured
            .selected_shape
            .and_then(|(frame, layer, id)| {
                (frame == self.editor.active_frame() && layer == self.editor.active_layer())
                    .then_some(id)
            })
    }

    fn select_shape(&mut self, id: Option<u32>) {
        self.structured.selected_shape =
            id.map(|id| (self.editor.active_frame(), self.editor.active_layer(), id));
    }

    pub fn structured_preview(&self) -> Option<Edit> {
        self.structured_preview_ref().cloned()
    }

    pub fn structured_preview_ref(&self) -> Option<&Edit> {
        self.structured
            .draft
            .as_ref()
            .filter(|(target, _)| self.editor.matches_target(target))
            .map(|(_, edit)| edit)
    }

    fn preview_structured(&mut self, edit: Edit) {
        self.structured.tile_cache = None;
        if self
            .structured
            .draft
            .as_ref()
            .is_none_or(|(target, _)| !self.editor.matches_target(target))
        {
            self.structured.draft = Some((self.editor.edit_target(), edit));
        } else if let Some((_, previous)) = &mut self.structured.draft {
            *previous = edit;
        }
    }

    pub fn structured_stroke(
        &mut self,
        tool: Tool,
        button: PointerButton,
        point: Point,
    ) -> Option<Stroke> {
        if let LayerContent::Tilemap(map) = self.layer().content() {
            if tool == Tool::Pencil && map.tiles.is_empty() {
                self.status = "Add or import a tile before painting cells".into();
                return None;
            }
            if tool == Tool::TileProperties
                && map.terrains.is_empty()
                && !self.structured.erase_terrain
                && button != PointerButton::Secondary
            {
                self.status = "Add a terrain before painting tile properties".into();
                return None;
            }
        }
        let kind = match (tool, self.layer().content()) {
            (Tool::Shape3d, LayerContent::Scene3d(scene)) => {
                let scene = scene.clone();
                let id = scene.hit_test(self.size, point);
                self.select_shape(id);
                StrokeKind::Shape {
                    scene,
                    id: id?,
                    mode: self.structured.mode,
                }
            }
            (Tool::TileProperties, LayerContent::Tilemap(map)) => StrokeKind::Terrain {
                map: map.clone(),
                samples: Vec::new(),
                terrain: if self.structured.erase_terrain || button == PointerButton::Secondary {
                    -1
                } else {
                    self.structured.terrain
                },
            },
            (Tool::Pencil | Tool::Eraser, LayerContent::Tilemap(map)) => StrokeKind::Tiles {
                map: map.clone(),
                cells: Vec::new(),
                tile: (tool != Tool::Eraser).then_some(TileCell {
                    tile: self.structured.tile,
                    flip_x: self.structured.flip_x,
                    flip_y: self.structured.flip_y,
                    transpose: self.structured.transpose,
                }),
            },
            (Tool::Shape3d, _) => {
                self.status = "Create or select a 3D layer first".into();
                return None;
            }
            (Tool::TileProperties, _) => {
                self.status = "Create or convert to a tilemap layer first".into();
                return None;
            }
            _ => return None,
        };
        self.structured.cancel_draft();
        Some(Stroke {
            target: self.editor.edit_target(),
            kind,
            visited: HashSet::new(),
            invalid: false,
            wrap: self.view.tile.then_some(self.size),
        })
    }
}

impl PixelForgeApp {
    pub fn structured_tools(&mut self, ui: &mut Ui) {
        if self
            .structured
            .draft
            .as_ref()
            .is_some_and(|(target, _)| !self.editor.matches_target(target))
        {
            self.structured.cancel_draft();
        }
        if self.tools.contains(&Tool::Shape3d) {
            ui.separator();
            ui.strong("3D shape edit");
            self.scene_tools(ui);
        }
        if self.tools.contains(&Tool::TileProperties)
            || matches!(self.layer().content(), LayerContent::Tilemap(_))
        {
            ui.separator();
            ui.strong("Tile properties");
            self.tile_tools(ui);
        }
        if !matches!(self.layer().content(), LayerContent::Raster) {
            ui.separator();
            if ui.add_enabled(!self.layer().locked() && self.layer().visible(), egui::Button::new("Rasterize layer"))
                .on_hover_text("Replace retained objects or tiles with their pixels in every frame. Undo restores the retained data.").clicked() {
                self.structured.cancel_draft();
                self.apply(Edit::RasterizeLayer);
            }
        }
        if !ui.input(|input| input.pointer.any_down())
            && !ui.ctx().wants_keyboard_input()
            && let Some((target, edit)) = self.structured.draft.take()
            && self.editor.matches_target(&target)
        {
            self.structured.tile_cache = None;
            self.apply(edit);
        }
    }
}
