use pixelforge_engine::{
    Camera3d, Cel, Edit, Editor, LayerContent, Point, Primitive3d, Scene3d, Shape3d, Terrain,
    TerrainMode, Tile, TileCell, Tilemap,
};
use pixelforge_formats::{Result, load_pxf, save_pxf};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn save(editor: &Editor) -> Result<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    save_pxf(editor, &[[1, 2, 3, 255]], &mut bytes)?;
    Ok(bytes.into_inner())
}

fn entries(bytes: Vec<u8>) -> Result<(Value, Vec<u8>, Vec<u8>)> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    let mut text = String::new();
    archive.by_name("project.json")?.read_to_string(&mut text)?;
    let mut pixels = Vec::new();
    archive.by_name("pixels.rgba")?.read_to_end(&mut pixels)?;
    let mut tiles = Vec::new();
    if let Ok(mut entry) = archive.by_name("tiles.rgba") {
        entry.read_to_end(&mut tiles)?;
    }
    Ok((serde_json::from_str(&text)?, pixels, tiles))
}

fn archive(meta: &Value, pixels: &[u8], tiles: &[u8]) -> Result<Cursor<Vec<u8>>> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    archive.start_file("project.json", SimpleFileOptions::default())?;
    serde_json::to_writer(&mut archive, meta)?;
    archive.start_file("pixels.rgba", SimpleFileOptions::default())?;
    archive.write_all(pixels)?;
    if meta["version"] == 2 {
        archive.start_file("tiles.rgba", SimpleFileOptions::default())?;
        archive.write_all(tiles)?;
    }
    Ok(archive.finish()?)
}

fn tilemap() -> Tilemap {
    let mut map = Tilemap::new([8, 8], [2, 2]).unwrap();
    map.tiles.push(Tile {
        name: "Grass".into(),
        pixels: vec![[32, 160, 48, 255]; 4],
        terrain: [0; 9],
    });
    map.terrains.push(Terrain {
        name: "Ground".into(),
        color: [64, 192, 80, 255],
    });
    map.terrain_mode = TerrainMode::Sides;
    map.cells[0] = Some(TileCell {
        tile: 0,
        flip_x: true,
        flip_y: false,
        transpose: true,
    });
    map
}

#[test]
fn raster_projects_keep_version_one_without_structured_fields() -> Result<()> {
    let editor = Editor::new(Cel::new(8, 8, Point::default())?);
    let (meta, pixels, tiles) = entries(save(&editor)?)?;
    assert_eq!(meta["version"], 1);
    assert!(meta["frames"][0]["cels"][0].get("content").is_none());
    assert_eq!(
        load_pxf(archive(&meta, &pixels, &tiles)?)?.editor.project(),
        editor.project()
    );
    Ok(())
}

#[test]
fn scene_objects_and_camera_remain_editable_after_native_round_trip() -> Result<()> {
    let mut editor = Editor::new(Cel::new(32, 32, Point::default())?);
    editor.edit(&Edit::AddScene3dLayer)?;
    let scene = Scene3d {
        objects: vec![Shape3d {
            id: 1,
            name: "Cube".into(),
            primitive: Primitive3d::Cube,
            position: [0; 3],
            rotation: [0, 20, 0],
            size: [8; 3],
            color: [240, 80, 32, 255],
            visible: true,
        }],
        camera: Camera3d {
            yaw: 30,
            pitch: 25,
            zoom: 100,
            offset: [1, -1],
        },
    };
    editor.edit(&Edit::SetScene3d(scene.clone()))?;
    editor.edit(&Edit::DuplicateFrame)?;
    let mut second = scene;
    second.camera.yaw = 65;
    second.objects[0].primitive = Primitive3d::Sphere;
    editor.edit(&Edit::SetScene3d(second))?;
    let original = editor.project();
    let mut loaded = load_pxf(Cursor::new(save(&editor)?))?;
    assert_eq!(loaded.editor.project(), original);
    assert_ne!(
        original.frames[0].cels[1].content,
        original.frames[1].cels[1].content
    );
    let mut editable = match &*original.frames[1].cels[1].content {
        LayerContent::Scene3d(scene) => scene.clone(),
        _ => panic!("expected scene"),
    };
    editable.objects[0].position[0] += 4;
    loaded.editor.edit(&Edit::SetScene3d(editable))?;
    assert_ne!(loaded.editor.project(), original);
    assert!(loaded.editor.undo());
    assert_eq!(loaded.editor.project(), original);
    Ok(())
}

