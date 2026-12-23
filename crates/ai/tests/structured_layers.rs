use pixelforge_ai::{Proposal, edit_schema};
use pixelforge_engine::{Cel, Editor, LayerContent, Point};
use serde_json::{Value, json};

fn editor() -> Editor {
    Editor::new(Cel::new(16, 16, Point::default()).unwrap())
}

fn scene() -> Value {
    json!({"objects":[{"id":1,"name":"Cube","primitive":"Cube","position":[0,0,0],
        "rotation":[0,0,0],"size":[6,6,6],"color":[240,80,32,255],"visible":true}],
        "camera":{"yaw":30,"pitch":25,"zoom":100,"offset":[0,0]}})
}

fn tilemap() -> Value {
    let mut cells = vec![Value::Null; 64];
    cells[0] = json!({"tile":0,"flip_x":false,"flip_y":false,"transpose":false});
    json!({"tile_size":[2,2],"columns":8,"rows":8,"offset":[0,0],
        "tiles":[{"pixels":[[32,160,48,255],[32,160,48,255],[32,160,48,255],[32,160,48,255]],
            "terrain":[-1,-1,-1,-1,-1,-1,-1,-1,-1],"name":"Grass"}],
        "cells":cells,"terrains":[{"name":"Ground","color":[0,192,0,255]}],"terrain_mode":"CornersAndSides"})
}

#[test]
fn scene_proposals_preview_retained_objects_and_apply_as_one_undo_step() {
    let mut editor = editor();
    let before = editor.project();
    let mut second = scene();
    second["objects"][0]["primitive"] = json!("Cylinder");
    second["camera"]["yaw"] = json!(65);
    let answer = json!({"summary":"Rotating object","commands":[
        {"op":"add_scene3d_layer","name":"Object"},{"op":"set_scene3d","scene":scene()},
        {"op":"duplicate_frame"},{"op":"set_scene3d","scene":second}
    ]});
    let proposal = Proposal::prepare(editor.snapshot(), &answer.to_string()).unwrap();
    assert_eq!(editor.project(), before);
    assert_eq!(proposal.batch.frame_count(), 2);
    assert_ne!(
        proposal.batch.composite_frame(0).unwrap(),
        proposal.batch.composite_frame(1).unwrap()
    );
    assert!(editor.accept_batch(proposal.batch).unwrap());
    let accepted = editor.project();
    assert!(matches!(
        &*accepted.frames[0].cels[1].content,
        LayerContent::Scene3d(_)
    ));
    assert_ne!(
        accepted.frames[0].cels[1].content,
        accepted.frames[1].cels[1].content
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(editor.redo());
    assert_eq!(editor.project(), accepted);
}

#[test]
fn tilemap_proposals_preserve_tileset_terrain_and_cell_identity() {
    let mut editor = editor();
    let before = editor.project();
    let answer = json!({"summary":"Grass tiles","commands":[
        {"op":"add_tilemap_layer","name":"Ground","tile_width":2,"tile_height":2},
        {"op":"set_tilemap","tilemap":tilemap()},
        {"op":"paint_tile_terrain","samples":[{"tile":0,"bit":4}],"terrain":0},
        {"op":"paint_tile_cells","cells":[[2,1]],"tile":{"tile":0,"flip_x":true,"flip_y":false,"transpose":false}}
    ]});
    let proposal = Proposal::prepare(editor.snapshot(), &answer.to_string()).unwrap();
    assert_eq!(editor.project(), before);
    assert_eq!(
        proposal
            .batch
            .composite_frame(0)
            .unwrap()
            .get(Point::new(4, 2)),
        Some([32, 160, 48, 255])
    );
    assert!(editor.accept_batch(proposal.batch).unwrap());
    let project = editor.project();
    let LayerContent::Tilemap(map) = &*project.frames[0].cels[1].content else {
        panic!("expected tilemap")
    };
    assert_eq!(map.tiles[0].terrain[4], 0);
    assert!(map.cells[10].unwrap().flip_x);
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn rasterize_and_convert_are_explicit_undoable_proposal_operations() {
    let mut editor = editor();
    let before = editor.project();
    let answer = json!({"summary":"Editable tile art","commands":[
        {"op":"pixel","x":1,"y":1,"color":"#ff0000"},
        {"op":"convert_to_tilemap","tile_width":2,"tile_height":2},
        {"op":"rasterize_layer"},
        {"op":"pixel","x":2,"y":1,"color":"#00ff00"}
    ]});
    let proposal = Proposal::prepare(editor.snapshot(), &answer.to_string()).unwrap();
    assert!(editor.accept_batch(proposal.batch).unwrap());
    assert!(matches!(
        &*editor.project().frames[0].cels[0].content,
        LayerContent::Raster
    ));
    assert_eq!(editor.cel().get(Point::new(1, 1)), Some([255, 0, 0, 255]));
    assert_eq!(editor.cel().get(Point::new(2, 1)), Some([0, 255, 0, 255]));
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn invalid_structured_payloads_reject_the_whole_proposal() {
    let editor = editor();
    let before = editor.project();
    let mut bad_scene = scene();
    bad_scene["objects"][0]["size"][0] = json!(0);
    let mut unknown_scene = scene();
    unknown_scene["camera"]["future"] = json!(true);
    let mut bad_map = tilemap();
    bad_map["cells"][0]["tile"] = json!(99);
    for commands in [
        json!([{"op":"add_scene3d_layer","name":"Invalid"},{"op":"set_scene3d","scene":bad_scene}]),
        json!([{"op":"add_scene3d_layer","name":"Invalid"},{"op":"set_scene3d","scene":unknown_scene}]),
        json!([{"op":"add_tilemap_layer","name":"Invalid","tile_width":0,"tile_height":2}]),
        json!([{"op":"add_tilemap_layer","name":"Invalid","tile_width":2,"tile_height":2},{"op":"set_tilemap","tilemap":bad_map}]),
        json!([{"op":"paint_tile_terrain","samples":[{"tile":0,"bit":9}],"terrain":0}]),
        json!([{"op":"set_scene3d","scene":scene()}]),
    ] {
        let answer = json!({"summary":"Invalid","commands":commands});
        assert!(
            Proposal::prepare(editor.snapshot(), &answer.to_string()).is_err(),
            "{answer}"
        );
        assert_eq!(editor.project(), before);
    }
}

fn closed_objects(schema: &Value) {
    match schema {
        Value::Object(object) => {
            if object.get("type") == Some(&json!("object")) {
                assert_eq!(object["additionalProperties"], false);
                let keys = object["properties"].as_object().unwrap();
                let required = object["required"].as_array().unwrap();
                assert_eq!(keys.len(), required.len());
                assert!(keys.keys().all(|key| required.contains(&json!(key))));
            }
            for value in object.values() {
                closed_objects(value);
            }
        }
        Value::Array(array) => {
            for value in array {
                closed_objects(value);
            }
        }
        _ => {}
    }
}

#[test]
fn structured_schema_advertises_every_operation_with_closed_nested_objects() {
    let schema = edit_schema();
    closed_objects(&schema);
    let variants = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    for name in [
        "add_scene3d_layer",
        "add_tilemap_layer",
        "set_scene3d",
        "set_tilemap",
        "convert_to_tilemap",
        "rasterize_layer",
        "paint_tile_cells",
        "paint_tile_terrain",
    ] {
        assert!(
            variants
                .iter()
                .any(|variant| variant["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(name))),
            "{name}"
        );
    }
}
