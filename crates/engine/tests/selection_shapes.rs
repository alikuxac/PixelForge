use pixelforge_engine::{Cel, Command, Edit, Editor, EngineError, Point, Rgba, Selection};

const RED: Rgba = [255, 0, 0, 255];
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

fn mask_of(selection: &Selection) -> Vec<bool> {
    selection.mask().to_vec()
}

#[test]
fn ellipse_selection_is_inscribed_in_its_bounds_and_trimmed() {
    let s = Selection::ellipse(Point::new(0, 0), Point::new(4, 4)).unwrap();
    assert_eq!(s.bounds(), (Point::new(0, 0), Point::new(4, 4)));
    assert_eq!((s.width(), s.height()), (5, 5));
    // Corners of the bounding box are outside the ellipse.
    assert!(!s.contains(Point::new(0, 0)));
    assert!(!s.contains(Point::new(4, 0)));
    assert!(!s.contains(Point::new(0, 4)));
    assert!(!s.contains(Point::new(4, 4)));
    // Center and the four tips are inside.
    assert!(s.contains(Point::new(2, 2)));
    assert!(s.contains(Point::new(0, 2)));
    assert!(s.contains(Point::new(4, 2)));
    assert!(s.contains(Point::new(2, 0)));
    assert!(s.contains(Point::new(2, 4)));
}

#[test]
fn ellipse_selection_accepts_any_drag_direction() {
    let a = Selection::ellipse(Point::new(1, 1), Point::new(5, 4)).unwrap();
    let b = Selection::ellipse(Point::new(5, 4), Point::new(1, 1)).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.origin(), Point::new(1, 1));
    assert_eq!((a.width(), a.height()), (5, 4));
}

#[test]
fn ellipse_selection_matches_the_ellipse_drawing_tool() {
    // Draw a filled ellipse and select with the ellipse tool: the masks agree.
    let mut editor = blank(9, 7);
    editor
        .apply(&[Command::Ellipse {
            from: Point::new(1, 1),
            to: Point::new(7, 5),
            color: RED,
            filled: true,
        }])
        .unwrap();
    let drawn = editor.cel().clone();
    let s = Selection::ellipse(Point::new(1, 1), Point::new(7, 5)).unwrap();
    for y in 0..7 {
        for x in 0..9 {
            let point = Point::new(x, y);
            let painted = drawn.get(point).is_some_and(|p| p[3] != 0);
            assert_eq!(painted, s.contains(point), "mismatch at {point:?}");
        }
    }
}

#[test]
fn ellipse_selection_of_a_single_pixel_is_one_pixel() {
    let s = Selection::ellipse(Point::new(3, 3), Point::new(3, 3)).unwrap();
    assert_eq!(s.bounds(), (Point::new(3, 3), Point::new(3, 3)));
    assert_eq!(mask_of(&s), vec![true]);
}

#[test]
fn lasso_rectangle_loop_matches_the_rectangle_selection() {
    // A loop through the four corners of a 4x3 box selects the same pixels as
    // the rectangle tool.
    let lasso = Selection::lasso(&[
        Point::new(1, 1),
        Point::new(4, 1),
        Point::new(4, 3),
        Point::new(1, 3),
    ])
    .unwrap();
    let rect = Selection::rectangle(Point::new(1, 1), Point::new(4, 3)).unwrap();
    assert_eq!(lasso, rect);
}

#[test]
fn lasso_triangle_selects_its_interior_and_edge_pixels() {
    // Right triangle with legs of 4: vertices (0,0), (4,0), (0,4).
    let s = Selection::lasso(&[Point::new(0, 0), Point::new(4, 0), Point::new(0, 4)]).unwrap();
    assert_eq!(s.bounds(), (Point::new(0, 0), Point::new(4, 4)));
    // On the hypotenuse (x + y = 4) and the legs.
    assert!(s.contains(Point::new(0, 0)));
    assert!(s.contains(Point::new(4, 0)));
    assert!(s.contains(Point::new(0, 4)));
    assert!(s.contains(Point::new(2, 2)));
    assert!(s.contains(Point::new(1, 3)));
    // Outside the hypotenuse.
    assert!(!s.contains(Point::new(3, 3)));
    assert!(!s.contains(Point::new(4, 4)));
    assert!(!s.contains(Point::new(1, 4)));
}

#[test]
fn lasso_concave_shape_leaves_a_notch_unselected() {
    // A U shape: the notch between the arms stays out of the selection.
    let s = Selection::lasso(&[
        Point::new(0, 0),
        Point::new(1, 0),
        Point::new(1, 2),
        Point::new(3, 2),
        Point::new(3, 0),
        Point::new(4, 0),
        Point::new(4, 4),
        Point::new(0, 4),
    ])
    .unwrap();
    assert!(s.contains(Point::new(0, 1)));
    assert!(s.contains(Point::new(4, 1)));
    assert!(s.contains(Point::new(2, 3)));
    assert!(!s.contains(Point::new(2, 1)));
}

#[test]
fn lasso_rejects_degenerate_paths() {
    assert_eq!(Selection::lasso(&[]), Err(EngineError::InvalidSelection));
    assert_eq!(
        Selection::lasso(&[Point::new(0, 0), Point::new(1, 0)]),
        Err(EngineError::InvalidSelection)
    );
    // Three collinear points enclose no area.
    assert_eq!(
        Selection::lasso(&[Point::new(0, 0), Point::new(1, 0), Point::new(2, 0)]),
        Err(EngineError::InvalidSelection)
    );
}

#[test]
fn lasso_handles_signed_coordinates() {
    let s = Selection::lasso(&[
        Point::new(-3, -2),
        Point::new(-1, -2),
        Point::new(-1, 0),
        Point::new(-3, 0),
    ])
    .unwrap();
    assert_eq!(s.bounds(), (Point::new(-3, -2), Point::new(-1, 0)));
    assert!(s.contains(Point::new(-2, -1)));
    assert!(!s.contains(Point::new(0, 0)));
}

#[test]
fn ellipse_and_lasso_selections_drive_edits_like_any_other_mask() {
    let mut editor = blank(6, 6);
    editor
        .apply(&[
            dot(Point::new(0, 0), RED),
            dot(Point::new(2, 2), RED),
            dot(Point::new(5, 5), RED),
        ])
        .unwrap();
    editor
        .set_selection(Some(
            Selection::ellipse(Point::new(1, 1), Point::new(3, 3)).unwrap(),
        ))
        .unwrap();
    // Clear only the pixel inside the ellipse.
    editor.edit(&Edit::ClearSelectionPixels).unwrap();
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some([0; 4]));
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(5, 5)), Some(RED));
}

#[test]
fn lasso_selection_can_be_copied_and_pasted() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor
        .set_selection(Some(
            Selection::lasso(&[Point::new(0, 0), Point::new(1, 0), Point::new(0, 1)]).unwrap(),
        ))
        .unwrap();
    let patch = editor.copy_selection().unwrap();
    assert_eq!(patch.mask(), &[true, true, true, false]);
    editor.set_selection(None).unwrap();
    editor
        .edit(&Edit::Paste {
            clipboard: patch,
            at: Point::new(2, 2),
        })
        .unwrap();
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(3, 2)), Some([0; 4]));
}
