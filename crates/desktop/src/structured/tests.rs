use super::*;
use crate::PixelForgeApp;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, Rect};
use pixelforge_engine::{Camera3d, Primitive3d, Shape3d, Terrain, TerrainMode, Tile};

fn scene_app() -> PixelForgeApp {
    let mut app = PixelForgeApp::new([64, 64]);
    app.apply(Edit::AddScene3dLayer);
    app.apply(Edit::SetScene3d(Scene3d {
        objects: vec![Shape3d::new(
            1,
            Primitive3d::Cube,
            [64, 64],
            [200, 120, 60, 255],
        )],
        camera: Camera3d::default(),
    }));
    app.tools = [Tool::Shape3d; 2];
    app
}

fn tile_app() -> PixelForgeApp {
    let mut app = PixelForgeApp::new([18, 9]);
    app.apply(Edit::AddTilemapLayer { tile_size: [9, 9] });
    let mut map = Tilemap::new([18, 9], [9, 9]).unwrap();
    map.tiles = vec![
        Tile {
            pixels: vec![[180, 70, 30, 255]; 81],
            terrain: [-1; 9],
            name: "Brick".into(),
        },
        Tile {
            pixels: vec![[30, 160, 70, 255]; 81],
            terrain: [-1; 9],
            name: "Grass".into(),
        },
    ];
    map.terrains = vec![Terrain {
        name: "Ground".into(),
        color: [80, 170, 90, 255],
    }];
    map.cells.fill(Some(TileCell::default()));
    app.apply(Edit::SetTilemap(map));
    app.tools = [Tool::TileProperties; 2];
    app
}

fn scene_of(app: &PixelForgeApp) -> &Scene3d {
    match app.layer().content() {
        LayerContent::Scene3d(scene) => scene,
        _ => panic!("expected retained scene"),
    }
}

fn map_of(app: &PixelForgeApp) -> &Tilemap {
    match app.layer().content() {
        LayerContent::Tilemap(map) => map,
        _ => panic!("expected retained tilemap"),
    }
}

#[test]
fn scene_drag_modes_select_objects_preview_and_commit_as_one_undo_step() {
    for mode in [
        TransformMode::Move,
        TransformMode::Rotate,
        TransformMode::Scale,
    ] {
        let mut app = scene_app();
        app.structured.mode = mode;
        let before = app.editor.project();
        let revision = app.editor.revision();
        let original = scene_of(&app).clone();
        let anchor = Point::new(32, 32);
        let end = Point::new(39, 28);
        app.begin(PointerButton::Primary, anchor);
        assert_eq!(app.selected_shape(), Some(1));
        app.gesture.as_mut().unwrap().update(Some(end));
        let edit = app.gesture.as_ref().unwrap().edit(&app).unwrap();
        let Edit::SetScene3d(proposed) = &edit else {
            panic!("expected scene transform");
        };
        match mode {
            TransformMode::Move => assert_eq!(
                proposed.objects[0].position,
                original.screen_delta(Point::new(7, -4))
            ),
            TransformMode::Rotate => {
                assert_ne!(proposed.objects[0].rotation, original.objects[0].rotation)
            }
            TransformMode::Scale => {
                assert!(proposed.objects[0].size[0] > original.objects[0].size[0])
            }
        }
        let preview = app.editor.preview_edit(&edit).unwrap();
        assert_eq!(app.editor.project(), before);
        app.finish();
        assert_eq!(app.editor.revision(), revision + 1);
        assert_eq!(app.editor.composite(), *preview.composite());
        assert_eq!(scene_of(&app), proposed);
        let after = app.editor.project();
        app.history(false);
        assert_eq!(app.editor.project(), before);
        app.history(true);
        assert_eq!(app.editor.project(), after);
    }
}

#[test]
fn scene_click_selection_and_escape_cancel_leave_retained_data_unchanged() {
    let ctx = egui::Context::default();
    let mut app = scene_app();
    let before = app.editor.project();
    let revision = app.editor.revision();
    app.begin(PointerButton::Primary, Point::new(32, 32));
    app.finish();
    assert_eq!(app.selected_shape(), Some(1));
    assert_eq!(app.editor.revision(), revision);
    app.begin(PointerButton::Primary, Point::new(32, 32));
    app.gesture
        .as_mut()
        .unwrap()
        .update(Some(Point::new(40, 32)));
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert!(app.gesture.is_none());
    assert_eq!(app.editor.project(), before);
    app.begin(PointerButton::Primary, Point::new(0, 0));
    assert!(app.gesture.is_none());
    assert_eq!(app.selected_shape(), None);
    assert_eq!(app.editor.project(), before);
}

