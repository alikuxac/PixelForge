use pixelforge_engine::{
    Cel, Command, Edit, Editor, EngineError, MAX_DURATION_MS, MAX_FRAMES, MAX_TAGS, Point, Rgba,
    Selection, Tag, Transform,
};

const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 255];
const ORIGIN: Point = Point::new(0, 0);

fn blank() -> Editor {
    Editor::new(Cel::new(2, 1, ORIGIN).unwrap())
}

fn dot(at: Point, color: Rgba) -> Command {
    Command::Line {
        from: at,
        to: at,
        color,
    }
}

fn tag(name: &str, from: usize, to: usize) -> Tag {
    Tag {
        name: name.into(),
        from,
        to,
    }
}

#[test]
fn duplicates_are_independent_and_durations_move_with_the_pixels() {
    let mut editor = blank();
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    editor.edit(&Edit::SetDuration(225)).unwrap();
    let first = editor.project();
    let preview = editor.preview_edit(&Edit::AddFrame).unwrap();
    assert_eq!(preview.composite().pixels(), &[[0; 4]; 2]);
    assert_eq!(editor.project(), first);
    editor.edit(&Edit::DuplicateFrame).unwrap();
    assert_eq!(editor.active_frame(), 1);
    assert_eq!(editor.frame_duration(1), Ok(225));
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
    editor.apply(&[dot(ORIGIN, BLUE)]).unwrap();
    editor.edit(&Edit::SetDuration(60)).unwrap();
    assert_eq!(editor.composite_frame(0).unwrap().get(ORIGIN), Some(RED));
    let before_move = editor.project();
    editor.edit(&Edit::MoveFrame(0)).unwrap();
    assert_eq!(editor.active_frame(), 0);
    assert_eq!(editor.cel().get(ORIGIN), Some(BLUE));
    assert_eq!(editor.frame_duration(0), Ok(60));
    assert_eq!(editor.frame_duration(1), Ok(225));
    editor.edit(&Edit::DeleteFrame).unwrap();
    assert_eq!(editor.project(), first);
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(editor.project(), before_move);
    assert!(editor.redo());
    assert!(editor.redo());
    assert_eq!(editor.project(), first);
}

#[test]
fn save_point_follows_undo_redo_and_is_unique_across_history_branches() {
    let mut editor = blank();
    assert_eq!(editor.content_id(), 0);
    editor.edit(&Edit::AddFrame).unwrap();
    let saved = editor.content_id();
    editor.edit(&Edit::SetDuration(500)).unwrap();
    let abandoned = editor.content_id();
    assert!(editor.undo());
    let revision = editor.revision();
    editor.select_frame(0).unwrap();
    editor
        .set_selection(Some(Selection::rectangle(ORIGIN, ORIGIN).unwrap()))
        .unwrap();
    assert!(!editor.edit(&Edit::SetDuration(100)).unwrap());
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.content_id(), saved);
    assert!(editor.redo());
    assert_eq!(editor.active_frame(), 1);
    assert_eq!(editor.content_id(), abandoned);
    assert!(editor.undo());
    editor.edit(&Edit::SetDuration(75)).unwrap();
    assert_ne!(editor.content_id(), abandoned);
    assert_ne!(editor.content_id(), saved);
    assert!(!editor.can_redo());
    assert!(editor.undo());
    assert_eq!(editor.content_id(), saved);
}

#[test]
fn columns_are_edited_together_but_opacity_and_pixels_belong_to_each_cel() {
    let mut editor = blank();
    editor.apply(&[dot(ORIGIN, BLUE)]).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.edit(&Edit::RenameLayer("paint".into())).unwrap();
    editor.edit(&Edit::SetOpacity(128)).unwrap();
    editor.edit(&Edit::SetCelOpacity(128)).unwrap();
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    editor.select_frame(0).unwrap();
    assert_eq!(editor.layers()[1].name(), "paint");
    assert_eq!(editor.layers()[1].opacity(), 128);
    assert_eq!(editor.layers()[1].cel_opacity(), 255);
    assert_eq!(editor.cel().get(ORIGIN), Some([0; 4]));
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    let first = editor.composite_frame(0).unwrap();
    let second = editor.composite_frame(1).unwrap();
    assert_eq!(first.get(ORIGIN), Some([128, 0, 127, 255]));
    assert_eq!(second.get(ORIGIN), Some([64, 0, 191, 255]));
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(editor.composite_frame(1).unwrap().get(ORIGIN), Some(BLUE));
    editor.edit(&Edit::SetVisible(true)).unwrap();
    editor.edit(&Edit::SetLocked(true)).unwrap();
    editor.select_frame(1).unwrap();
    assert_eq!(
        editor.edit(&Edit::SetCelOpacity(100)),
        Err(EngineError::LockedLayer)
    );
    editor.edit(&Edit::SetLocked(false)).unwrap();
    let original = editor.project();
    editor.edit(&Edit::DuplicateLayer).unwrap();
    editor.edit(&Edit::MoveLayer(0)).unwrap();
    editor.select_frame(0).unwrap();
    assert_eq!(editor.layers()[0].name(), "paint copy");
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
    editor.edit(&Edit::DeleteLayer).unwrap();
    editor.select_frame(1).unwrap();
    editor.select_layer(1).unwrap();
    assert_eq!(editor.project(), original);
    editor.edit(&Edit::MergeDown).unwrap();
    assert_eq!(editor.composite_frame(0).unwrap(), first);
    assert_eq!(editor.composite_frame(1).unwrap(), second);
    assert_eq!(editor.layers()[0].cel_opacity(), 255);
    assert!(editor.undo());
    assert_eq!(editor.project(), original);
}

