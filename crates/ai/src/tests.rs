use super::*;
use pixelforge_engine::{Cel, Edit, Editor, EngineError, Point};
use serde_json::json;

fn blank() -> Editor {
    Editor::new(Cel::new(8, 8, Point::default()).unwrap())
}

#[cfg(feature = "providers")]
#[test]
fn context_requires_opt_in_and_excludes_hidden_pixels_and_layer_names() {
    use pixelforge_engine::Selection;
    use serde_json::Value;
    let mut editor = Editor::new(
        Cel::from_pixels(
            3,
            1,
            Point::default(),
            vec![[19, 27, 73, 255], [19, 27, 73, 255], [42, 27, 73, 0]],
        )
        .unwrap(),
    );
    editor.edit(&Edit::RenameLayer("secret".into())).unwrap();
    editor
        .set_selection(Some(
            Selection::rectangle(Point::default(), Point::new(1, 0)).unwrap(),
        ))
        .unwrap();
    let make = |editor: &Editor, palette| {
        let request = Request::new(editor, "edit this\nplease", palette).unwrap();
        serde_json::from_str::<Value>(request.prompt.lines().last().unwrap()).unwrap()
    };
    let palette = [[1, 2, 3, 4]];
    assert_eq!(
        make(&editor, None),
        json!({"width":3,"height":1,"request":"edit this\nplease"})
    );
    let data = make(&editor, Some(&palette));
    assert!(!data.to_string().contains("secret"));
    assert_eq!(
        data["artwork"]["active_layer_runs"],
        json!([[0, 0, 2, "#131B49FF"]])
    );
    assert_eq!(data["artwork"]["palette"], json!(["#01020304"]));
    assert_eq!(data["artwork"]["selection_bounds"], json!([0, 0, 1, 0]));
    editor.edit(&Edit::SetOpacity(1)).unwrap();
    editor.edit(&Edit::SetCelOpacity(1)).unwrap();
    assert_eq!(
        make(&editor, Some(&palette))["artwork"]["active_layer_runs"],
        json!([])
    );
    editor.undo();
    editor.undo();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(
        make(&editor, Some(&palette))["artwork"]["active_layer_runs"],
        json!([])
    );
}

#[test]
fn malformed_excessive_or_invalid_edits_cannot_change_history() {
    let mut editor = blank();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    editor.undo();
    let project = editor.project();
    let rev = editor.revision();
    let preview = |text: &str| Proposal::prepare(editor.snapshot(), text);
    for text in [
        "",
        "{}",
        "null",
        r#"["ok",[{"op":"add_frame"}]]"#,
        r#"{"summary":"oops","commands":[],"extra":1}"#,
        r#"{"summary":"x","commands":[{"op":"add_frame","unexpected":5}]}"#,
        r#"{"summary":"x","commands":[{"op":"add_frame"}]} trailing"#,
    ] {
        assert!(preview(text).is_err(), "{text}");
    }
    for op in [
        json!({"op":"run"}),
        json!({"op":"pixel","x":0,"y":0,"color":"#00é22"}),
        json!({"op":"fill","x":-1,"y":0,"color":"#000000"}),
        json!({"op":"move","dx":i32::MIN,"dy":1}),
        json!({"op":"duration","ms":0}),
        json!({"op":"duration","ms":600001}),
        json!({"op":"line","x":0,"y":0,"x2":8,"y2":0,"color":"#ffffff"}),
        json!({"op":"add_layer","name":""}),
    ] {
        let text =
            json!({"summary":"bad tail","commands":[{"op":"duplicate_frame"},op]}).to_string();
        assert!(preview(&text).is_err(), "{text}");
    }
    assert!(
        preview(
            &json!({"summary":"too many","commands":vec![json!({"op":"add_frame"});2049]})
                .to_string()
        )
        .is_err()
    );
    assert!(preview(&" ".repeat(512 * 1024 + 1)).is_err());
    assert_eq!(editor.revision(), rev);
    assert_eq!(editor.project(), project);
    assert!(editor.can_redo());
}

