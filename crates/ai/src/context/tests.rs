use super::*;
use pixelforge_engine::{Camera3d, Primitive3d, Scene3d, Shape3d, Terrain, Tile, TileCell};

#[test]
fn complete_scene_objects_and_camera_fit_the_context_limit() {
    let scene = Scene3d {
        objects: (0..64)
            .map(|id| Shape3d {
                id,
                name: "\u{1f3a8}".repeat(128),
                primitive: Primitive3d::Cube,
                position: [-8192, 8192, -8192],
                rotation: [-360, 360, -360],
                size: [4096; 3],
                color: [255; 4],
                visible: id % 2 == 0,
            })
            .collect(),
        camera: Camera3d::default(),
    };
    let value = structured_context(&LayerContent::Scene3d(scene.clone())).unwrap();
    assert_eq!(value["scene"], json!(scene));
    assert_eq!(value["truncated"], false);
    assert!(value.to_string().len() <= MAX_STRUCTURED_CONTEXT_BYTES);
}

#[test]
fn tile_context_preserves_original_ids_and_announces_every_truncation() {
    let mut map = Tilemap::new([1024, 1024], [32, 32]).unwrap();
    map.tiles = (0..32)
        .map(|_| Tile {
            name: "\u{1f3a8}".repeat(128),
            pixels: vec![[255; 4]; 1024],
            terrain: [63; 9],
        })
        .collect();
    map.terrains = (0..64)
        .map(|_| Terrain {
            name: "\u{1f3a8}".repeat(128),
            color: [255; 4],
        })
        .collect();
    map.cells[0] = Some(TileCell {
        tile: 31,
        flip_x: true,
        ..TileCell::default()
    });
    map.validate([1024, 1024]).unwrap();
    let value = structured_context(&LayerContent::Tilemap(map)).unwrap();
    assert_eq!(value["tiles"][0]["id"], 31);
    assert_eq!(value["cells"][0]["index"], 0);
    assert_eq!(value["cells"][0]["cell"]["flip_x"], true);
    assert_eq!(value["terrains"][0]["id"], 63);
    assert_eq!(value["tiles"][0]["pixels_total"], 1024);
    assert_eq!(value["tiles"][0]["pixels_truncated"], true);
    for key in [
        "tiles_truncated",
        "cells_truncated",
        "terrains_truncated",
        "truncated",
    ] {
        assert_eq!(value[key], true, "{key}");
    }
    assert!(value.to_string().len() <= TILEMAP_CONTEXT_BYTES);
}

#[test]
fn small_tile_context_is_complete_and_raster_has_no_retained_context() {
    let map = Tilemap::new([2, 2], [1, 1]).unwrap();
    let value = structured_context(&LayerContent::Tilemap(map)).unwrap();
    assert_eq!(value["cells"].as_array().unwrap().len(), 4);
    assert_eq!(value["truncated"], false);
    assert!(structured_context(&LayerContent::Raster).is_none());
}

#[cfg(feature = "providers")]
#[test]
fn request_retained_artwork_obeys_consent_and_hidden_layer_privacy() {
    use crate::Request;
    use pixelforge_engine::{Cel, Edit, Editor, Point};
    let mut editor = Editor::new(Cel::new(8, 8, Point::default()).unwrap());
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    let mut scene = Scene3d::default();
    scene.objects.push(Shape3d {
        id: 7,
        name: "Private object name".into(),
        primitive: Primitive3d::Cube,
        position: [0; 3],
        rotation: [0; 3],
        size: [2; 3],
        color: [255; 4],
        visible: true,
    });
    editor.edit(&Edit::SetScene3d(scene)).unwrap();
    let context = |editor: &Editor, palette| {
        let request = Request::new(editor, "Move the cube", palette).unwrap();
        serde_json::from_str::<Value>(request.prompt.lines().last().unwrap()).unwrap()
    };
    let private = context(&editor, None);
    assert_eq!(private["active_layer_kind"], "scene3d");
    assert!(private.get("artwork").is_none());
    assert!(!private.to_string().contains("Private object name"));
    let shared = context(&editor, Some(&[]));
    assert_eq!(
        shared["artwork"]["structured"]["scene"]["objects"][0]["id"],
        7
    );
    editor.edit(&Edit::SetVisible(false)).unwrap();
    let hidden = context(&editor, Some(&[]));
    assert!(hidden["artwork"].get("structured").is_none());
    assert!(!hidden.to_string().contains("Private object name"));
}
