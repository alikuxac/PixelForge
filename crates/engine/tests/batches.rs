use pixelforge_engine::{
    Cel, Command, Edit, Editor, EngineError, MAX_COMMANDS_PER_BATCH, MAX_RASTER_WORK_PER_BATCH,
    Point, Rgba, Selection, Tag, Transform,
};

const ORIGIN: Point = Point::new(0, 0);
const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 255];
const CLEAR: Rgba = [0; 4];

fn blank() -> Editor {
    Editor::new(Cel::new(3, 3, ORIGIN).unwrap())
}

fn dot(color: Rgba) -> Edit {
    Edit::Draw(vec![Command::Line {
        from: ORIGIN,
        to: ORIGIN,
        color,
    }])
}

#[test]
fn mixed_preview_matches_manual_edits_and_round_trips_as_one_change() {
    let mut editor = blank();
    let mask = Selection::rectangle(ORIGIN, ORIGIN).unwrap();
    editor.set_selection(Some(mask.clone())).unwrap();
    let before = editor.project();
    let target = editor.edit_target();
    let edits = [
        Edit::AddLayer,
        Edit::RenameLayer("Flame".into()),
        dot(RED),
        Edit::DuplicateFrame,
        Edit::SetDuration(75),
        Edit::MovePixels(Point::new(1, 0)),
        Edit::Transform(Transform::Move(Point::new(0, 1))),
        Edit::ReplaceColor {
            from: RED,
            to: BLUE,
        },
        Edit::AddTag(Tag {
            name: "flicker".into(),
            from: 0,
            to: 1,
        }),
    ];
    let mut manual = Editor::from_project(before.clone()).unwrap();
    manual.set_selection(Some(mask.clone())).unwrap();
    for edit in &edits {
        manual.edit(edit).unwrap();
    }
    let preview = editor.prepare_batch(&edits).unwrap();
    assert!(preview.has_changes());
    assert_eq!(preview.frame_count(), 2);
    assert_eq!((preview.active_layer(), preview.active_frame()), (1, 1));
    assert_eq!(preview.layers()[1].name(), "Flame");
    assert_eq!(preview.frame_duration(1), Ok(75));
    assert_eq!(preview.composite_frame(0).unwrap().get(ORIGIN), Some(RED));
    let frame = preview.composite_frame(1).unwrap();
    assert_eq!(frame.get(ORIGIN), Some(CLEAR));
    assert_eq!(frame.get(Point::new(1, 1)), Some(BLUE));
    assert_eq!(preview.selection(), manual.selection());
    assert_eq!(preview.composite_frame(2), Err(EngineError::InvalidFrame));
    assert_eq!(preview.frame_duration(2), Err(EngineError::InvalidFrame));
    assert_eq!(editor.project(), before);
    assert_eq!(editor.edit_target(), target);
    assert!(!editor.can_undo());

    assert_eq!(editor.accept_batch(preview), Ok(true));
    assert_eq!(editor.project(), manual.project());
    assert_eq!(editor.selection(), manual.selection());
    assert_eq!(editor.composite(), frame);
    assert_eq!((editor.revision(), editor.content_id()), (1, 1));
    editor.set_selection(None).unwrap();
    assert!(editor.undo());
    assert!(!editor.undo());
    assert_eq!(editor.project(), before);
    assert_eq!(editor.selection(), Some(&mask));
    assert_eq!((editor.revision(), editor.content_id()), (2, 0));
    assert!(editor.redo());
    assert!(!editor.redo());
    assert_eq!(editor.project(), manual.project());
    assert_eq!(editor.selection(), manual.selection());
    assert_eq!((editor.revision(), editor.content_id()), (3, 1));
}

#[test]
fn rejection_invalid_tail_and_no_op_preserve_save_point_and_redo() {
    let mut editor = blank();
    editor.edit(&dot(RED)).unwrap();
    assert!(editor.undo());
    let before = editor.project();
    let target = editor.edit_target();
    drop(editor.prepare_batch(&[Edit::AddLayer, dot(BLUE)]).unwrap());
    let bad = [dot(RED), Edit::DuplicateFrame, Edit::SetDuration(0)];
    assert_eq!(
        editor.prepare_batch(&bad).unwrap_err(),
        EngineError::InvalidDuration
    );
    for edits in [
        vec![],
        vec![dot(RED), dot(CLEAR)],
        vec![Edit::AddLayer, Edit::DeleteLayer],
        vec![Edit::SetDuration(200), Edit::SetDuration(100)],
    ] {
        let preview = editor.prepare_batch(&edits).unwrap();
        assert!(!preview.has_changes());
        assert_eq!(editor.accept_batch(preview), Ok(false));
    }
    assert_eq!(editor.edit_target(), target);
    assert_eq!(editor.project(), before);
    assert_eq!(editor.content_id(), 0);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
}

