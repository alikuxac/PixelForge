use pixelforge_engine::{
    Cel, Clipboard, Command, Edit, Editor, EngineError, Point, Rgba, Selection, Transform,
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

fn select(editor: &mut Editor, from: Point, to: Point) {
    editor
        .set_selection(Some(Selection::rectangle(from, to).unwrap()))
        .unwrap();
}

fn paste(clipboard: &Clipboard, at: Point) -> Edit {
    Edit::Paste {
        clipboard: clipboard.clone(),
        at,
    }
}

#[test]
fn copy_lifts_only_the_selected_pixels() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    editor.apply(&[dot(Point::new(2, 2), BLUE)]).unwrap();
    select(&mut editor, Point::new(1, 1), Point::new(2, 2));

    let patch = editor.copy_selection().unwrap();
    assert_eq!(patch.origin(), Point::new(1, 1));
    assert_eq!((patch.width(), patch.height()), (2, 2));
    assert_eq!(patch.mask(), &[true, true, true, true]);
    assert_eq!(patch.pixels(), &[RED, CLEAR, CLEAR, BLUE]);
    // Copying never touches the document.
    assert_eq!(editor.revision(), 2);
}

#[test]
fn copy_without_a_selection_returns_none() {
    let editor = blank(4, 4);
    assert!(editor.copy_selection().is_none());
}

#[test]
fn paste_writes_the_patch_and_selects_what_it_wrote() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(0, 0));
    let patch = editor.copy_selection().unwrap();

    assert!(editor.edit(&paste(&patch, Point::new(2, 2))).unwrap());
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(RED));
    let mask = editor.selection().unwrap();
    assert_eq!(mask.bounds(), (Point::new(2, 2), Point::new(2, 2)));
}

#[test]
fn cut_clears_the_selection_and_paste_puts_it_back() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    select(&mut editor, Point::new(1, 1), Point::new(1, 1));
    let patch = editor.copy_selection().unwrap();

    assert!(editor.edit(&Edit::ClearSelectionPixels).unwrap());
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(CLEAR));
    // The selection survives the cut, so paste lands back in place.
    assert!(editor.selection().is_some());
    assert!(editor.edit(&paste(&patch, patch.origin())).unwrap());
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(RED));
}

#[test]
fn sparse_wand_selection_pastes_with_its_holes_intact() {
    let mut editor = blank(3, 3);
    // An L of red pixels: connected, but its 2x2 bounds have a hole.
    editor
        .apply(&[
            dot(Point::new(0, 0), RED),
            dot(Point::new(1, 0), RED),
            dot(Point::new(0, 1), RED),
        ])
        .unwrap();
    editor.apply(&[dot(Point::new(1, 1), BLUE)]).unwrap();
    editor
        .set_selection(Some(
            Selection::wand(editor.cel(), Point::new(0, 0), 0).unwrap(),
        ))
        .unwrap();
    let patch = editor.copy_selection().unwrap();
    assert_eq!((patch.width(), patch.height()), (2, 2));
    assert_eq!(patch.mask(), &[true, true, true, false]);

    // Paste onto a green block so the hole is visible in the result.
    // Deselect first: drawing is clipped to the active selection.
    editor.set_selection(None).unwrap();
    editor
        .apply(&[
            dot(Point::new(0, 0), GREEN),
            dot(Point::new(1, 0), GREEN),
            dot(Point::new(0, 1), GREEN),
            dot(Point::new(1, 1), GREEN),
        ])
        .unwrap();
    editor.edit(&paste(&patch, Point::new(0, 0))).unwrap();
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(1, 0)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(0, 1)), Some(RED));
    // The hole keeps the green underneath instead of being overwritten.
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(GREEN));
    assert_eq!(
        editor.selection().unwrap().mask(),
        &[true, true, true, false]
    );
}

#[test]
fn paste_clips_to_the_canvas_and_drops_pixels_off_the_edge() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor.apply(&[dot(Point::new(1, 0), BLUE)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(1, 0));
    let patch = editor.copy_selection().unwrap();

    editor.edit(&paste(&patch, Point::new(3, 3))).unwrap();
    assert_eq!(editor.composite().get(Point::new(3, 3)), Some(RED));
    // The second pixel would land at (4, 3), outside the canvas.
    assert_eq!(editor.selection().unwrap().bounds().1, Point::new(3, 3));
    assert_eq!(editor.canvas_size(), [4, 4]);
}

#[test]
fn paste_entirely_off_canvas_is_a_no_op() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(0, 0));
    let patch = editor.copy_selection().unwrap();
    let revision = editor.revision();
    assert!(!editor.edit(&paste(&patch, Point::new(9, 9))).unwrap());
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(RED));
}

#[test]
fn paste_respects_layer_lock_and_visibility() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(0, 0));
    let patch = editor.copy_selection().unwrap();

    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert_eq!(
        editor.edit(&paste(&patch, Point::new(1, 1))),
        Err(EngineError::LockedLayer)
    );
    editor.edit(&Edit::SetLocked(false)).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(
        editor.edit(&paste(&patch, Point::new(1, 1))),
        Err(EngineError::HiddenLayer)
    );
}

#[test]
fn paste_is_one_undo_step_and_restores_the_previous_selection() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(0, 0));
    let patch = editor.copy_selection().unwrap();
    let before = editor.selection().cloned();
    let revision = editor.revision();

    editor.edit(&paste(&patch, Point::new(2, 2))).unwrap();
    assert_eq!(editor.revision(), revision + 1);
    assert!(editor.undo());
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(CLEAR));
    assert_eq!(editor.selection().cloned(), before);
    assert!(editor.redo());
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(RED));
}

#[test]
fn pasted_pixels_can_be_moved_immediately_with_the_selection() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(0, 0));
    let patch = editor.copy_selection().unwrap();
    editor.edit(&paste(&patch, Point::new(2, 2))).unwrap();

    editor
        .edit(&Edit::Transform(Transform::Move(Point::new(1, 0))))
        .unwrap();
    assert_eq!(editor.composite().get(Point::new(2, 2)), Some(CLEAR));
    assert_eq!(editor.composite().get(Point::new(3, 2)), Some(RED));
    assert_eq!(editor.selection().unwrap().bounds().0, Point::new(3, 2));
}

#[test]
fn paste_expands_a_cropped_cel_to_cover_the_canvas() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    select(&mut editor, Point::new(0, 0), Point::new(0, 0));
    let patch = editor.copy_selection().unwrap();
    editor
        .edit(&Edit::Crop {
            origin: Point::new(0, 0),
            width: 2,
            height: 2,
        })
        .unwrap();
    editor.edit(&paste(&patch, Point::new(1, 1))).unwrap();
    assert_eq!(editor.composite().get(Point::new(1, 1)), Some(RED));
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(RED));
}

#[test]
fn clipboard_survives_the_editor_it_came_from() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    select(&mut editor, Point::new(1, 1), Point::new(1, 1));
    let patch = editor.copy_selection().unwrap();
    drop(editor);

    let mut other = blank(4, 4);
    assert!(other.edit(&paste(&patch, Point::new(1, 1))).unwrap());
    assert_eq!(other.composite().get(Point::new(1, 1)), Some(RED));
}
