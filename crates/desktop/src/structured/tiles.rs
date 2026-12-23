use crate::PixelForgeApp;
use eframe::egui::{self, Color32, Rect, Sense, Ui};
use pixelforge_engine::{Edit, LayerContent, MAX_CEL_PIXELS, Terrain, TerrainMode, Tile, Tilemap};
use std::{fs::File, io::BufReader};

impl PixelForgeApp {
    pub(super) fn tile_tools(&mut self, ui: &mut Ui) {
        let key = self.tile_cache_key();
        let cached = self
            .structured
            .tile_cache
            .take()
            .filter(|(target, _)| *target == key);
        let mut map = match cached {
            Some((_, map)) => map,
            None => match self.structured_preview_ref() {
                Some(Edit::SetTilemap(map)) => map.clone(),
                _ => match self.layer().content() {
                    LayerContent::Tilemap(map) => map.clone(),
                    _ => {
                        ui.small("Tile dimensions in pixels");
                        ui.horizontal(|ui| {
                            for value in &mut self.structured.tile_size {
                                ui.add(egui::DragValue::new(value).range(1..=256));
                            }
                        });
                        let tile_size = self.structured.tile_size;
                        if ui.button("New tilemap layer").clicked() {
                            self.apply(Edit::AddTilemapLayer { tile_size });
                        }
                        if matches!(self.layer().content(), LayerContent::Raster)
                            && ui
                                .add_enabled(
                                    !self.layer().locked() && self.layer().visible(),
                                    egui::Button::new("Convert layer to tiles"),
                                )
                                .clicked()
                        {
                            self.apply(Edit::ConvertToTilemap { tile_size });
                        }
                        return;
                    }
                },
            },
        };
        ui.small(format!(
            "{} x {} px tiles, {} x {} cells",
            map.tile_size[0], map.tile_size[1], map.columns, map.rows
        ));
        ui.small("Pencil places tiles. Eraser clears cells.");
        let enabled = !self.layer().locked() && self.layer().visible() && self.gesture.is_none();
        let mut changed = false;
        ui.add_enabled_ui(enabled, |ui| {
            let tile_pixels = map.tile_size[0] as usize * map.tile_size[1] as usize;
            if ui
                .add_enabled(
                    map.tiles
                        .len()
                        .saturating_add(1)
                        .saturating_mul(tile_pixels)
                        <= MAX_CEL_PIXELS,
                    egui::Button::new("Add color tile"),
                )
                .clicked()
            {
                self.structured.tile = map.tiles.len() as u32;
                map.tiles.push(Tile {
                    name: format!("Tile {}", map.tiles.len() + 1),
                    pixels: vec![self.colors.get(0); tile_pixels],
                    terrain: [-1; 9],
                });
                changed = true;
            }
            if ui.button("Import tiles PNG").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG tileset", &["png"])
                    .pick_file()
            {
                match import_tiles(&mut map, &path) {
                    Ok(first) => {
                        self.structured.tile = first;
                        changed = true;
                    }
                    Err(error) => self.status = error,
                }
            }
        });
        if !map.tiles.is_empty() {
            self.structured.tile = self.structured.tile.min(map.tiles.len() as u32 - 1);
            let columns = (ui.available_width() / 36.).floor().max(1.) as usize;
            let rows = map.tiles.len().div_ceil(columns);
            egui::ScrollArea::vertical()
                .id_salt("tile-picker")
                .max_height(116.)
                .show_rows(ui, 36., rows, |ui, range| {
                    for row in range {
                        ui.horizontal(|ui| {
                            for index in row * columns..((row + 1) * columns).min(map.tiles.len()) {
                                let (rect, response) =
                                    ui.allocate_exact_size(egui::vec2(32., 32.), Sense::click());
                                paint_tile(ui, rect.shrink(2.), &map.tiles[index], map.tile_size);
                                if self.structured.tile as usize == index {
                                    ui.painter().rect_stroke(
                                        rect,
                                        0,
                                        egui::Stroke::new(2., ui.visuals().selection.stroke.color),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if response
                                    .on_hover_text(format!("{} (#{index})", map.tiles[index].name))
                                    .clicked()
                                {
                                    self.structured.tile = index as u32;
                                }
                            }
                        });
                    }
                });
            ui.add_enabled_ui(enabled, |ui| {
                let tile = &mut map.tiles[self.structured.tile as usize];
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut tile.name)
                            .char_limit(128)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                ui.collapsing("Edit tile pixels", |ui| {
                    ui.small("Shared by all instances and frames.");
                    let side = ui.available_width().min(140.);
                    let extent = egui::vec2(map.tile_size[0] as f32, map.tile_size[1] as f32);
                    let size = extent * (side / extent.max_elem());
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
                    paint_tile(ui, rect, tile, map.tile_size);
                    if (response.is_pointer_button_down_on()
                        || response.clicked()
                        || response.secondary_clicked())
                        && let Some(pointer) = response
                            .interact_pointer_pos()
                            .filter(|point| rect.contains(*point))
                    {
                        let local = (pointer - rect.min) / rect.size();
                        let x = (local.x * extent.x) as u32;
                        let y = (local.y * extent.y) as u32;
                        let pixel = &mut tile.pixels[(y.min(map.tile_size[1] - 1)
                            * map.tile_size[0]
                            + x.min(map.tile_size[0] - 1))
                            as usize];
                        let color = self.colors.get(usize::from(
                            ui.input(|input| input.pointer.secondary_down())
                                || response.secondary_clicked(),
                        ));
                        changed |= *pixel != color;
                        *pixel = color;
                    }
                });
            });
        } else {
            ui.small("Add a tile or import a PNG tileset.");
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.structured.flip_x, "Flip X");
            ui.checkbox(&mut self.structured.flip_y, "Flip Y");
        });
        if map.tile_size[0] != map.tile_size[1] {
            self.structured.transpose = false;
        }
        ui.add_enabled(
            map.tile_size[0] == map.tile_size[1],
            egui::Checkbox::new(&mut self.structured.transpose, "Transpose"),
        );
        ui.separator();
        ui.small("Paint terrain on centers and edges. The secondary terrain tool erases.");
        ui.add_enabled_ui(enabled, |ui| {
            changed |= egui::ComboBox::from_id_salt("terrain-mode")
                .selected_text(match map.terrain_mode {
                    TerrainMode::CornersAndSides => "Corners + sides",
                    TerrainMode::Sides => "Sides",
                    TerrainMode::Corners => "Corners",
                })
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    let mut changed = false;
                    for (mode, label) in [
                        (TerrainMode::CornersAndSides, "Corners + sides"),
                        (TerrainMode::Sides, "Sides"),
                        (TerrainMode::Corners, "Corners"),
                    ] {
                        changed |= ui
                            .selectable_value(&mut map.terrain_mode, mode, label)
                            .changed();
                    }
                    changed
                })
                .inner
                .unwrap_or(false);
            if ui
                .add_enabled(
                    map.terrains.len() <= i16::MAX as usize,
                    egui::Button::new("Add terrain"),
                )
                .clicked()
            {
                self.structured.terrain = map.terrains.len() as i16;
                map.terrains.push(Terrain {
                    name: format!("Terrain {}", map.terrains.len() + 1),
                    color: self.colors.get(0),
                });
                changed = true;
            }
            if !map.terrains.is_empty() {
                self.structured.terrain = self
                    .structured
                    .terrain
                    .clamp(0, (map.terrains.len() - 1) as i16);
                egui::ComboBox::from_id_salt("terrain-picker")
                    .selected_text(&map.terrains[self.structured.terrain as usize].name)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (index, terrain) in map.terrains.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.structured.terrain,
                                index as i16,
                                &terrain.name,
                            );
                        }
                    });
                let terrain = &mut map.terrains[self.structured.terrain as usize];
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut terrain.name)
                            .char_limit(128)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                changed |= ui
                    .color_edit_button_srgba_unmultiplied(&mut terrain.color)
                    .changed();
            }
            ui.checkbox(&mut self.structured.erase_terrain, "Erase terrain");
            if let Some(tile) = map.tiles.get_mut(self.structured.tile as usize) {
                egui::Grid::new("tile-terrain-bits")
                    .spacing(egui::vec2(2., 2.))
                    .show(ui, |ui| {
                        for bit in 0..9 {
                            let terrain = tile.terrain[bit];
                            let color = map.terrains.get(terrain as usize).map_or(
                                Color32::from_gray(45),
                                |terrain| {
                                    Color32::from_rgba_unmultiplied(
                                        terrain.color[0],
                                        terrain.color[1],
                                        terrain.color[2],
                                        terrain.color[3],
                                    )
                                },
                            );
                            let label = if bit == 4 {
                                "C".to_owned()
                            } else {
                                bit.to_string()
                            };
                            let response = ui.add_enabled(
                                map.terrain_mode.enables(bit as u8),
                                egui::Button::new(label)
                                    .fill(color)
                                    .min_size(egui::vec2(30., 26.)),
                            );
                            if response.clicked() || response.secondary_clicked() {
                                let terrain = if self.structured.erase_terrain
                                    || response.secondary_clicked()
                                {
                                    -1
                                } else if map.terrains.is_empty() {
                                    tile.terrain[bit]
                                } else {
                                    self.structured.terrain
                                };
                                changed |= tile.terrain[bit] != terrain;
                                tile.terrain[bit] = terrain;
                            }
                            if bit % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
            }
        });
        ui.checkbox(&mut self.structured.overlay, "Terrain overlay");
        if changed {
            self.preview_structured(Edit::SetTilemap(map.clone()));
        }
        self.structured.tile_cache = Some((key, map));
    }
}