#[test]
fn structured_tilemaps_round_trip_shared_tilesets_and_per_frame_cells() -> Result<()> {
    let mut editor = Editor::new(Cel::new(8, 8, Point::default())?);
    editor.edit(&Edit::AddTilemapLayer { tile_size: [2, 2] })?;
    editor.edit(&Edit::SetTilemap(tilemap()))?;
    editor.edit(&Edit::DuplicateFrame)?;
    editor.edit(&Edit::PaintTileCells {
        cells: vec![[0, 0]],
        tile: None,
    })?;
    editor.edit(&Edit::PaintTileCells {
        cells: vec![[1, 1]],
        tile: Some(TileCell {
            tile: 0,
            ..TileCell::default()
        }),
    })?;
    let mut map = match &*editor.project().frames[1].cels[1].content {
        LayerContent::Tilemap(map) => map.clone(),
        _ => panic!("expected tilemap"),
    };
    map.tiles[0].pixels[0] = [250, 128, 0, 192];
    editor.edit(&Edit::SetTilemap(map))?;
    let original = editor.project();
    let (meta, _, _) = entries(save(&editor)?)?;
    assert_eq!(meta["version"], 2);
    let loaded = load_pxf(Cursor::new(save(&editor)?))?;
    assert_eq!(loaded.editor.project(), original);
    assert_ne!(
        loaded.editor.project().frames[0].cels[1].cel,
        loaded.editor.project().frames[1].cels[1].cel
    );
    assert!(!loaded.editor.can_undo());
    Ok(())
}

#[test]
fn structured_metadata_and_cached_pixels_must_agree() -> Result<()> {
    let mut editor = Editor::new(Cel::new(8, 8, Point::default())?);
    editor.edit(&Edit::AddTilemapLayer { tile_size: [2, 2] })?;
    editor.edit(&Edit::SetTilemap(tilemap()))?;
    let (meta, pixels, tiles) = entries(save(&editor)?)?;
    for pointer in [
        "/frames/0/cels/1/content/Tilemap/cells/0/tile",
        "/frames/0/cels/1/content/Tilemap/tiles/0/terrain/4",
    ] {
        let mut altered = meta.clone();
        *altered.pointer_mut(pointer).unwrap() = json!(999);
        assert!(
            load_pxf(archive(&altered, &pixels, &tiles)?).is_err(),
            "{pointer}"
        );
    }
    let mut altered = meta.clone();
    altered["frames"][0]["cels"][1]["content"]["Tilemap"]["future_mode"] = json!(true);
    assert!(load_pxf(archive(&altered, &pixels, &tiles)?).is_err());
    altered = meta.clone();
    altered["frames"][0]["cels"][1]["content"] = json!({"FutureLayer":{}});
    assert!(load_pxf(archive(&altered, &pixels, &tiles)?).is_err());
    altered = meta.clone();
    altered["version"] = json!(1);
    assert!(load_pxf(archive(&altered, &pixels, &tiles)?).is_err());
    let mut changed_pixels = pixels;
    let last = changed_pixels.len() - 1;
    changed_pixels[last] ^= 255;
    assert!(load_pxf(archive(&meta, &changed_pixels, &tiles)?).is_err());
    Ok(())
}