#[cfg(feature = "providers")]
#[test]
fn prompts_must_be_nonempty_and_bounded() {
    let editor = blank();
    assert!(Request::new(&editor, "   ", None).is_err());
    assert!(Request::new(&editor, &"x".repeat(MAX_PROMPT_CHARS + 1), None).is_err());
}

#[test]
fn every_schema_operation_reaches_the_shared_engine_and_one_history_entry() {
    let mut editor = blank();
    let before = editor.project();
    let response = json!({"summary":"Spark grows","commands":[
        {"op":"add_layer","name":"Light"},
        {"op":"pixel","x":2,"y":2,"color":"#fF881188"},
        {"op":"line","x":3,"y":2,"x2":4,"y2":2,"color":"#ffffff"},
        {"op":"outline","color":"#000000"},
        {"op":"replace_color","from":"#ffffff","to":"#eeeeee"},
        {"op":"duration","ms":80},
        {"op":"duplicate_frame"},
        {"op":"move","dx":0,"dy":-1},
        {"op":"add_frame"},
        {"op":"rectangle","x":0,"y":0,"x2":7,"y2":7,"color":"#aaaaaa","filled":false},
        {"op":"fill","x":1,"y":1,"color":"#bb0000"},
        {"op":"ellipse","x":2,"y":2,"x2":6,"y2":6,"color":"#00ff00","filled":true}
    ]});
    let schema = edit_schema();
    let alternatives = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    for command in response["commands"].as_array().unwrap() {
        let variant = alternatives
            .iter()
            .find(|alt| {
                alt["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&command["op"])
            })
            .unwrap();
        assert_eq!(variant["additionalProperties"], false);
        let keys = variant["required"].as_array().unwrap();
        assert_eq!(keys.len(), command.as_object().unwrap().len());
        assert!(
            keys.iter()
                .all(|k| command.get(k.as_str().unwrap()).is_some())
        );
    }
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    assert_eq!(editor.project(), before);
    assert_eq!(proposal.command_count, 12);
    let batch = proposal.batch;
    assert_eq!(batch.frame_count(), 3);
    assert_eq!(batch.layers()[1].name(), "Light");
    assert_eq!(batch.frame_duration(0), Ok(80));
    assert_eq!(
        batch.composite_frame(0).unwrap().get(Point::new(2, 2)),
        Some([255, 136, 17, 136])
    );
    assert_eq!(
        batch.composite_frame(1).unwrap().get(Point::new(3, 1)),
        Some([238, 238, 238, 255])
    );
    assert_eq!(
        batch.composite_frame(2).unwrap().get(Point::new(4, 4)),
        Some([0, 255, 0, 255])
    );
    assert_eq!(editor.accept_batch(batch), Ok(true));
    let accepted = editor.project();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), accepted);
}

#[test]
fn discarded_and_stale_proposals_have_no_effect() {
    let mut editor = blank();
    let original = editor.project();
    let answer = r#"{"summary":"copy","commands":[{"op":"duplicate_frame"}]}"#;
    drop(Proposal::prepare(editor.snapshot(), answer).unwrap());
    assert_eq!(editor.project(), original);
    assert!(!editor.can_undo());
    let waiting = editor.snapshot();
    editor.edit(&Edit::AddLayer).unwrap();
    let changed = editor.project();
    let proposal = Proposal::prepare(waiting, answer).unwrap();
    assert_eq!(
        editor.accept_batch(proposal.batch),
        Err(EngineError::StaleBatch)
    );
    assert_eq!(editor.project(), changed);
    assert!(editor.undo());
    assert_eq!(editor.project(), original);
}