#[test]
fn structured_gestures_discard_stale_targets_and_honor_layer_locks() {
    let mut app = scene_app();
    app.begin(PointerButton::Primary, Point::new(32, 32));
    app.gesture
        .as_mut()
        .unwrap()
        .update(Some(Point::new(40, 32)));
    app.apply(Edit::RenameLayer("Renamed scene".into()));
    let changed = app.editor.project();
    assert!(app.gesture.as_ref().unwrap().edit(&app).is_none());
    app.finish();
    assert_eq!(app.editor.project(), changed);
    app.apply(Edit::SetLocked(true));
    app.begin(PointerButton::Primary, Point::new(32, 32));
    assert!(app.gesture.is_none());
    app.apply(Edit::SetLocked(false));
    app.apply(Edit::SetVisible(false));
    app.begin(PointerButton::Primary, Point::new(32, 32));
    assert!(app.gesture.is_none());
}

#[test]
fn structured_tools_report_wrong_layer_types_and_have_distinct_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([16, 16]);
    for (key, tool) in [(Key::F5, Tool::Shape3d), (Key::F6, Tool::TileProperties)] {
        app.shortcut(key, Modifiers::NONE, &ctx);
        assert_eq!(app.tools[0], tool);
        app.shortcut(key, Modifiers::SHIFT, &ctx);
        assert_eq!(app.tools[1], tool);
        app.begin(PointerButton::Primary, Point::new(8, 8));
        assert!(app.gesture.is_none());
        assert!(app.status.contains("layer first"));
    }
    assert_eq!(crate::TOOLS.len(), 25);
}

#[test]
fn terrain_paint_changes_shared_tile_metadata_and_secondary_click_erases_it() {
    let mut app = tile_app();
    let before = app.editor.project();
    let pixels = app.editor.cel().clone();
    let revision = app.editor.revision();
    app.begin(PointerButton::Primary, Point::new(4, 4));
    let edit = app.gesture.as_ref().unwrap().edit(&app).unwrap();
    let preview = app.editor.preview_edit(&edit).unwrap();
    assert_eq!(app.editor.project(), before);
    app.finish();
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(map_of(&app).tiles[0].terrain[4], 0);
    assert_eq!(app.editor.cel(), &pixels);
    assert_eq!(app.editor.composite(), *preview.composite());
    assert_eq!(
        map_of(&app).terrain_sample(Point::new(4, 4)),
        map_of(&app).terrain_sample(Point::new(13, 4))
    );
    app.begin(PointerButton::Secondary, Point::new(13, 4));
    app.finish();
    assert_eq!(map_of(&app).tiles[0].terrain[4], -1);
    app.history(false);
    assert_eq!(map_of(&app).tiles[0].terrain[4], 0);
    app.history(false);
    assert_eq!(app.editor.project(), before);
}

#[test]
fn terrain_strokes_deduplicate_repeated_instances_and_respect_terrain_mode() {
    let mut app = tile_app();
    app.begin(PointerButton::Primary, Point::new(1, 1));
    app.gesture
        .as_mut()
        .unwrap()
        .update(Some(Point::new(16, 1)));
    let edit = app.gesture.as_ref().unwrap().edit(&app).unwrap();
    let Edit::PaintTileTerrain { samples, .. } = edit else {
        panic!("expected terrain edit");
    };
    assert_eq!(samples.len(), 3);
    app.finish();
    assert_eq!(&map_of(&app).tiles[0].terrain[..3], &[0, 0, 0]);
    let mut map = map_of(&app).clone();
    map.terrain_mode = TerrainMode::Sides;
    app.apply(Edit::SetTilemap(map));
    let before = app.editor.project();
    app.begin(PointerButton::Primary, Point::new(1, 1));
    assert!(app.gesture.as_ref().unwrap().edit(&app).is_none());
    app.finish();
    assert_eq!(app.editor.project(), before);
}

