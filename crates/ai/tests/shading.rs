use pixelforge_ai::{Proposal, edit_schema};
use pixelforge_engine::{Cel, Editor, Point};
use serde_json::{Value, json};

fn editor() -> Editor {
    Editor::new(Cel::from_pixels(4, 1, Point::default(), vec![[100, 120, 140, 128]; 4]).unwrap())
}

fn proposal(editor: &Editor, commands: Value) -> anyhow::Result<Proposal> {
    Proposal::prepare(
        editor.snapshot(),
        &json!({"summary":"Shade the sprite","commands":commands}).to_string(),
    )
}

#[test]
fn shading_proposal_previews_selected_pixels_and_applies_as_one_undo() {
    let mut editor = editor();
    let before = editor.project();
    let proposal = proposal(
        &editor,
        json!([
            {"op":"select_rect","x":1,"y":0,"x2":2,"y2":0},
            {"op":"shade","x":0,"y":0,"x2":3,"y2":0,"size":1,"amount":50}
        ]),
    )
    .unwrap();
    assert_eq!(editor.project(), before);
    let cel = proposal.batch.layers()[0].cel();
    assert_eq!(cel.get(Point::new(0, 0)), Some([100, 120, 140, 128]));
    assert_eq!(cel.get(Point::new(1, 0)), Some([178, 188, 198, 128]));
    assert_eq!(cel.get(Point::new(2, 0)), Some([178, 188, 198, 128]));
    let expected = proposal.batch.composite_frame(0).unwrap();
    editor.accept_batch(proposal.batch).unwrap();
    assert_eq!(editor.composite(), expected);
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn tiled_shading_proposal_wraps_and_preserves_alpha() {
    let editor = editor();
    let proposal = proposal(
        &editor,
        json!([
            {"op":"tiled_shade","x":-1,"y":0,"x2":0,"y2":0,"size":1,"amount":-50}
        ]),
    )
    .unwrap();
    let cel = proposal.batch.layers()[0].cel();
    assert_eq!(cel.get(Point::new(3, 0)), Some([50, 60, 70, 128]));
    assert_eq!(cel.get(Point::new(0, 0)), Some([50, 60, 70, 128]));
    assert_eq!(cel.get(Point::new(1, 0)), Some([100, 120, 140, 128]));
}

#[test]
fn tiled_shading_segments_do_not_accumulate_at_the_join() {
    let editor = editor();
    let proposal = proposal(
        &editor,
        json!([
            {"op":"tiled_shade","x":-1,"y":0,"x2":0,"y2":0,"size":1,"amount":-50},
            {"op":"tiled_shade","x":0,"y":0,"x2":1,"y2":0,"size":1,"amount":-50}
        ]),
    )
    .unwrap();
    let cel = proposal.batch.layers()[0].cel();
    for x in [3, 0, 1] {
        assert_eq!(cel.get(Point::new(x, 0)), Some([50, 60, 70, 128]));
    }
    assert_eq!(cel.get(Point::new(2, 0)), Some([100, 120, 140, 128]));
}

#[test]
fn invalid_shading_cannot_change_document_or_history() {
    let mut editor = editor();
    let before = editor.project();
    for (size, amount, x) in [
        (0, 50, 0),
        (65, 50, 0),
        (1, -101, 0),
        (1, 101, 0),
        (1, 50, -1),
    ] {
        assert!(
            proposal(
                &editor,
                json!([
                    {"op":"pixel","x":0,"y":0,"color":"#FFFFFF"},
                    {"op":"shade","x":x,"y":0,"x2":3,"y2":0,"size":size,"amount":amount}
                ])
            )
            .is_err()
        );
        assert_eq!(editor.project(), before);
        assert!(!editor.undo());
    }
}

#[test]
fn shading_schema_is_closed_and_requires_all_parameters() {
    let schema = edit_schema();
    let variants = schema["properties"]["commands"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    for name in ["shade", "tiled_shade"] {
        let variant = variants
            .iter()
            .find(|variant| {
                variant["properties"]["op"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(name))
            })
            .unwrap_or_else(|| panic!("missing schema for {name}"));
        assert_eq!(variant["additionalProperties"], false);
        assert_eq!(variant["required"].as_array().unwrap().len(), 7);
    }
}