#[test]
fn new_selection_color_and_crop_operations_validate_and_apply() {
    let mut editor = blank();
    editor
        .apply(&[pixelforge_engine::Command::Rectangle {
            from: Point::new(0, 0),
            to: Point::new(7, 7),
            color: [100, 100, 100, 255],
            filled: true,
        }])
        .unwrap();
    let schema = edit_schema();
    let alternatives = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    let response = json!({"summary":"Adjust and crop","commands":[
        {"op":"select_rect","x":0,"y":0,"x2":3,"y2":3},
        {"op":"brightness_contrast","brightness":50,"contrast":0},
        {"op":"color_balance","red":100,"green":0,"blue":-100},
        {"op":"hue_saturation","hue":90,"saturation":50},
        {"op":"deselect"},
        {"op":"select_ellipse","x":0,"y":0,"x2":2,"y2":2},
        {"op":"clear_selection"},
        {"op":"select_lasso","points":[0,0, 3,0, 0,3]},
        {"op":"copy_region","x":0,"y":0,"x2":1,"y2":1,"dx":4,"dy":4},
        {"op":"crop","x":0,"y":0,"width":6,"height":6}
    ]});
    for command in response["commands"].as_array().unwrap() {
        let variant = alternatives
            .iter()
            .find(|alt| {
                alt["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&command["op"])
            })
            .unwrap_or_else(|| panic!("missing schema variant for {command}"));
        assert_eq!(variant["additionalProperties"], false);
        let keys = variant["required"].as_array().unwrap();
        assert_eq!(keys.len(), command.as_object().unwrap().len());
        assert!(
            keys.iter()
                .all(|k| command.get(k.as_str().unwrap()).is_some())
        );
    }
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    assert_eq!(proposal.command_count, 10);
    let batch = proposal.batch;
    assert_eq!(batch.canvas_size(), [6, 6]);
    // The cleared ellipse pixel stays transparent after the crop.
    assert_eq!(
        batch.composite_frame(0).unwrap().get(Point::new(1, 1)),
        Some([0; 4])
    );
}

#[test]
fn invalid_new_operations_are_rejected() {
    let editor = blank();
    let preview = |text: &str| Proposal::prepare(editor.snapshot(), text);
    for op in [
        json!({"op":"crop","x":0,"y":0,"width":0,"height":2}),
        json!({"op":"crop","x":6,"y":0,"width":4,"height":2}),
        json!({"op":"select_lasso","points":[0,0, 1,1]}),
        json!({"op":"select_lasso","points":[0,0, 1,0, 2,0]}),
        json!({"op":"brightness_contrast","brightness":101,"contrast":0}),
        json!({"op":"color_balance","red":0,"green":-101,"blue":0}),
        json!({"op":"hue_saturation","hue":0,"saturation":301}),
        json!({"op":"copy_region","x":0,"y":0,"x2":1,"y2":1,"dx":99,"dy":0}),
    ] {
        let text = json!({"summary":"bad","commands":[op]}).to_string();
        assert!(preview(&text).is_err(), "{text}");
    }
}

#[test]
fn tiled_operations_wrap_and_validate() {
    let editor = blank();
    let schema = edit_schema();
    let alternatives = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    let response = json!({"summary":"Seamless tile","commands":[
        {"op":"tiled_line","x":6,"y":1,"x2":9,"y2":1,"color":"#ff0000"},
        {"op":"tiled_pixel","x":0,"y":0,"color":"#00ff00"}
    ]});
    for op in ["tiled_rectangle", "tiled_ellipse", "tiled_fill"] {
        assert!(alternatives.iter().any(|alt| {
            alt["properties"]["op"]["enum"]
                .as_array()
                .unwrap()
                .iter()
                .any(|name| name == op)
        }));
    }
    for command in response["commands"].as_array().unwrap() {
        let variant = alternatives
            .iter()
            .find(|alt| {
                alt["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&command["op"])
            })
            .unwrap_or_else(|| panic!("missing schema variant for {command}"));
        assert_eq!(variant["additionalProperties"], false);
        let keys = variant["required"].as_array().unwrap();
        assert_eq!(keys.len(), command.as_object().unwrap().len());
    }
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    let batch = proposal.batch;
    let composite = batch.composite_frame(0).unwrap();
    // The tiled line from x=6 to x=9 wraps onto x=0 and x=1.
    assert_eq!(composite.get(Point::new(6, 1)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(0, 1)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(1, 1)), Some([255, 0, 0, 255]));
}

#[test]
fn tiled_operations_reject_coordinates_far_outside_the_canvas() {
    let editor = blank();
    let preview = |text: &str| Proposal::prepare(editor.snapshot(), text);
    for op in [
        json!({"op":"tiled_pixel","x":99,"y":0,"color":"#ffffff"}),
        json!({"op":"tiled_line","x":0,"y":0,"x2":-99,"y2":0,"color":"#ffffff"}),
    ] {
        let text = json!({"summary":"bad","commands":[op]}).to_string();
        assert!(preview(&text).is_err(), "{text}");
    }
}

#[test]
fn brush_and_tolerance_operations_validate_and_apply() {
    let editor = blank();
    let schema = edit_schema();
    let alternatives = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    let response = json!({"summary":"Wide stroke","commands":[
        {"op":"brush","x":2,"y":2,"x2":4,"y2":2,"color":"#ff0000","size":3},
        {"op":"fill_tolerance","x":0,"y":0,"color":"#00ff00","tolerance":8}
    ]});
    for command in response["commands"].as_array().unwrap() {
        let variant = alternatives
            .iter()
            .find(|alt| {
                alt["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&command["op"])
            })
            .unwrap_or_else(|| panic!("missing schema variant for {command}"));
        assert_eq!(variant["additionalProperties"], false);
        let keys = variant["required"].as_array().unwrap();
        assert_eq!(keys.len(), command.as_object().unwrap().len());
    }
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    let batch = proposal.batch;
    let composite = batch.composite_frame(0).unwrap();
    // The 3 px brush centred on y=2 covers rows 1..=3.
    assert_eq!(composite.get(Point::new(2, 1)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(4, 3)), Some([255, 0, 0, 255]));
    // The tolerance fill floods the remaining transparent pixels but leaves the
    // opaque brush stroke alone.
    assert_eq!(composite.get(Point::new(0, 0)), Some([0, 255, 0, 255]));
    assert_eq!(composite.get(Point::new(2, 1)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(7, 7)), Some([0, 255, 0, 255]));
}

#[test]
fn brush_and_tolerance_operations_reject_bad_values() {
    let editor = blank();
    let preview = |text: &str| Proposal::prepare(editor.snapshot(), text);
    for op in [
        json!({"op":"brush","x":0,"y":0,"x2":1,"y2":0,"color":"#ffffff","size":0}),
        json!({"op":"brush","x":0,"y":0,"x2":1,"y2":0,"color":"#ffffff","size":65}),
        json!({"op":"tiled_brush","x":0,"y":0,"x2":1,"y2":0,"color":"#ffffff","size":0}),
        json!({"op":"fill_tolerance","x":0,"y":0,"color":"#ffffff","tolerance":256}),
    ] {
        let text = json!({"summary":"bad","commands":[op]}).to_string();
        assert!(preview(&text).is_err(), "{text}");
    }
}

#[test]
fn a_tiled_brush_operation_wraps_across_the_edge() {
    let editor = blank();
    let response = json!({"summary":"Wrap","commands":[
        {"op":"tiled_brush","x":0,"y":0,"x2":0,"y2":0,"color":"#ff0000","size":3}
    ]});
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    let composite = proposal.batch.composite_frame(0).unwrap();
    assert_eq!(composite.get(Point::new(0, 0)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(7, 0)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(0, 7)), Some([255, 0, 0, 255]));
}

#[test]
fn gradient_text_and_selection_operations_validate_and_apply() {
    let editor = blank();
    let schema = edit_schema();
    let alternatives = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    let response = json!({"summary":"Ramp and label","commands":[
        {"op":"gradient","x":0,"y":0,"x2":7,"y2":0,"start":"#ff0000","end":"#0000ff","dither":false},
        {"op":"text","text":"A","x":1,"y":4,"color":"#ffffff","scale":1},
        {"op":"color_select","x":0,"y":0,"tolerance":4},
        {"op":"invert_selection"}
    ]});
    for command in response["commands"].as_array().unwrap() {
        let variant = alternatives
            .iter()
            .find(|alt| {
                alt["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&command["op"])
            })
            .unwrap_or_else(|| panic!("missing schema variant for {command}"));
        assert_eq!(variant["additionalProperties"], false);
        let keys = variant["required"].as_array().unwrap();
        assert_eq!(keys.len(), command.as_object().unwrap().len());
    }
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    let batch = proposal.batch;
    let composite = batch.composite_frame(0).unwrap();
    // The gradient runs red at x=0 to blue at x=7.
    assert_eq!(composite.get(Point::new(0, 0)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(7, 0)), Some([0, 0, 255, 255]));
    // The text stamped white pixels at y=4.
    assert_eq!(composite.get(Point::new(2, 4)), Some([255, 255, 255, 255]));
}

#[test]
fn gradient_text_and_selection_operations_reject_bad_values() {
    let editor = blank();
    let preview = |text: &str| Proposal::prepare(editor.snapshot(), text);
    for op in [
        json!({"op":"text","text":"","x":0,"y":0,"color":"#ffffff","scale":1}),
        json!({"op":"text","text":"A","x":0,"y":0,"color":"#ffffff","scale":0}),
        json!({"op":"text","text":"A","x":0,"y":0,"color":"#ffffff","scale":17}),
    ] {
        let text = json!({"summary":"bad","commands":[op]}).to_string();
        assert!(preview(&text).is_err(), "{text}");
    }
}

#[test]
fn effect_and_canvas_operations_validate_and_apply() {
    let editor = blank();
    let schema = edit_schema();
    let alternatives = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    let response = json!({"summary":"Posterize and scale","commands":[
        {"op":"effect","kind":"posterize","amount":2,"seed":0},
        {"op":"resize_canvas","width":12,"height":12,"anchor":0},
        {"op":"scale_canvas","factor":2}
    ]});
    for command in response["commands"].as_array().unwrap() {
        let variant = alternatives
            .iter()
            .find(|alt| {
                alt["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&command["op"])
            })
            .unwrap_or_else(|| panic!("missing schema variant for {command}"));
        assert_eq!(variant["additionalProperties"], false);
        let keys = variant["required"].as_array().unwrap();
        assert_eq!(keys.len(), command.as_object().unwrap().len());
    }
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    assert_eq!(proposal.batch.canvas_size(), [24, 24]);
}

#[test]
fn effect_and_canvas_operations_reject_bad_values() {
    let editor = blank();
    let preview = |text: &str| Proposal::prepare(editor.snapshot(), text);
    for op in [
        json!({"op":"effect","kind":"posterize","amount":1,"seed":0}),
        json!({"op":"effect","kind":"blur","amount":0,"seed":0}),
        json!({"op":"effect","kind":"noise","amount":0,"seed":0}),
        json!({"op":"effect","kind":"unknown","amount":1,"seed":0}),
        json!({"op":"resize_canvas","width":0,"height":4,"anchor":0}),
        json!({"op":"resize_canvas","width":4,"height":4,"anchor":3}),
        json!({"op":"scale_canvas","factor":1}),
        json!({"op":"scale_canvas","factor":17}),
    ] {
        let text = json!({"summary":"bad","commands":[op]}).to_string();
        assert!(preview(&text).is_err(), "{text}");
    }
}

#[test]
fn curve_operation_draws_a_bent_line() {
    let editor = blank();
    let response = json!({"summary":"Arc","commands":[
        {"op":"curve","x":0,"y":7,"x2":7,"y2":7,"cx":4,"cy":0,"color":"#FF0000"}
    ]});
    let proposal = Proposal::prepare(editor.snapshot(), &response.to_string()).unwrap();
    assert_eq!(proposal.command_count, 1);
    let composite = proposal.batch.composite_frame(0).unwrap();
    assert_eq!(composite.get(Point::new(0, 7)), Some([255, 0, 0, 255]));
    assert_eq!(composite.get(Point::new(7, 7)), Some([255, 0, 0, 255]));
    // The bend lifts the middle of the arc above the straight chord.
    assert_eq!(composite.get(Point::new(4, 4)), Some([255, 0, 0, 255]));
    assert_ne!(composite.get(Point::new(4, 7)), Some([255, 0, 0, 255]));
}

#[test]
fn curve_operation_requires_every_field() {
    let editor = blank();
    for op in [
        json!({"op":"curve","x":0,"y":0,"x2":4,"y2":4,"cx":2,"color":"#FF0000"}),
        json!({"op":"curve","x":0,"y":0,"x2":4,"y2":4,"cx":2,"cy":2}),
    ] {
        let text = json!({"summary":"bad","commands":[op]}).to_string();
        assert!(
            Proposal::prepare(editor.snapshot(), &text).is_err(),
            "{text}"
        );
    }
}