#[test]
fn tilemap_pencil_and_eraser_paint_cells_with_flags_as_single_edits() {
    let mut app = tile_app();
    app.tools = [Tool::Pencil, Tool::Eraser];
    app.structured.tile = 1;
    app.structured.flip_x = true;
    app.structured.flip_y = true;
    app.structured.transpose = true;
    let before = app.editor.project();
    app.begin(PointerButton::Primary, Point::new(1, 4));
    app.gesture
        .as_mut()
        .unwrap()
        .update(Some(Point::new(16, 4)));
    app.finish();
    let expected = Some(TileCell {
        tile: 1,
        flip_x: true,
        flip_y: true,
        transpose: true,
    });
    assert!(map_of(&app).cells.iter().all(|cell| *cell == expected));
    assert!(
        app.editor
            .cel()
            .pixels()
            .iter()
            .all(|pixel| *pixel == [30, 160, 70, 255])
    );
    let painted = app.editor.project();
    app.history(false);
    assert_eq!(app.editor.project(), before);
    app.history(true);
    assert_eq!(app.editor.project(), painted);
    app.begin(PointerButton::Secondary, Point::new(1, 4));
    app.finish();
    assert_eq!(map_of(&app).cells[0], None);
    assert_eq!(map_of(&app).cells[1], expected);
    app.history(false);
    assert_eq!(app.editor.project(), painted);
}

#[test]
fn structured_settings_drafts_cancel_or_expire_before_application() {
    let ctx = egui::Context::default();
    let mut app = scene_app();
    let before = app.editor.project();
    let mut proposed = scene_of(&app).clone();
    proposed.camera.yaw += 10;
    app.preview_structured(Edit::SetScene3d(proposed.clone()));
    assert_eq!(
        app.structured_preview(),
        Some(Edit::SetScene3d(proposed.clone()))
    );
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert!(app.structured_preview().is_none());
    assert_eq!(app.editor.project(), before);
    app.preview_structured(Edit::SetScene3d(proposed));
    app.apply(Edit::RenameLayer("Changed target".into()));
    assert!(app.structured_preview().is_none());
}

fn canvas_frame(app: &mut PixelForgeApp, ctx: &egui::Context, events: Vec<Event>) {
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 400.))),
            events,
            ..Default::default()
        },
        |ctx| app.canvas(ctx, false),
    );
}

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn actual_canvas_object_drag_selects_previews_and_commits_on_release() {
    let ctx = egui::Context::default();
    let mut app = scene_app();
    app.view.fit = false;
    app.view.zoom = 4;
    canvas_frame(&mut app, &ctx, vec![]);
    canvas_frame(&mut app, &ctx, vec![]);
    let before = app.editor.project();
    let revision = app.editor.revision();
    let start = Pos2::new(302., 202.);
    let end = Pos2::new(322., 190.);
    canvas_frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(start), pointer(start, true)],
    );
    assert_eq!(app.selected_shape(), Some(1));
    canvas_frame(&mut app, &ctx, vec![Event::PointerMoved(end)]);
    assert_eq!(app.editor.project(), before);
    let proposed = app.gesture.as_ref().unwrap().edit(&app).unwrap();
    let preview = app.editor.preview_edit(&proposed).unwrap();
    canvas_frame(&mut app, &ctx, vec![pointer(end, false)]);
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(app.editor.composite(), *preview.composite());
    app.history(false);
    assert_eq!(app.editor.project(), before);
}

fn tool_panel_frame(
    app: &mut PixelForgeApp,
    ctx: &egui::Context,
    events: Vec<Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 1800.))),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::SidePanel::left("structured-test-tools")
                .exact_width(174.)
                .resizable(false)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(10, 8)))
                .show(ctx, |ui| {
                    let available = ui.max_rect();
                    app.structured_tools(ui);
                    assert!(
                        ui.min_rect().right() <= available.right() + 0.5,
                        "tool controls overflow a 174px panel: {:?} > {:?}",
                        ui.min_rect(),
                        available
                    );
                });
        },
    )
}

fn panel_label(output: &egui::FullOutput, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing tool control: {label}"))
}

