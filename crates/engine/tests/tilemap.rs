use pixelforge_engine::{
    Cel, Command, Edit, Editor, EngineError, LayerContent, Point, Terrain, TerrainMode,
    TerrainSample, Tile, TileCell, Tilemap,
};

fn editor() -> Editor {
    Editor::new(Cel::new(6, 6, Point::default()).unwrap())
}

fn patterned_map() -> Tilemap {
    let mut map = Tilemap::new([6, 6], [3, 3]).unwrap();
    map.tiles.push(Tile {
        pixels: (0..9).map(|i| [i * 20, 10, 20, 255]).collect(),
        terrain: [-1; 9],
        name: "Pattern".to_owned(),
    });
    map.terrains.push(Terrain {
        name: "Grass".to_owned(),
        color: [50, 200, 40, 255],
    });
    map.cells[0] = Some(TileCell::default());
    map
}

fn active_map(editor: &Editor) -> &Tilemap {
    let LayerContent::Tilemap(map) = editor.layers()[editor.active_layer()].content() else {
        panic!("expected tilemap")
    };
    map
}

#[test]
fn conversion_deduplicates_tiles_across_frames_and_preserves_visible_pixels() {
    let pixels = (0..36)
        .map(|i| [((i % 3) * 20) as u8, ((i / 6 % 3) * 20) as u8, 9, 255])
        .collect();
    let mut editor = Editor::new(Cel::from_pixels(6, 6, Point::default(), pixels).unwrap());
    editor.edit(&Edit::DuplicateFrame).unwrap();
    let before = editor.composite();
    assert!(
        editor
            .edit(&Edit::ConvertToTilemap { tile_size: [3, 3] })
            .unwrap()
    );
    assert_eq!(editor.composite(), before);
    assert_eq!(active_map(&editor).tiles.len(), 1);
    assert_eq!(active_map(&editor).cells.iter().flatten().count(), 4);
    let converted = editor.project();
    converted.validate().unwrap();
    editor.select_frame(0).unwrap();
    assert_eq!(editor.composite(), before);
    assert_eq!(active_map(&editor).tiles.len(), 1);
    assert!(editor.undo());
    assert!(editor.layers()[0].content().is_raster());
    assert!(editor.redo());
    assert_eq!(editor.project(), converted);
}

#[test]
fn terrain_only_edits_are_dirty_previewable_shared_and_undoable() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    let before = editor.project();
    let pixels = editor.composite();
    let revision = editor.revision();
    let edit = Edit::PaintTileTerrain {
        samples: vec![TerrainSample { tile: 0, bit: 2 }],
        terrain: 0,
    };
    let prepared = editor.prepare_batch(&[edit]).unwrap();
    assert!(prepared.has_changes());
    assert_eq!(prepared.composite_frame(1).unwrap(), pixels);
    assert!(editor.accept_batch(prepared).unwrap());
    assert_eq!(editor.revision(), revision + 1);
    assert_eq!(active_map(&editor).tiles[0].terrain[2], 0);
    editor.select_frame(0).unwrap();
    assert_eq!(active_map(&editor).tiles[0].terrain[2], 0);
    assert_eq!(editor.composite(), pixels);
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(editor.redo());
    assert_eq!(active_map(&editor).tiles[0].terrain[2], 0);
    assert!(
        !editor
            .edit(&Edit::PaintTileTerrain {
                samples: vec![TerrainSample { tile: 0, bit: 2 }],
                terrain: 0
            })
            .unwrap()
    );
}

#[test]
fn invalid_terrain_and_cell_batches_are_atomic() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    let before = editor.project();
    let revision = editor.revision();
    for edit in [
        Edit::PaintTileTerrain {
            samples: vec![
                TerrainSample { tile: 0, bit: 4 },
                TerrainSample { tile: 3, bit: 1 },
            ],
            terrain: 0,
        },
        Edit::PaintTileTerrain {
            samples: vec![TerrainSample { tile: 0, bit: 9 }],
            terrain: 0,
        },
        Edit::PaintTileTerrain {
            samples: vec![TerrainSample { tile: 0, bit: 1 }],
            terrain: -2,
        },
        Edit::PaintTileTerrain {
            samples: vec![TerrainSample { tile: 0, bit: 1 }],
            terrain: 1,
        },
        Edit::PaintTileCells {
            cells: vec![[1, 0], [8, 0]],
            tile: Some(TileCell::default()),
        },
        Edit::PaintTileCells {
            cells: vec![[1, 0]],
            tile: Some(TileCell {
                tile: 3,
                ..TileCell::default()
            }),
        },
    ] {
        assert_eq!(editor.edit(&edit), Err(EngineError::InvalidTilemap));
        assert_eq!(editor.project(), before);
        assert_eq!(editor.revision(), revision);
    }
}