#[test]
fn worker_snapshot_can_prepare_but_cannot_overwrite_an_intervening_edit() {
    let mut editor = blank();
    let snapshot = editor.snapshot();
    let target = editor.edit_target();
    assert!(editor.matches_target(&target));
    let (first, second) = std::thread::spawn(move || {
        let first = snapshot.prepare_batch(&[dot(RED)]).unwrap();
        let second = snapshot.prepare_batch(&[dot(BLUE)]).unwrap();
        (first, second)
    })
    .join()
    .unwrap();
    assert_eq!(editor.accept_batch(first), Ok(true));
    assert!(!editor.matches_target(&target));
    assert_eq!(editor.accept_batch(second), Err(EngineError::StaleBatch));
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
    assert!(editor.undo());
    assert!(!editor.can_undo());
}

#[test]
fn proposals_are_bound_to_editor_revision_layer_frame_and_full_mask() {
    let mut editor = blank();
    let mut reopened = Editor::from_project(editor.project()).unwrap();
    assert_ne!(editor.edit_target(), reopened.edit_target());
    let batch = editor.prepare_batch(&[dot(RED)]).unwrap();
    assert_eq!(reopened.accept_batch(batch), Err(EngineError::StaleBatch));
    assert_eq!(reopened.project(), editor.project());
    assert!(!reopened.can_undo());

    editor.edit(&Edit::AddLayer).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    let rectangle = Selection::rectangle(ORIGIN, Point::new(1, 1)).unwrap();
    let source = Cel::from_pixels(2, 2, ORIGIN, vec![BLUE, BLUE, BLUE, CLEAR]).unwrap();
    let sparse = Selection::wand(&source, ORIGIN, 0).unwrap();
    assert_eq!(rectangle.bounds(), sparse.bounds());
    editor.set_selection(Some(rectangle)).unwrap();
    for change in 0..4 {
        let target = editor.edit_target();
        let batch = editor.prepare_batch(&[dot(RED), Edit::AddFrame]).unwrap();
        match change {
            0 => editor.select_frame(0).unwrap(),
            1 => editor.select_layer(0).unwrap(),
            2 => editor.set_selection(Some(sparse.clone())).unwrap(),
            _ => {
                editor.edit(&Edit::SetDuration(150)).unwrap();
                assert!(editor.undo());
            }
        }
        let current = editor.edit_target();
        let before = editor.project();
        assert_ne!(target, current);
        assert_eq!(editor.accept_batch(batch), Err(EngineError::StaleBatch));
        assert_eq!(editor.edit_target(), current);
        assert_eq!(editor.project(), before);
    }
    assert!(editor.redo());
    assert_eq!(editor.frame_duration(0), Ok(150));
}

#[test]
fn splitting_draws_and_interleaving_edits_does_not_reset_the_budget() {
    let editor = Editor::new(Cel::new(512, 512, ORIGIN).unwrap());
    let fill = Command::Fill {
        at: ORIGIN,
        color: CLEAR,
        tolerance: 0,
    };
    let many = Edit::Draw(vec![fill; MAX_COMMANDS_PER_BATCH / 2]);
    assert!(matches!(
        editor.prepare_batch(&[many.clone(), Edit::DuplicateFrame, many]),
        Err(EngineError::TooManyCommands { .. })
    ));
    let half = Edit::Draw(vec![
        fill;
        (MAX_RASTER_WORK_PER_BATCH / (512 * 512 * 2)) as usize
    ]);
    let full = [half.clone(), Edit::DuplicateFrame, half];
    assert!(editor.prepare_batch(&full).is_ok());
    for extra in [
        dot(RED),
        Edit::Outline(BLUE),
        Edit::AddLayer,
        Edit::AddFrame,
    ] {
        let mut over = full.to_vec();
        over.push(extra);
        assert!(matches!(
            editor.prepare_batch(&over),
            Err(EngineError::RasterWorkLimitExceeded { .. })
        ));
    }
    assert_eq!(editor.frame_count(), 1);
    assert!(!editor.can_undo());
}