fn panel_click(app: &mut PixelForgeApp, ctx: &egui::Context, label: &str) {
    let output = tool_panel_frame(app, ctx, vec![]);
    let point = panel_label(&output, label).center();
    tool_panel_frame(
        app,
        ctx,
        vec![Event::PointerMoved(point), pointer(point, true)],
    );
    tool_panel_frame(app, ctx, vec![pointer(point, false)]);
}

#[test]
fn narrow_tool_panel_creates_retained_layers_tiles_and_terrain_and_edits_shared_pixels() {
    let ctx = egui::Context::default();
    crate::panels::theme(&ctx);
    ctx.style_mut(|style| style.animation_time = 0.);
    let mut app = PixelForgeApp::new([16, 16]);
    app.tools = [Tool::Shape3d; 2];
    tool_panel_frame(&mut app, &ctx, vec![]);
    panel_click(&mut app, &ctx, "New 3D layer");
    assert!(scene_of(&app).objects.is_empty());
    panel_click(&mut app, &ctx, "Add primitive");
    panel_click(&mut app, &ctx, "Cube");
    assert_eq!(scene_of(&app).objects.len(), 1);
    assert_eq!(app.selected_shape(), Some(1));
    tool_panel_frame(&mut app, &ctx, vec![]);

    app.tools = [Tool::TileProperties; 2];
    panel_click(&mut app, &ctx, "New tilemap layer");
    assert!(map_of(&app).tiles.is_empty());
    app.colors.set(0, [230, 40, 110, 255]);
    panel_click(&mut app, &ctx, "Add color tile");
    assert_eq!(map_of(&app).tiles.len(), 1);
    assert!(
        map_of(&app).tiles[0]
            .pixels
            .iter()
            .all(|pixel| *pixel == [230, 40, 110, 255])
    );
    panel_click(&mut app, &ctx, "Add terrain");
    assert_eq!(map_of(&app).terrains.len(), 1);
    panel_click(&mut app, &ctx, "Edit tile pixels");
    for _ in 0..4 {
        tool_panel_frame(&mut app, &ctx, vec![]);
    }
    let output = tool_panel_frame(&mut app, &ctx, vec![]);
    let editor = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh)
                if mesh.calc_bounds().width() > 100. && mesh.calc_bounds().height() > 100. =>
            {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .expect("expanded shared tile pixel editor");
    app.colors.set(0, [10, 80, 220, 255]);
    let before = app.editor.project();
    let revision = app.editor.revision();
    let point = editor.center();
    tool_panel_frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(point), pointer(point, true)],
    );
    assert_eq!(app.editor.project(), before);
    assert!(app.structured_preview().is_some());
    tool_panel_frame(&mut app, &ctx, vec![pointer(point, false)]);
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(map_of(&app).tiles[0].pixels[36], [10, 80, 220, 255]);
    app.history(false);
    assert_eq!(app.editor.project(), before);
}

#[test]
fn tileset_png_import_splits_in_reading_order_and_transparently_pads_edges() {
    let pixels = (1..=9).map(|value| [value, 0, 0, 255]).collect();
    let image = pixelforge_engine::Cel::from_pixels(3, 3, Point::default(), pixels).unwrap();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    pixelforge_formats::write_png(&image, &mut file).unwrap();
    let mut map = Tilemap::new([4, 4], [2, 2]).unwrap();
    map.tiles.push(Tile {
        name: "Existing".into(),
        pixels: vec![[60; 4]; 4],
        terrain: [-1; 9],
    });
    let cells = map.cells.clone();
    let first = super::tiles::import_tiles(&mut map, file.path()).unwrap();
    assert_eq!(first, 1);
    assert_eq!(map.cells, cells);
    let red_channels: Vec<Vec<u8>> = map.tiles[1..]
        .iter()
        .map(|tile| tile.pixels.iter().map(|pixel| pixel[0]).collect())
        .collect();
    assert_eq!(
        red_channels,
        vec![
            vec![1, 2, 4, 5],
            vec![3, 0, 6, 0],
            vec![7, 8, 0, 0],
            vec![9, 0, 0, 0]
        ]
    );
    assert_eq!(map.tiles[2].pixels[1], [0; 4]);
    assert!(map.tiles.iter().all(|tile| tile.terrain == [-1; 9]));
    map.validate([4, 4]).unwrap();
}

