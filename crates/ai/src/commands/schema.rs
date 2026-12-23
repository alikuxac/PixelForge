use serde_json::{Value, json};

pub fn edit_schema() -> Value {
    fn closed(properties: Value) -> Value {
        let required: Vec<_> = properties.as_object().unwrap().keys().collect();
        json!({"type":"object", "properties":properties, "required":required, "additionalProperties":false})
    }
    fn variant(ops: &[&str], fields: &[&str]) -> Value {
        let mut properties = json!({"op":{"type":"string","enum":ops}});
        for &field in fields {
            properties[field] = match field {
                "color" | "from" | "to" | "name" => json!({"type":"string"}),
                "start" | "end" | "text" => json!({"type":"string"}),
                "filled" | "dither" => json!({"type":"boolean"}),
                "points" => json!({"type":"array","items":{"type":"integer"}}),
                _ => json!({"type":"integer"}),
            };
        }
        closed(properties)
    }
    fn integers(length: usize, min: i64, max: i64) -> Value {
        json!({"type":"array","items":{"type":"integer","minimum":min,"maximum":max},"minItems":length,"maxItems":length})
    }
    fn tile_cell() -> Value {
        closed(
            json!({"tile":{"type":"integer","minimum":0}, "flip_x":{"type":"boolean"},
            "flip_y":{"type":"boolean"},"transpose":{"type":"boolean"}}),
        )
    }
    fn scene() -> Value {
        let object = closed(json!({
            "id":{"type":"integer","minimum":0}, "name":{"type":"string","minLength":1,"maxLength":128},
            "primitive":{"type":"string","enum":["Cube","Sphere","Cylinder","Plane"]},
            "position":integers(3,-8192,8192),
            "rotation":integers(3,-360,360),
            "size":integers(3,1,4096),
            "color":integers(4,0,255),"visible":{"type":"boolean"}
        }));
        let camera = closed(json!({
            "yaw":{"type":"integer","minimum":-360,"maximum":360},
            "pitch":{"type":"integer","minimum":-89,"maximum":89},
            "zoom":{"type":"integer","minimum":10,"maximum":800},
            "offset":integers(2,-32768,32768)
        }));
        closed(json!({"objects":{"type":"array","items":object,"maxItems":64},"camera":camera}))
    }
    fn tilemap() -> Value {
        let tile = closed(json!({"pixels":{"type":"array","items":integers(4,0,255)},
            "terrain":integers(9,-1,i64::from(i16::MAX)), "name":{"type":"string"}}));
        let terrain = closed(json!({"name":{"type":"string"},"color":integers(4,0,255)}));
        closed(json!({
            "tile_size":integers(2,1,i64::from(u32::MAX)),
            "columns":{"type":"integer","minimum":1},"rows":{"type":"integer","minimum":1},
            "offset":integers(2,i64::from(i32::MIN),i64::from(i32::MAX)),
            "tiles":{"type":"array","items":tile},
            "cells":{"type":"array","items":{"anyOf":[tile_cell(),{"type":"null"}]}},
            "terrains":{"type":"array","items":terrain},
            "terrain_mode":{"type":"string","enum":["CornersAndSides","Sides","Corners"]}
        }))
    }
    fn structured(op: &str, fields: Value) -> Value {
        let mut properties = fields;
        properties["op"] = json!({"type":"string","enum":[op]});
        closed(properties)
    }
    let items = [
        variant(&["pixel", "fill"], &["x", "y", "color"]),
        variant(&["line"], &["x", "y", "x2", "y2", "color"]),
        variant(&["brush"], &["x", "y", "x2", "y2", "color", "size"]),
        variant(
            &["shade", "tiled_shade"],
            &["x", "y", "x2", "y2", "size", "amount"],
        ),
        variant(&["fill_tolerance"], &["x", "y", "color", "tolerance"]),
        variant(
            &["rectangle", "ellipse"],
            &["x", "y", "x2", "y2", "color", "filled"],
        ),
        variant(&["outline"], &["color"]),
        variant(
            &["gradient"],
            &["x", "y", "x2", "y2", "start", "end", "dither"],
        ),
        variant(&["curve"], &["x", "y", "x2", "y2", "cx", "cy", "color"]),
        variant(&["text"], &["text", "x", "y", "color", "scale"]),
        variant(&["color_select"], &["x", "y", "tolerance"]),
        variant(&["invert_selection"], &[]),
        variant(&["effect"], &["kind", "amount", "seed"]),
        variant(&["resize_canvas"], &["width", "height", "anchor"]),
        variant(&["scale_canvas"], &["factor"]),
        variant(&["replace_color"], &["from", "to"]),
        variant(&["move"], &["dx", "dy"]),
        variant(&["add_layer"], &["name"]),
        variant(&["add_scene3d_layer"], &["name"]),
        variant(
            &["add_tilemap_layer"],
            &["name", "tile_width", "tile_height"],
        ),
        variant(&["convert_to_tilemap"], &["tile_width", "tile_height"]),
        variant(&["rasterize_layer"], &[]),
        structured("set_scene3d", json!({"scene":scene()})),
        structured("set_tilemap", json!({"tilemap":tilemap()})),
        structured(
            "paint_tile_cells",
            json!({"cells":{"type":"array","items":integers(2,0,i64::from(u32::MAX))},
            "tile":{"anyOf":[tile_cell(),{"type":"null"}]}}),
        ),
        structured(
            "paint_tile_terrain",
            json!({
                "samples":{"type":"array","items":closed(json!({"tile":{"type":"integer","minimum":0},"bit":{"type":"integer","minimum":0,"maximum":8}}))},
                "terrain":{"type":"integer","minimum":-1,"maximum":i16::MAX}
            }),
        ),
        variant(
            &[
                "add_frame",
                "duplicate_frame",
                "deselect",
                "clear_selection",
            ],
            &[],
        ),
        variant(&["duration"], &["ms"]),
        variant(&["crop"], &["x", "y", "width", "height"]),
        variant(&["copy_region"], &["x", "y", "x2", "y2", "dx", "dy"]),
        variant(&["select_rect", "select_ellipse"], &["x", "y", "x2", "y2"]),
        variant(&["select_lasso"], &["points"]),
        variant(&["brightness_contrast"], &["brightness", "contrast"]),
        variant(&["color_balance"], &["red", "green", "blue"]),
        variant(&["hue_saturation"], &["hue", "saturation"]),
        variant(&["tiled_pixel", "tiled_fill"], &["x", "y", "color"]),
        variant(&["tiled_line"], &["x", "y", "x2", "y2", "color"]),
        variant(&["tiled_brush"], &["x", "y", "x2", "y2", "color", "size"]),
        variant(
            &["tiled_rectangle", "tiled_ellipse"],
            &["x", "y", "x2", "y2", "color", "filled"],
        ),
    ];
    closed(
        json!({"summary":{"type":"string"}, "commands":{"type":"array","items":{"anyOf":items.as_slice()}}}),
    )
}
