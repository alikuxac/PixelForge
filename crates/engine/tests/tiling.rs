use pixelforge_engine::{
    Cel, Command, Edit, Editor, EngineError, Point, Rgba, Selection, Transform,
};

const CLEAR: Rgba = [0; 4];
const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 255];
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

#[test]
fn tiled_line_wraps_across_the_right_edge() {
    let mut editor = blank(4, 4);
    // A horizontal line from x=2 to x=5 crosses the right edge at x=4.
    editor
        .edit(&Edit::DrawTiled(vec![Command::Line {
            from: Point::new(2, 1),
            to: Point::new(5, 1),
            color: RED,
        }]))
        .unwrap();
    for x in [2, 3, 0, 1] {
        assert_eq!(editor.cel().get(Point::new(x, 1)), Some(RED), "x={x}");
    }
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(CLEAR));
}

#[test]
fn tiled_line_wraps_across_the_bottom_edge() {
    let mut editor = blank(4, 4);
    editor
        .edit(&Edit::DrawTiled(vec![Command::Line {
            from: Point::new(1, 2),
            to: Point::new(1, 5),
            color: BLUE,
        }]))
        .unwrap();
    for y in [2, 3, 0, 1] {
        assert_eq!(editor.cel().get(Point::new(1, y)), Some(BLUE), "y={y}");
    }
}

#[test]
fn tiled_line_wraps_around_a_corner() {
    let mut editor = blank(4, 4);
    editor
        .edit(&Edit::DrawTiled(vec![Command::Line {
            from: Point::new(3, 3),
            to: Point::new(5, 5),
            color: RED,
        }]))
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(1, 1)), Some(RED));
}

#[test]
fn tiled_fill_spreads_across_edges() {
    let mut editor = blank(4, 4);
    // Fill the whole canvas from a seed, then a tiled fill of one color.
    editor
        .apply(&[Command::Rectangle {
            from: Point::new(0, 0),
            to: Point::new(3, 3),
            color: RED,
            filled: true,
        }])
        .unwrap();
    editor
        .edit(&Edit::DrawTiled(vec![Command::Fill {
            at: Point::new(0, 0),
            color: BLUE,
            tolerance: 0,
        }]))
        .unwrap();
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(editor.cel().get(Point::new(x, y)), Some(BLUE), "({x},{y})");
        }
    }
}

#[test]
fn tiled_draw_keeps_off_canvas_cel_pixels_untouched() {
    let mut editor = blank(4, 4);
    // Move the cel left so it has off-canvas pixels, then draw a wrapped dot.
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor.edit(&Edit::MovePixels(Point::new(-2, 0))).unwrap();
    let before = editor.cel().clone();
    editor
        .edit(&Edit::DrawTiled(vec![dot(Point::new(3, 3), BLUE)]))
        .unwrap();
    // The canvas pixel changed, and the off-canvas pixel at (-2, 0) is intact.
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(BLUE));
    assert_eq!(
        editor.cel().get(Point::new(-2, 0)),
        before.get(Point::new(-2, 0))
    );
}

#[test]
fn tiled_draw_respects_selection_and_layer_state() {
    let mut editor = blank(4, 4);
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(0, 0), Point::new(1, 0)).unwrap(),
        ))
        .unwrap();
    editor
        .edit(&Edit::DrawTiled(vec![Command::Line {
            from: Point::new(2, 0),
            to: Point::new(5, 0),
            color: RED,
        }]))
        .unwrap();
    // Wrapped pixels at x=0,1 are inside the selection; x=2,3 are not.
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(3, 0)), Some(CLEAR));

    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert_eq!(
        editor.edit(&Edit::DrawTiled(vec![dot(Point::new(0, 0), BLUE)])),
        Err(EngineError::LockedLayer)
    );
}

#[test]
fn tiled_draw_is_one_undo_step() {
    let mut editor = blank(4, 4);
    let revision = editor.revision();
    editor
        .edit(&Edit::DrawTiled(vec![Command::Line {
            from: Point::new(2, 0),
            to: Point::new(5, 0),
            color: RED,
        }]))
        .unwrap();
    assert_eq!(editor.revision(), revision + 1);
    assert!(editor.undo());
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(CLEAR));
}

#[test]
fn copy_region_duplicates_pixels_and_reads_before_writing() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor.apply(&[dot(Point::new(1, 0), BLUE)]).unwrap();
    editor
        .edit(&Edit::CopyRegion {
            from: Point::new(0, 0),
            to: Point::new(2, 2),
            width: 2,
            height: 1,
        })
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(2, 2)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(3, 2)), Some(BLUE));
    // The source is untouched.
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
}

#[test]
fn copy_region_overlapping_itself_behaves_like_a_snapshot() {
    let mut editor = blank(4, 1);
    editor
        .apply(&[
            dot(Point::new(0, 0), RED),
            dot(Point::new(1, 0), BLUE),
            dot(Point::new(2, 0), CLEAR),
        ])
        .unwrap();
    editor
        .edit(&Edit::CopyRegion {
            from: Point::new(0, 0),
            to: Point::new(1, 0),
            width: 2,
            height: 1,
        })
        .unwrap();
    // Reading the source first means (1,0) keeps BLUE instead of being
    // overwritten before it is read.
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(BLUE));
}

#[test]
fn copy_region_clips_to_the_canvas_and_rejects_empty_sizes() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor
        .edit(&Edit::CopyRegion {
            from: Point::new(0, 0),
            to: Point::new(3, 3),
            width: 2,
            height: 2,
        })
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(RED));
    assert_eq!(
        editor.edit(&Edit::CopyRegion {
            from: Point::new(0, 0),
            to: Point::new(1, 1),
            width: 0,
            height: 1,
        }),
        Err(EngineError::InvalidTransform)
    );
}

#[test]
fn set_selection_edit_changes_the_mask_without_touching_pixels() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    let before = editor.composite();
    let revision = editor.revision();
    let mask = Selection::rectangle(Point::new(1, 1), Point::new(2, 2)).unwrap();
    assert!(
        editor
            .edit(&Edit::SetSelection(Some(mask.clone())))
            .unwrap()
    );
    assert_eq!(editor.selection(), Some(&mask));
    assert_eq!(editor.composite(), before);
    assert_eq!(editor.revision(), revision + 1);
    // Undo restores the previous (absent) selection.
    assert!(editor.undo());
    assert!(editor.selection().is_none());
}

#[test]
fn set_selection_edit_can_precede_a_transform_in_one_batch() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    let mask = Selection::rectangle(Point::new(0, 0), Point::new(0, 0)).unwrap();
    let batch = editor
        .prepare_batch(&[
            Edit::SetSelection(Some(mask)),
            Edit::Transform(Transform::Move(Point::new(2, 2))),
        ])
        .unwrap();
    assert!(editor.accept_batch(batch).unwrap());
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(CLEAR));
}