#[test]
fn one_invalid_union_cancels_a_multiframe_merge() {
    let mut editor = blank();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.edit(&Edit::AddFrame).unwrap();
    let mut project = editor.project();
    project.frames[1].cels[1].cel = Cel::new(1, 1, Point::new(i32::MAX, 0)).unwrap().into();
    let mut editor = Editor::from_project(project.clone()).unwrap();
    assert!(editor.preview_edit(&Edit::MergeDown).is_err());
    assert!(editor.edit(&Edit::MergeDown).is_err());
    assert_eq!(editor.project(), project);
    assert_eq!(editor.revision(), 0);
    assert!(!editor.can_undo());
}

#[test]
fn tag_ranges_follow_inserted_and_deleted_frames() {
    let mut editor = blank();
    editor.edit(&Edit::AddFrame).unwrap();
    editor.edit(&Edit::AddTag(tag("walk", 0, 1))).unwrap();
    editor.edit(&Edit::AddTag(tag("end", 1, 1))).unwrap();
    editor.select_frame(0).unwrap();
    editor.edit(&Edit::AddFrame).unwrap();
    assert_eq!(editor.tags(), &[tag("walk", 0, 2), tag("end", 2, 2)]);
    editor.select_frame(2).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    assert_eq!(editor.tags(), &[tag("walk", 0, 3), tag("end", 2, 3)]);
    editor.edit(&Edit::DeleteFrame).unwrap();
    editor.edit(&Edit::DeleteFrame).unwrap();
    assert_eq!(editor.tags(), &[tag("walk", 0, 1)]);
    assert!(editor.undo());
    assert_eq!(editor.tags(), &[tag("walk", 0, 2), tag("end", 2, 2)]);
    editor
        .edit(&Edit::UpdateTag(1, tag("start", 0, 0)))
        .unwrap();
    editor.edit(&Edit::DeleteTag(0)).unwrap();
    editor.edit(&Edit::MoveFrame(0)).unwrap();
    assert_eq!(editor.tags(), &[tag("start", 0, 0)]);
}

#[test]
fn invalid_timeline_edits_preserve_pixels_and_redo() {
    let mut editor = blank();
    editor.edit(&Edit::AddFrame).unwrap();
    assert!(editor.undo());
    let original = editor.project();
    let revision = editor.revision();
    for edit in [
        Edit::DeleteFrame,
        Edit::MoveFrame(1),
        Edit::SetDuration(0),
        Edit::SetDuration(MAX_DURATION_MS + 1),
        Edit::AddTag(tag("outside", 0, 1)),
        Edit::AddTag(tag(" ", 0, 0)),
        Edit::AddTag(tag("backwards", 1, 0)),
        Edit::UpdateTag(0, tag("missing", 0, 0)),
        Edit::DeleteTag(0),
    ] {
        assert!(editor.preview_edit(&edit).is_err());
        assert!(editor.edit(&edit).is_err());
    }
    assert_eq!(editor.select_frame(1), Err(EngineError::InvalidFrame));
    assert_eq!(editor.composite_frame(1), Err(EngineError::InvalidFrame));
    assert_eq!(editor.frame_duration(1), Err(EngineError::InvalidFrame));
    assert_eq!(editor.project(), original);
    assert_eq!(editor.revision(), revision);
    assert!(editor.redo());
    assert_eq!(editor.frame_count(), 2);
}