#[test]
fn tileset_png_import_rejects_invalid_files_and_padded_pixel_budget_atomically() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut map = Tilemap::new([8, 8], [4096, 4096]).unwrap();
    let before = map.clone();
    assert!(super::tiles::import_tiles(&mut map, file.path()).is_err());
    assert_eq!(map, before);
    let image =
        pixelforge_engine::Cel::from_pixels(4097, 1, Point::default(), vec![[255; 4]; 4097])
            .unwrap();
    pixelforge_formats::write_png(&image, &file).unwrap();
    assert!(
        super::tiles::import_tiles(&mut map, file.path())
            .unwrap_err()
            .contains("pixel budget")
    );
    assert_eq!(map, before);
}

#[test]
fn actual_repeated_tilemap_canvas_drag_crosses_seam_without_painting_middle_cells() {
    for tool in [Tool::TileProperties, Tool::Pencil] {
        let ctx = egui::Context::default();
        let mut app = PixelForgeApp::new([27, 9]);
        app.apply(Edit::AddTilemapLayer { tile_size: [9, 9] });
        let mut map = map_of(&tile_app()).clone();
        map.columns = 3;
        map.cells = vec![Some(TileCell::default()); 3];
        app.apply(Edit::SetTilemap(map));
        app.tools = [tool; 2];
        app.structured.tile = 1;
        app.view.fit = false;
        app.view.zoom = 4;
        app.view.tile = true;
        canvas_frame(&mut app, &ctx, vec![]);
        canvas_frame(&mut app, &ctx, vec![]);
        let before = app.editor.project();
        let revision = app.editor.revision();
        let start = Pos2::new(352., 200.);
        let end = Pos2::new(356., 200.);
        canvas_frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(start), pointer(start, true)],
        );
        assert!(app.gesture.is_some());
        canvas_frame(&mut app, &ctx, vec![Event::PointerMoved(end)]);
        assert_eq!(app.editor.project(), before);
        canvas_frame(&mut app, &ctx, vec![pointer(end, false)]);
        assert_eq!(app.editor.revision(), revision + 1);
        let map = map_of(&app);
        if tool == Tool::Pencil {
            assert_eq!(
                map.cells
                    .iter()
                    .map(|cell| cell.unwrap().tile)
                    .collect::<Vec<_>>(),
                vec![1, 0, 1]
            );
        } else {
            assert_eq!(map.tiles[0].terrain, [-1, -1, -1, 0, -1, 0, -1, -1, -1]);
        }
        app.history(false);
        assert_eq!(app.editor.project(), before);
    }
}

#[test]
fn idle_tile_tools_preserve_cached_pixel_and_cell_allocations() {
    let ctx = egui::Context::default();
    let mut app = tile_app();
    tool_panel_frame(&mut app, &ctx, vec![]);
    let before = app.editor.project();
    let revision = app.editor.revision();
    let cached = app.structured.tile_cache.as_ref().unwrap();
    let key = cached.0;
    let pixels = cached.1.tiles[0].pixels.as_ptr();
    let cells = cached.1.cells.as_ptr();
    for _ in 0..12 {
        tool_panel_frame(&mut app, &ctx, vec![]);
        let cached = app.structured.tile_cache.as_ref().unwrap();
        assert_eq!(cached.0, key);
        assert_eq!(cached.1.tiles[0].pixels.as_ptr(), pixels);
        assert_eq!(cached.1.cells.as_ptr(), cells);
        assert!(app.structured_preview_ref().is_none());
    }
    assert_eq!(app.editor.project(), before);
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn escape_discards_cached_shared_pixel_changes_without_resurrecting_them() {
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.);
    let mut app = tile_app();
    tool_panel_frame(&mut app, &ctx, vec![]);
    panel_click(&mut app, &ctx, "Edit tile pixels");
    let output = tool_panel_frame(&mut app, &ctx, vec![]);
    let editor = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh)
                if mesh.calc_bounds().width() > 100. && mesh.calc_bounds().height() > 100. =>
            {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .unwrap();
    app.colors.set(0, [10, 80, 220, 255]);
    let before = app.editor.project();
    let revision = app.editor.revision();
    let point = editor.center();
    tool_panel_frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(point), pointer(point, true)],
    );
    assert_eq!(
        app.structured.tile_cache.as_ref().unwrap().1.tiles[0].pixels[40],
        [10, 80, 220, 255]
    );
    assert!(app.structured_preview_ref().is_some());
    assert_eq!(app.editor.project(), before);
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert!(app.structured_preview_ref().is_none());
    assert!(app.structured.tile_cache.is_none());
    let outside = Pos2::new(500., 1700.);
    tool_panel_frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(outside), pointer(outside, false)],
    );
    for _ in 0..3 {
        tool_panel_frame(&mut app, &ctx, vec![]);
        assert_eq!(
            app.structured.tile_cache.as_ref().unwrap().1.tiles[0].pixels[40],
            [180, 70, 30, 255]
        );
        assert!(app.structured_preview_ref().is_none());
        assert_eq!(app.editor.project(), before);
        assert_eq!(app.editor.revision(), revision);
    }
}

