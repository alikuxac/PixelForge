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
    let items = [
        variant(&["pixel", "fill"], &["x", "y", "color"]),
        variant(&["line"], &["x", "y", "x2", "y2", "color"]),
        variant(&["brush"], &["x", "y", "x2", "y2", "color", "size"]),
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
        json!({"summary":{"type":"string"}, "commands":{"type":"array","items":{"anyOf":items}}}),
    )
}