#[test]
fn snapshots_reject_malformed_structures_and_enforce_limits() {
    let mut project = blank().project();
    let original = project.clone();
    project.active_frame = 1;
    assert_eq!(project.validate(), Err(EngineError::InvalidFrame));
    project.active_frame = 0;
    project.frames[0].cels.clear();
    assert_eq!(project.validate(), Err(EngineError::InvalidCelCount));
    project.frames = vec![original.frames[0].clone(); MAX_FRAMES];
    project.tags = vec![tag("a", 0, 0); MAX_TAGS];
    let mut editor = Editor::from_project(project.clone()).unwrap();
    assert_eq!(editor.edit(&Edit::AddFrame), Err(EngineError::FrameLimit));
    assert_eq!(
        editor.edit(&Edit::AddTag(tag("b", 0, 0))),
        Err(EngineError::TagLimit)
    );
    project.frames.push(original.frames[0].clone());
    assert_eq!(project.validate(), Err(EngineError::FrameLimit));
    project.frames.pop();
    let shared = Cel::new(257, 256, ORIGIN).unwrap();
    let mut frame = original.frames[0].clone();
    frame.cels[0].cel = shared.into();
    project.frames.fill(frame);
    assert_eq!(project.validate(), Err(EngineError::LayerLimit));
}

#[test]
fn cropped_signed_cels_remain_drawable_and_keep_transparent_rgb() {
    let hidden = [4, 2, 9, 0];
    let mut project = blank().project();
    project.width = 4;
    project.frames[0].cels[0].cel = Cel::from_pixels(2, 1, Point::new(-1, 0), vec![hidden, RED])
        .unwrap()
        .into();
    let mut editor = Editor::from_project(project.clone()).unwrap();
    let edge = Point::new(3, 0);
    let recolored = editor
        .preview(&[Command::Fill {
            at: ORIGIN,
            color: BLUE,
            tolerance: 0,
        }])
        .unwrap();
    assert_eq!(recolored.offset(), Point::new(-1, 0));
    assert_eq!(recolored.pixels(), &[hidden, BLUE]);
    let mask = editor.wand(edge, 0).unwrap();
    assert_eq!(mask.bounds(), (Point::new(1, 0), edge));
    assert!(!editor.apply(&[dot(edge, [0; 4])]).unwrap());
    assert_eq!(editor.project(), project);
    let commands = [Command::Fill {
        at: edge,
        color: BLUE,
        tolerance: 0,
    }];
    let preview = editor.preview(&commands).unwrap();
    assert_eq!(preview.pixels(), &[hidden, RED, BLUE, BLUE, BLUE]);
    editor.apply(&commands).unwrap();
    assert_eq!(editor.cel(), &preview);
    assert!(editor.undo());
    assert_eq!(editor.project(), project);
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(-1, 0), ORIGIN).unwrap(),
        ))
        .unwrap();
    editor
        .edit(&Edit::Transform(Transform::Move(Point::new(1, 0))))
        .unwrap();
    assert_eq!(editor.cel().get(ORIGIN), Some(hidden));
    assert_eq!(editor.composite().get(Point::new(1, 0)), Some(RED));
    assert!(editor.undo());
    assert_eq!(editor.project(), project);
}

#[test]
fn thumbnail_matches_composite_at_output_pixel_centers() {
    let mut editor = Editor::new(Cel::new(6, 4, ORIGIN).unwrap());
    editor
        .apply(&[Command::Fill {
            at: ORIGIN,
            color: BLUE,
            tolerance: 0,
        }])
        .unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.edit(&Edit::SetOpacity(170)).unwrap();
    editor.edit(&Edit::SetCelOpacity(90)).unwrap();
    editor
        .apply(&[dot(Point::new(1, 1), RED), dot(Point::new(3, 3), RED)])
        .unwrap();
    editor.edit(&Edit::AddFrame).unwrap();
    let full = editor.composite_frame(0).unwrap();
    let small = editor.thumbnail(0, 3).unwrap();
    assert_eq!((small.width(), small.height()), (3, 2));
    for y in 0..2 {
        for x in 0..3 {
            assert_eq!(
                small.get(Point::new(x, y)),
                full.get(Point::new(x * 2 + 1, y * 2 + 1))
            );
        }
    }
    assert_eq!(editor.thumbnail(0, u32::MAX).unwrap(), full);
    assert_eq!(editor.thumbnail(1, 0).unwrap().pixels(), &[[0; 4]]);
    assert_eq!(editor.thumbnail(2, 3), Err(EngineError::InvalidFrame));
    assert_eq!(editor.active_frame(), 1);
}
