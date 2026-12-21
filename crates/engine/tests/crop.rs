use pixelforge_engine::{
    Cel, Command, Edit, Editor, EngineError, Point, Rgba, Selection, Transform,
};

const CLEAR: Rgba = [0; 4];
const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 255];
const GREEN: Rgba = [0, 255, 0, 255];
const ORIGIN: Point = Point::new(0, 0);

fn blank(w: u32, h: u32) -> Editor {
    Editor::new(Cel::new(w, h, ORIGIN).unwrap())
}

fn dot(at: Point, color: Rgba) -> Command {
    Command::Line {
        from: at,
        to: at,
        color,
    }
}

fn crop(origin: Point, width: u32, height: u32) -> Edit {
    Edit::Crop {
        origin,
        width,
        height,
    }
}

#[test]
fn crop_shrinks_the_canvas_and_reorigins_every_cel() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    editor.apply(&[dot(Point::new(2, 2), BLUE)]).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(Point::new(2, 1), GREEN)]).unwrap();

    assert!(editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap());
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(BLUE));
    assert_eq!(editor.composite().get(Point::new(1, 0)), Some(GREEN));
    // The composite is clipped to the new canvas.
    assert_eq!(editor.composite().width(), 2);
    assert_eq!(editor.composite().height(), 2);
    // Both layers keep exact bytes at their re-origined positions.
    assert_eq!(editor.layers()[0].cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.layers()[1].cel().get(Point::new(1, 0)), Some(GREEN));
}

#[test]
fn crop_discards_pixels_outside_the_rectangle_and_undo_restores_them() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor.apply(&[dot(Point::new(3, 3), BLUE)]).unwrap();
    let before = editor.composite();
    let revision = editor.revision();

    editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap();
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.composite().pixels(), &[CLEAR; 4]);
    assert_eq!(editor.revision(), revision + 1);

    assert!(editor.undo());
    assert_eq!(editor.canvas_size(), [4, 4]);
    assert_eq!(editor.composite(), before);
    assert!(editor.redo());
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.composite().pixels(), &[CLEAR; 4]);
}

#[test]
fn crop_clips_off_canvas_cel_pixels_and_keeps_them_editable() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(2, 0), RED)]).unwrap();
    // Move the cel so it extends left of the canvas: it now spans -2..1.
    editor.edit(&Edit::MovePixels(Point::new(-2, 0))).unwrap();
    // Crop to 0..1 keeps the part of the cel inside the canvas.
    editor.edit(&crop(Point::new(0, 0), 2, 2)).unwrap();
    assert_eq!(editor.canvas_size(), [2, 2]);
    let cel = editor.cel();
    assert_eq!(cel.offset(), Point::new(0, 0));
    assert_eq!((cel.width(), cel.height()), (2, 2));
    assert_eq!(cel.get(Point::new(0, 0)), Some(RED));
    assert_eq!(cel.get(Point::new(1, 1)), Some(CLEAR));
}

#[test]
fn crop_rejects_rectangles_outside_or_empty() {
    let mut editor = blank(4, 4);
    for edit in [
        crop(Point::new(-1, 0), 2, 2),
        crop(Point::new(0, -1), 2, 2),
        crop(Point::new(0, 0), 0, 2),
        crop(Point::new(0, 0), 2, 0),
        crop(Point::new(3, 0), 2, 2),
        crop(Point::new(0, 3), 2, 2),
        crop(Point::new(0, 0), 5, 4),
    ] {
        assert_eq!(
            editor.edit(&edit),
            Err(EngineError::InvalidCrop),
            "{edit:?}"
        );
    }
    assert_eq!(editor.canvas_size(), [4, 4]);
    assert_eq!(editor.revision(), 0);
}

#[test]
fn crop_to_the_whole_canvas_is_a_no_op() {
    let mut editor = blank(3, 3);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    let revision = editor.revision();
    assert!(!editor.edit(&crop(Point::new(0, 0), 3, 3)).unwrap());
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.canvas_size(), [3, 3]);
}

#[test]
fn crop_shrinks_every_frame_and_selection_together() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    editor.edit(&Edit::AddFrame).unwrap();
    editor.apply(&[dot(Point::new(2, 2), BLUE)]).unwrap();
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(0, 0), Point::new(3, 3)).unwrap(),
        ))
        .unwrap();

    editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap();
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.frame_count(), 2);
    assert_eq!(
        editor.composite_frame(0).unwrap().get(Point::new(0, 0)),
        Some(RED)
    );
    assert_eq!(
        editor.composite_frame(1).unwrap().get(Point::new(1, 1)),
        Some(BLUE)
    );
    let mask = editor.selection().unwrap();
    assert_eq!(mask.origin(), Point::new(0, 0));
    assert_eq!((mask.width(), mask.height()), (2, 2));
    assert!(mask.contains(Point::new(1, 1)));
}

#[test]
fn crop_drops_selection_that_falls_outside_the_rectangle() {
    let mut editor = blank(4, 4);
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(0, 0), Point::new(0, 0)).unwrap(),
        ))
        .unwrap();
    editor.edit(&crop(Point::new(2, 2), 2, 2)).unwrap();
    assert!(editor.selection().is_none());
    assert!(editor.undo());
    assert!(editor.selection().is_some());
}

#[test]
fn crop_ignores_layer_lock_and_visibility() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    editor.edit(&Edit::SetLocked(true)).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert!(editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap());
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
}

#[test]
fn crop_preview_matches_the_applied_result_and_leaves_the_editor_untouched() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(2, 2), BLUE)]).unwrap();
    let revision = editor.revision();
    let preview = editor.preview_edit(&crop(Point::new(1, 1), 2, 2)).unwrap();
    assert_eq!(preview.composite().width(), 2);
    assert_eq!(preview.composite().get(Point::new(1, 1)), Some(BLUE));
    assert_eq!(editor.canvas_size(), [4, 4]);
    assert_eq!(editor.revision(), revision);
    editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap();
    assert_eq!(preview.composite(), &editor.composite());
}

#[test]
fn drawing_after_crop_uses_the_new_canvas_bounds() {
    let mut editor = blank(4, 4);
    editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap();
    assert_eq!(
        editor.apply(&[dot(Point::new(2, 0), RED)]),
        Err(EngineError::CoordinateOutOfBounds {
            point: Point::new(2, 0)
        })
    );
    assert!(editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap());
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(RED));
}

#[test]
fn crop_can_be_undone_through_a_transform_and_keeps_redo_intact() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(1, 1), Point::new(1, 1)).unwrap(),
        ))
        .unwrap();
    editor
        .edit(&Edit::Transform(Transform::Move(Point::new(1, 1))))
        .unwrap();
    editor.edit(&crop(Point::new(1, 1), 2, 2)).unwrap();
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(RED));
    assert!(editor.undo());
    assert_eq!(editor.canvas_size(), [4, 4]);
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(RED));
    assert!(editor.redo());
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(RED));
}