#[test]
fn a_proposal_that_cannot_fit_in_history_never_reaches_review() {
    // Two distinct 64 MiB frame buffers plus timeline metadata exceed the
    // history budget while remaining well within the document limit.
    let mut project = blank().project();
    project.width = 4096;
    project.height = 4096;
    let editor = Editor::from_project(project.clone()).unwrap();
    assert!(matches!(
        editor.prepare_batch(&[Edit::AddFrame, Edit::AddFrame]),
        Err(EngineError::HistoryLimit)
    ));
    assert_eq!(editor.project(), project);
    assert_eq!(editor.revision(), 0);
    assert!(!editor.can_undo());
}

#[test]
fn outlines_use_only_selected_sources_and_preserve_occupied_destinations() {
    let mut pixels = vec![CLEAR; 9];
    pixels[4] = RED;
    pixels[5] = [1, 2, 3, 1];
    let mut editor = Editor::new(Cel::from_pixels(3, 3, ORIGIN, pixels.clone()).unwrap());
    let center = Point::new(1, 1);
    let mask = Selection::rectangle(center, center).unwrap();
    editor.set_selection(Some(mask.clone())).unwrap();
    let preview = editor.prepare_batch(&[Edit::Outline(BLUE)]).unwrap();
    for i in [1, 3, 7] {
        pixels[i] = BLUE;
    }
    assert_eq!(preview.layers()[0].cel().pixels(), pixels);
    assert_eq!(preview.selection(), Some(&mask));
    editor.accept_batch(preview).unwrap();
    assert_eq!(editor.cel().pixels(), pixels);
    assert!(editor.undo());
    editor.set_selection(None).unwrap();
    editor.edit(&Edit::Outline(BLUE)).unwrap();
    pixels[2] = BLUE;
    pixels[8] = BLUE;
    assert_eq!(editor.cel().pixels(), pixels);
}

#[test]
fn moving_a_cel_preserves_off_canvas_bytes_and_outline_grows_only_inside_canvas() {
    let hidden = [4, 3, 2, 0];
    let mut project = blank().project();
    project.frames[0].cels[0].cel = Cel::from_pixels(2, 1, ORIGIN, vec![hidden, RED])
        .unwrap()
        .into();
    let mut editor = Editor::from_project(project.clone()).unwrap();
    let preview = editor
        .prepare_batch(&[Edit::MovePixels(Point::new(-2, 0)), Edit::Outline(BLUE)])
        .unwrap();
    assert_eq!(preview.composite_frame(0).unwrap().get(ORIGIN), Some(BLUE));
    assert_eq!(editor.accept_batch(preview), Ok(true));
    assert_eq!(editor.cel().offset(), Point::new(-2, 0));
    assert_eq!(editor.cel().get(Point::new(-2, 0)), Some(hidden));
    assert_eq!(editor.cel().get(Point::new(-1, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(-1, 1)), None);
    assert_eq!(editor.cel().get(Point::new(-1, -1)), None);
    assert!(editor.undo());
    assert_eq!(editor.project(), project);
    assert_eq!(
        editor.edit(&Edit::MovePixels(Point::new(i32::MAX, 0))),
        Err(EngineError::InvalidTransform)
    );
    assert!(editor.can_redo());
}

#[test]
fn replace_color_matches_all_four_channels_within_the_mask() {
    let faded = [255, 0, 0, 254];
    let mut editor = Editor::new(Cel::from_pixels(3, 1, ORIGIN, vec![RED, faded, RED]).unwrap());
    editor
        .set_selection(Some(
            Selection::rectangle(ORIGIN, Point::new(1, 0)).unwrap(),
        ))
        .unwrap();
    let replace = Edit::ReplaceColor {
        from: RED,
        to: BLUE,
    };
    assert!(editor.edit(&replace).unwrap());
    assert_eq!(editor.cel().pixels(), &[BLUE, faded, RED]);
    editor.set_selection(None).unwrap();
    assert!(editor.edit(&replace).unwrap());
    assert_eq!(editor.cel().pixels(), &[BLUE, faded, BLUE]);
}

#[test]
fn pixel_edits_obey_visibility_and_locks_set_earlier_in_the_batch() {
    let editor = blank();
    for edit in [
        Edit::ReplaceColor {
            from: RED,
            to: BLUE,
        },
        Edit::MovePixels(Point::new(1, 1)),
        Edit::Outline(BLUE),
    ] {
        for (hide, error) in [
            (Edit::SetVisible(false), EngineError::HiddenLayer),
            (Edit::SetLocked(true), EngineError::LockedLayer),
        ] {
            let edits = [dot(RED), hide, edit.clone()];
            assert_eq!(editor.prepare_batch(&edits).unwrap_err(), error);
        }
    }
    assert_eq!(editor.cel().get(ORIGIN), Some(CLEAR));
    assert_eq!(editor.revision(), 0);
}