#[test]
fn terrain_overlay_bounds_exactly_invert_small_uneven_transformed_pixel_bands() {
    for size in [[2, 2], [7, 7], [2, 7], [7, 2]] {
        let mut map = Tilemap::new([size[0] * 2, size[1] * 2], size).unwrap();
        map.offset = [-3, 5];
        map.tiles.push(Tile {
            name: "Bands".into(),
            pixels: vec![[255; 4]; (size[0] * size[1]) as usize],
            terrain: [-1; 9],
        });
        for flags in 0..8 {
            let cell = TileCell {
                tile: 0,
                flip_x: flags & 1 != 0,
                flip_y: flags & 2 != 0,
                transpose: flags & 4 != 0,
            };
            if cell.transpose && size[0] != size[1] {
                continue;
            }
            map.cells.fill(Some(cell));
            for bit in 0..9 {
                let [left, top, right, bottom] = super::overlay::terrain_bounds(&map, cell, bit);
                assert!(left <= right && right <= size[0]);
                assert!(top <= bottom && bottom <= size[1]);
                for y in 0..size[1] {
                    for x in 0..size[0] {
                        let point = Point::new(
                            map.offset[0] + (size[0] + x) as i32,
                            map.offset[1] + (size[1] + y) as i32,
                        );
                        let sample = map.terrain_sample(point).unwrap();
                        let inside = (left..right).contains(&x) && (top..bottom).contains(&y);
                        assert_eq!(
                            inside,
                            sample.bit == bit,
                            "size={size:?} flags={flags} bit={bit} local=({x},{y}) bounds={:?} sample={sample:?}",
                            [left, top, right, bottom]
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn capped_structured_strokes_stop_collecting_after_the_first_invalid_sample() {
    let app = tile_app();
    let limit = pixelforge_engine::MAX_COMMANDS_PER_BATCH;
    let map = Tilemap::new([(limit + 5) as u32, 1], [1, 1]).unwrap();
    let mut stroke = Stroke {
        target: app.editor.edit_target(),
        kind: StrokeKind::Tiles {
            map,
            cells: Vec::new(),
            tile: None,
        },
        visited: HashSet::new(),
        invalid: false,
        wrap: None,
    };
    stroke.update(Point::new(0, 0), Point::new(limit as i32, 0));
    assert!(stroke.exceeded_limit());
    assert_eq!(stroke.visited.len(), limit + 1);
    let snapshot = match &stroke.kind {
        StrokeKind::Tiles { cells, .. } => {
            (cells.len(), cells.capacity(), stroke.visited.capacity())
        }
        _ => unreachable!(),
    };
    for end in [
        Point::new(limit as i32 + 4, 0),
        Point::new(i32::MAX, i32::MAX),
        Point::new(-100, -100),
    ] {
        stroke.update(Point::default(), end);
        let StrokeKind::Tiles { cells, .. } = &stroke.kind else {
            unreachable!()
        };
        assert_eq!(
            (cells.len(), cells.capacity(), stroke.visited.capacity()),
            snapshot
        );
        assert_eq!(stroke.visited.len(), limit + 1);
        assert!(stroke.edit(&app, Point::default(), end).is_none());
    }
}