#[test]
fn terrain_modes_reject_disabled_bits_and_erase_changes_properties() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    let mut map = patterned_map();
    map.terrain_mode = TerrainMode::Sides;
    editor.edit(&Edit::SetTilemap(map)).unwrap();
    assert_eq!(
        editor.edit(&Edit::PaintTileTerrain {
            samples: vec![TerrainSample { tile: 0, bit: 0 }],
            terrain: 0
        }),
        Err(EngineError::InvalidTilemap)
    );
    assert!(
        editor
            .edit(&Edit::PaintTileTerrain {
                samples: vec![TerrainSample { tile: 0, bit: 1 }],
                terrain: 0
            })
            .unwrap()
    );
    assert!(
        editor
            .edit(&Edit::PaintTileTerrain {
                samples: vec![TerrainSample { tile: 0, bit: 1 }],
                terrain: -1
            })
            .unwrap()
    );
    assert_eq!(active_map(&editor).tiles[0].terrain[1], -1);
}

#[test]
fn pixel_and_terrain_sampling_follow_all_cell_transforms() {
    for transpose in [false, true] {
        for flip_x in [false, true] {
            for flip_y in [false, true] {
                let mut map = patterned_map();
                map.cells[0] = Some(TileCell {
                    tile: 0,
                    flip_x,
                    flip_y,
                    transpose,
                });
                let rendered = map.render([6, 6]).unwrap();
                for y in 0..3 {
                    for x in 0..3 {
                        let (mut sx, mut sy) = (x, y);
                        if flip_x {
                            sx = 2 - sx;
                        }
                        if flip_y {
                            sy = 2 - sy;
                        }
                        if transpose {
                            std::mem::swap(&mut sx, &mut sy);
                        }
                        let point = Point::new(x, y);
                        let expected = (sy * 3 + sx) as u8;
                        assert_eq!(
                            map.terrain_sample(point),
                            Some(TerrainSample {
                                tile: 0,
                                bit: expected
                            })
                        );
                        assert_eq!(rendered.get(point).unwrap()[0], expected * 20);
                    }
                }
            }
        }
    }
}