#[test]
fn rasterizing_the_last_structured_layer_restores_version_one_output() -> Result<()> {
    let mut editor = Editor::new(Cel::new(8, 8, Point::default())?);
    editor.edit(&Edit::AddTilemapLayer { tile_size: [2, 2] })?;
    editor.edit(&Edit::SetTilemap(tilemap()))?;
    let visible = editor.composite_frame(0)?;
    editor.edit(&Edit::RasterizeLayer)?;
    let (meta, _, _) = entries(save(&editor)?)?;
    assert_eq!(meta["version"], 1);
    assert_eq!(
        load_pxf(Cursor::new(save(&editor)?))?
            .editor
            .composite_frame(0)?,
        visible
    );
    Ok(())
}

#[test]
fn tile_artwork_uses_a_bounded_indexed_binary_stream() -> Result<()> {
    let mut editor = Editor::new(Cel::new(1, 1, Point::default())?);
    editor.edit(&Edit::AddTilemapLayer {
        tile_size: [2048, 2048],
    })?;
    let mut map = Tilemap::new([1, 1], [2048, 2048])?;
    map.tiles.push(Tile {
        name: "Large tile".into(),
        pixels: vec![[255; 4]; 2048 * 2048],
        terrain: [-1; 9],
    });
    map.cells[0] = Some(TileCell::default());
    editor.edit(&Edit::SetTilemap(map))?;
    let bytes = save(&editor)?;
    let (meta, _, tiles) = entries(bytes.clone())?;
    // These pixels alone would exceed the 32 MiB JSON metadata cap.
    assert!(meta.to_string().len() < 2048);
    assert_eq!(tiles.len(), 2048 * 2048 * 4);
    assert_eq!(meta["frames"][0]["cels"][1]["tile_pixels_offset"], 0);
    assert_eq!(
        meta["frames"][0]["cels"][1]["content"]["Tilemap"]["tiles"][0]["pixels"],
        json!([])
    );
    assert_eq!(
        load_pxf(Cursor::new(bytes))?.editor.project(),
        editor.project()
    );
    Ok(())
}

#[test]
fn corrupt_tile_stream_offsets_lengths_and_cached_artwork_are_rejected() -> Result<()> {
    let mut editor = Editor::new(Cel::new(8, 8, Point::default())?);
    editor.edit(&Edit::AddTilemapLayer { tile_size: [2, 2] })?;
    editor.edit(&Edit::SetTilemap(tilemap()))?;
    let (meta, pixels, tiles) = entries(save(&editor)?)?;
    for offset in [None, Some(json!(1)), Some(json!(u64::MAX))] {
        let mut altered = meta.clone();
        let cel = altered["frames"][0]["cels"][1].as_object_mut().unwrap();
        if let Some(offset) = offset {
            cel.insert("tile_pixels_offset".into(), offset);
        } else {
            cel.remove("tile_pixels_offset");
        }
        assert!(load_pxf(archive(&altered, &pixels, &tiles)?).is_err());
    }
    let mut changed_tiles = tiles.clone();
    changed_tiles[0] ^= 255;
    assert!(load_pxf(archive(&meta, &pixels, &changed_tiles)?).is_err());
    assert!(load_pxf(archive(&meta, &pixels, &tiles[..tiles.len() - 1])?).is_err());
    changed_tiles = tiles.clone();
    changed_tiles.push(0);
    assert!(load_pxf(archive(&meta, &pixels, &changed_tiles)?).is_err());
    let mut altered = meta.clone();
    altered["frames"][0]["cels"][1]["content"]["Tilemap"]["tiles"][0]["pixels"] =
        json!([[1, 2, 3, 4]]);
    assert!(load_pxf(archive(&altered, &pixels, &tiles)?).is_err());
    altered = meta;
    altered["frames"][0]["cels"][0]["tile_pixels_offset"] = json!(0);
    assert!(load_pxf(archive(&altered, &pixels, &tiles)?).is_err());
    Ok(())
}