fn paint_tile(ui: &Ui, rect: Rect, tile: &Tile, size: [u32; 2]) {
    ui.painter().rect_filled(rect, 0, Color32::from_gray(55));
    let [width, height] = size.map(|dimension| dimension.min(32));
    let step = rect.size() / egui::vec2(width as f32, height as f32);
    let mut mesh = egui::Mesh::default();
    for y in 0..height {
        for x in 0..width {
            let color =
                tile.pixels[((y * size[1] / height) * size[0] + x * size[0] / width) as usize];
            if color[3] != 0 {
                mesh.add_colored_rect(
                    Rect::from_min_size(rect.min + egui::vec2(x as f32, y as f32) * step, step),
                    Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]),
                );
            }
        }
    }
    ui.painter().add(mesh);
}

pub(super) fn import_tiles(map: &mut Tilemap, path: &std::path::Path) -> Result<u32, String> {
    let image = pixelforge_formats::import_png(BufReader::new(
        File::open(path).map_err(|error| error.to_string())?,
    ))
    .map_err(|error| error.to_string())?
    .composite();
    let [tw, th] = map.tile_size;
    let columns = image.width().div_ceil(tw);
    let rows = image.height().div_ceil(th);
    let total = map.tiles.len() as u64 + u64::from(columns) * u64::from(rows);
    if total * u64::from(tw) * u64::from(th) > MAX_CEL_PIXELS as u64 {
        return Err("Tileset exceeds the pixel budget".into());
    }
    let first = map.tiles.len() as u32;
    for row in 0..rows {
        for column in 0..columns {
            let mut pixels = vec![[0; 4]; tw as usize * th as usize];
            for y in 0..th {
                for x in 0..tw {
                    let (sx, sy) = (column * tw + x, row * th + y);
                    if sx < image.width() && sy < image.height() {
                        pixels[(y * tw + x) as usize] =
                            image.pixels()[(sy * image.width() + sx) as usize];
                    }
                }
            }
            map.tiles.push(Tile {
                pixels,
                terrain: [-1; 9],
                name: format!("Tile {}", map.tiles.len() + 1),
            });
        }
    }
    Ok(first)
}