#[test]
fn terrain_sampling_transforms_pixels_before_dividing_uneven_bands() {
    for side in [2, 7] {
        for transpose in [false, true] {
            for flip_x in [false, true] {
                for flip_y in [false, true] {
                    let mut map = Tilemap::new([side, side], [side, side]).unwrap();
                    map.tiles.push(Tile {
                        pixels: (0..side * side).map(|i| [i as u8, 20, 30, 255]).collect(),
                        terrain: [-1; 9],
                        name: "Uneven bands".to_owned(),
                    });
                    map.cells[0] = Some(TileCell {
                        tile: 0,
                        flip_x,
                        flip_y,
                        transpose,
                    });
                    let rendered = map.render([side, side]).unwrap();
                    for y in 0..side {
                        for x in 0..side {
                            let point = Point::new(x as i32, y as i32);
                            let source = u32::from(rendered.get(point).unwrap()[0]);
                            let expected =
                                ((source / side * 3 / side) * 3 + (source % side * 3 / side)) as u8;
                            assert_eq!(
                                map.terrain_sample(point),
                                Some(TerrainSample {
                                    tile: 0,
                                    bit: expected
                                }),
                                "side={side} transpose={transpose} flip_x={flip_x} flip_y={flip_y} at {point:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn terrain_sampling_respects_offsets_empty_cells_and_modes() {
    let mut map = patterned_map();
    map.offset = [2, -1];
    assert_eq!(map.cell_at(Point::new(1, 0)), None);
    assert_eq!(map.tile_at(Point::new(5, 0)), None);
    assert_eq!(
        map.terrain_sample(Point::new(2, 0)),
        Some(TerrainSample { tile: 0, bit: 3 })
    );
    map.terrain_mode = TerrainMode::Corners;
    assert_eq!(map.terrain_sample(Point::new(2, 0)), None);
    assert_eq!(
        map.terrain_sample(Point::new(2, -1)),
        Some(TerrainSample { tile: 0, bit: 0 })
    );
}

#[test]
fn raster_edits_require_explicit_rasterization_of_all_frames() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    let command = Command::Line {
        from: Point::new(0, 0),
        to: Point::new(0, 0),
        color: [1, 2, 3, 255],
    };
    assert_eq!(
        editor.preview(std::slice::from_ref(&command)),
        Err(EngineError::WrongLayerType)
    );
    assert_eq!(
        editor.apply(std::slice::from_ref(&command)),
        Err(EngineError::WrongLayerType)
    );
    let pixels = editor.composite();
    assert!(editor.edit(&Edit::RasterizeLayer).unwrap());
    assert_eq!(editor.composite(), pixels);
    assert!(editor.apply(&[command]).unwrap());
    editor.select_frame(0).unwrap();
    assert!(editor.layers()[1].content().is_raster());
    assert_eq!(editor.composite(), pixels);
}

#[test]
fn blank_frames_keep_tilesets_but_duplicate_frames_keep_cells() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    editor.edit(&Edit::AddFrame).unwrap();
    assert!(active_map(&editor).cells.iter().all(Option::is_none));
    assert_eq!(active_map(&editor).tiles.len(), 1);
    assert!(editor.cel().pixels().iter().all(|pixel| pixel[3] == 0));
    editor.select_frame(0).unwrap();
    editor.edit(&Edit::DuplicateLayer).unwrap();
    assert_eq!(active_map(&editor).cells[0], Some(TileCell::default()));
    editor.edit(&Edit::DuplicateFrame).unwrap();
    assert_eq!(active_map(&editor).cells[0], Some(TileCell::default()));
    editor.project().validate().unwrap();
}

#[test]
fn structured_layers_reject_destructive_canvas_operations_and_merge() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    let before = editor.project();
    for edit in [
        Edit::Crop {
            origin: Point::new(1, 1),
            width: 3,
            height: 3,
        },
        Edit::ResizeCanvas {
            width: 8,
            height: 8,
            anchor: 0,
        },
        Edit::ScaleCanvas { factor: 2 },
        Edit::MergeDown,
    ] {
        assert_eq!(editor.edit(&edit), Err(EngineError::WrongLayerType));
        assert_eq!(editor.project(), before);
    }
    editor.select_layer(0).unwrap();
    assert_eq!(
        editor.edit(&Edit::ScaleCanvas { factor: 2 }),
        Err(EngineError::WrongLayerType)
    );
}

#[test]
fn lock_and_visibility_guard_properties_and_cell_painting() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    let edit = Edit::PaintTileTerrain {
        samples: vec![TerrainSample { tile: 0, bit: 4 }],
        terrain: 0,
    };
    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert_eq!(editor.edit(&edit), Err(EngineError::LockedLayer));
    assert_eq!(
        editor.edit(&Edit::RasterizeLayer),
        Err(EngineError::LockedLayer)
    );
    editor.edit(&Edit::SetLocked(false)).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(editor.edit(&edit), Err(EngineError::HiddenLayer));
}

#[test]
fn projects_reject_stale_caches_and_inconsistent_layer_kinds() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    let mut project = editor.project();
    project.frames[0].cels[1].cel = std::sync::Arc::new(Cel::new(6, 6, Point::default()).unwrap());
    assert_eq!(project.validate(), Err(EngineError::WrongLayerType));
    let mut project = editor.project();
    project.frames[1].cels[1].content = std::sync::Arc::new(LayerContent::Raster);
    assert_eq!(project.validate(), Err(EngineError::WrongLayerType));
}

#[test]
fn removed_shared_tiles_cannot_leave_peer_frame_references_dangling() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    editor.edit(&Edit::AddFrame).unwrap();
    let before = editor.project();
    let mut map = active_map(&editor).clone();
    map.tiles.clear();
    assert_eq!(
        editor.edit(&Edit::SetTilemap(map)),
        Err(EngineError::InvalidTilemap)
    );
    assert_eq!(editor.project(), before);
}

#[test]
fn malformed_tilemaps_fail_without_panics_or_mutation() {
    assert_eq!(
        Tilemap::new([6, 6], [0, 3]),
        Err(EngineError::InvalidTilemap)
    );
    let mut map = patterned_map();
    map.cells.pop();
    assert_eq!(map.validate([6, 6]), Err(EngineError::InvalidTilemap));
    let mut map = patterned_map();
    map.tiles[0].pixels.pop();
    assert_eq!(map.render([6, 6]), Err(EngineError::InvalidTilemap));
    let mut map = patterned_map();
    map.tiles[0].terrain[0] = -2;
    assert_eq!(map.validate([6, 6]), Err(EngineError::InvalidTilemap));
    let mut map = Tilemap::new([6, 6], [2, 3]).unwrap();
    map.tiles.push(Tile {
        pixels: vec![[0; 4]; 6],
        terrain: [-1; 9],
        name: "Tile".to_owned(),
    });
    map.cells[0] = Some(TileCell {
        transpose: true,
        ..TileCell::default()
    });
    assert_eq!(map.validate([6, 6]), Err(EngineError::InvalidTilemap));
}

#[test]
fn shared_tileset_artwork_updates_peer_frame_caches_but_cells_stay_independent() {
    let mut editor = editor();
    editor
        .edit(&Edit::AddTilemapLayer { tile_size: [3, 3] })
        .unwrap();
    editor.edit(&Edit::SetTilemap(patterned_map())).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    editor
        .edit(&Edit::PaintTileCells {
            cells: vec![[1, 1]],
            tile: Some(TileCell::default()),
        })
        .unwrap();
    let mut map = active_map(&editor).clone();
    map.tiles[0].pixels.fill([1, 2, 3, 255]);
    editor.edit(&Edit::SetTilemap(map)).unwrap();
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some([1, 2, 3, 255]));
    editor.select_frame(0).unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some([1, 2, 3, 255]));
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some([0; 4]));
    editor.project().validate().unwrap();
}
