use pixelforge_engine::{
    BlendMode, Cel, Command, Edit, Editor, EngineError, MAX_LAYERS, Point, Rgba, Selection,
    Transform,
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

fn select(editor: &mut Editor, from: Point, to: Point) {
    editor
        .set_selection(Some(Selection::rectangle(from, to).unwrap()))
        .unwrap();
}

#[test]
fn layers_duplicate_independently_and_reorder_in_final_index_order() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    editor.edit(&Edit::RenameLayer("base".into())).unwrap();
    editor.edit(&Edit::DuplicateLayer).unwrap();
    assert_eq!(editor.active_layer(), 1);
    assert_eq!(editor.layers()[1].name(), "base copy");
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
    editor.apply(&[dot(ORIGIN, BLUE)]).unwrap();
    assert_eq!(editor.layers()[0].cel().get(ORIGIN), Some(RED));
    assert_eq!(editor.composite().get(ORIGIN), Some(BLUE));
    editor.edit(&Edit::MoveLayer(0)).unwrap();
    assert_eq!(editor.active_layer(), 0);
    assert_eq!(editor.cel().get(ORIGIN), Some(BLUE));
    assert_eq!(editor.composite().get(ORIGIN), Some(RED));
    editor.edit(&Edit::DeleteLayer).unwrap();
    assert_eq!(editor.layers().len(), 1);
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
    assert!(editor.undo());
    assert_eq!(editor.layers().len(), 2);
    assert_eq!(editor.cel().get(ORIGIN), Some(BLUE));
    assert!(editor.undo());
    assert_eq!(editor.active_layer(), 1);
    assert_eq!(editor.composite().get(ORIGIN), Some(BLUE));
    assert!(editor.redo());
    assert!(editor.redo());
    assert_eq!(editor.layers().len(), 1);
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
}

#[test]
fn selection_and_layer_switches_are_transient_and_do_not_discard_redo() {
    let mut editor = blank(2, 1);
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    assert!(editor.undo());
    let rev = editor.revision();
    select(&mut editor, ORIGIN, ORIGIN);
    editor.select_layer(0).unwrap();
    assert!(editor.selection().unwrap().contains(ORIGIN));
    assert_eq!(editor.revision(), rev);
    assert!(editor.redo());
    assert_eq!(editor.active_layer(), 1);
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
    assert!(editor.selection().unwrap().contains(ORIGIN));
}

#[test]
fn visibility_and_opacity_change_the_composite_and_never_rewrite_source_pixels() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, BLUE)]).unwrap();
    let rev = editor.revision();
    let preview = editor.preview_edit(&Edit::SetOpacity(128)).unwrap();
    assert_eq!(preview.composite().pixels(), &[[127, 0, 128, 255]]);
    assert_eq!(editor.revision(), rev);
    assert_eq!(editor.layers()[1].opacity(), 255);
    editor.edit(&Edit::SetOpacity(128)).unwrap();
    assert_eq!(preview.composite(), &editor.composite());
    assert_eq!(editor.cel().get(ORIGIN), Some(BLUE));
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(editor.composite().get(ORIGIN), Some(RED));
    editor.select_layer(0).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(editor.composite().get(ORIGIN), Some(CLEAR));
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(editor.composite(), *preview.composite());
}

#[test]
fn merge_bakes_both_opacities_and_undo_restores_both_full_layers() {
    let mut editor = blank(2, 1);
    editor
        .apply(&[dot(ORIGIN, RED), dot(Point::new(1, 0), [1, 2, 3, 0])])
        .unwrap();
    editor.edit(&Edit::SetOpacity(128)).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, [0, 0, 255, 128])]).unwrap();
    editor.edit(&Edit::SetOpacity(128)).unwrap();
    let layers = editor.layers().to_vec();
    let visible = editor.composite();
    assert_eq!(visible.get(ORIGIN), Some([153, 0, 102, 160]));
    let preview = editor.preview_edit(&Edit::MergeDown).unwrap();
    assert_eq!(preview.composite(), &visible);
    assert_eq!(editor.layers(), layers);
    editor.edit(&Edit::MergeDown).unwrap();
    assert_eq!(editor.layers().len(), 1);
    assert_eq!(editor.layers()[0].opacity(), 255);
    assert_eq!(editor.composite(), visible);
    assert!(editor.undo());
    assert_eq!(editor.layers(), layers);
    assert_eq!(editor.active_layer(), 1);
    assert!(editor.redo());
    assert_eq!(editor.composite(), visible);
}

#[test]
fn merge_preserves_signed_pixels_beyond_the_clipped_canvas() {
    let cel = Cel::from_pixels(2, 1, Point::new(-1, 0), vec![RED, BLUE]).unwrap();
    let mut editor = Editor::new(cel);
    assert_eq!(editor.composite().pixels(), &[BLUE, CLEAR]);
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(Point::new(1, 0), RED)]).unwrap();
    editor.edit(&Edit::MergeDown).unwrap();
    assert_eq!(editor.cel().offset(), Point::new(-1, 0));
    assert_eq!(editor.cel().pixels(), &[RED, BLUE, RED]);
    assert_eq!(editor.composite().pixels(), &[BLUE, RED]);
    select(&mut editor, Point::new(-1, 0), Point::new(-1, 0));
    editor
        .edit(&Edit::Transform(Transform::Move(Point::new(1, 0))))
        .unwrap();
    assert_eq!(editor.composite().pixels(), &[RED, RED]);
}

#[test]
fn invalid_layer_operations_preserve_revision_layer_and_redo() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    assert!(editor.undo());
    let rev = editor.revision();
    let original = editor.layers().to_vec();
    for edit in [
        Edit::DeleteLayer,
        Edit::MoveLayer(1),
        Edit::MergeDown,
        Edit::RenameLayer(" ".into()),
        Edit::RenameLayer("a".repeat(129)),
        Edit::Transform(Transform::RotateCw),
        Edit::ClearSelectionPixels,
    ] {
        assert!(editor.preview_edit(&edit).is_err());
        assert!(editor.edit(&edit).is_err());
    }
    assert_eq!(editor.select_layer(1), Err(EngineError::InvalidLayer));
    for edit in [
        Edit::SetLocked(false),
        Edit::SetVisible(true),
        Edit::SetOpacity(255),
        Edit::MoveLayer(0),
    ] {
        assert!(!editor.edit(&edit).unwrap());
    }
    assert_eq!(editor.revision(), rev);
    assert_eq!(editor.layers(), original);
    assert!(editor.redo());
    assert_eq!(editor.cel().get(ORIGIN), Some(RED));
}

#[test]
fn locks_and_hidden_layers_guard_previews_and_real_edits() {
    let mut editor = blank(2, 1);
    editor.edit(&Edit::AddLayer).unwrap();
    select(&mut editor, ORIGIN, ORIGIN);
    let commands = [dot(ORIGIN, RED)];
    editor.edit(&Edit::SetLocked(true)).unwrap();
    let rev = editor.revision();
    for edit in [
        Edit::Draw(commands.to_vec()),
        Edit::MergeDown,
        Edit::MoveLayer(0),
        Edit::DeleteLayer,
        Edit::RenameLayer("test".into()),
        Edit::SetOpacity(0),
        Edit::Transform(Transform::FlipHorizontal),
        Edit::ClearSelectionPixels,
    ] {
        assert!(matches!(
            editor.preview_edit(&edit),
            Err(EngineError::LockedLayer)
        ));
        assert_eq!(editor.edit(&edit), Err(EngineError::LockedLayer));
    }
    assert_eq!(editor.preview(&commands), Err(EngineError::LockedLayer));
    assert_eq!(editor.apply(&commands), Err(EngineError::LockedLayer));
    assert_eq!(editor.revision(), rev);
    editor.edit(&Edit::SetVisible(false)).unwrap();
    editor.edit(&Edit::SetLocked(false)).unwrap();
    assert_eq!(editor.apply(&commands), Err(EngineError::HiddenLayer));
    assert_eq!(editor.preview(&commands), Err(EngineError::HiddenLayer));
    assert_eq!(editor.edit(&Edit::MergeDown), Err(EngineError::HiddenLayer));
    editor.edit(&Edit::SetVisible(true)).unwrap();
    editor.select_layer(0).unwrap();
    editor.edit(&Edit::SetLocked(true)).unwrap();
    editor.select_layer(1).unwrap();
    assert_eq!(editor.edit(&Edit::MergeDown), Err(EngineError::LockedLayer));
    assert_eq!(editor.layers().len(), 2);
}

#[test]
fn transform_undo_redo_include_the_mask_and_off_canvas_pixels() {
    let hidden = [17, 85, 24, 0];
    let mut editor = Editor::new(Cel::from_pixels(3, 1, ORIGIN, vec![RED, hidden, BLUE]).unwrap());
    select(&mut editor, ORIGIN, Point::new(1, 0));
    let before = editor.cel().clone();
    let mask = editor.selection().cloned();
    let transform = Edit::Transform(Transform::Move(Point::new(-2, 0)));
    let preview = editor.preview_edit(&transform).unwrap();
    assert_eq!(
        preview.active_cel().pixels(),
        &[RED, hidden, CLEAR, CLEAR, BLUE]
    );
    assert_eq!(preview.selection().unwrap().origin(), Point::new(-2, 0));
    assert_eq!(editor.cel(), &before);
    assert_eq!(editor.selection(), mask.as_ref());
    assert!(editor.edit(&transform).unwrap());
    assert_eq!(editor.composite(), *preview.composite());
    editor.set_selection(None).unwrap();
    assert!(editor.undo());
    assert_eq!(editor.selection(), mask.as_ref());
    assert_eq!(editor.cel(), &before);
    assert!(editor.redo());
    assert_eq!(editor.cel(), preview.active_cel());
    assert_eq!(editor.selection(), preview.selection());
    assert_eq!(editor.revision(), 3);
}

#[test]
fn moveless_and_invalid_transforms_leave_redo_intact() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    select(&mut editor, ORIGIN, ORIGIN);
    editor.edit(&Edit::ClearSelectionPixels).unwrap();
    assert!(editor.undo());
    let rev = editor.revision();
    for transform in [
        Transform::Move(ORIGIN),
        Transform::FlipHorizontal,
        Transform::RotateCw,
        Transform::Resize {
            width: 1,
            height: 1,
        },
    ] {
        assert!(!editor.edit(&Edit::Transform(transform)).unwrap());
    }
    for transform in [
        Transform::Move(Point::new(i32::MAX, 0)),
        Transform::Resize {
            width: 0,
            height: 1,
        },
    ] {
        assert!(editor.edit(&Edit::Transform(transform)).is_err());
    }
    assert_eq!(editor.revision(), rev);
    assert!(editor.redo());
    assert_eq!(editor.cel().get(ORIGIN), Some(CLEAR));
    assert!(editor.selection().is_some());
}

#[test]
fn masked_draw_and_clear_preserve_holes_and_block_disconnected_fill() {
    // The U-shaped wand is connected via the bottom row. A colored barrier
    // across that row leaves the two upper arms disconnected for flood fill.
    let source = Cel::from_pixels(
        3,
        3,
        ORIGIN,
        vec![RED, CLEAR, RED, RED, CLEAR, RED, RED, RED, RED],
    )
    .unwrap();
    let mut editor = blank(3, 3);
    editor.apply(&[dot(Point::new(1, 2), BLUE)]).unwrap();
    editor
        .set_selection(Some(Selection::wand(&source, ORIGIN, 0).unwrap()))
        .unwrap();
    let fill = Command::Fill {
        at: ORIGIN,
        color: RED,
        tolerance: 0,
    };
    let outside = Command::Fill {
        at: Point::new(1, 0),
        color: BLUE,
        tolerance: 0,
    };
    let preview = editor.preview(&[fill, outside]).unwrap();
    assert_eq!(
        preview.pixels(),
        &[RED, CLEAR, CLEAR, RED, CLEAR, CLEAR, RED, BLUE, CLEAR]
    );
    editor.apply(&[fill, outside]).unwrap();
    assert_eq!(editor.cel(), &preview);
    let end = Point::new(2, 2);
    for command in [
        Command::Rectangle {
            from: ORIGIN,
            to: end,
            filled: true,
            color: BLUE,
        },
        Command::Line {
            from: ORIGIN,
            to: end,
            color: RED,
        },
        Command::Ellipse {
            from: ORIGIN,
            to: end,
            filled: true,
            color: BLUE,
        },
    ] {
        editor.apply(&[command]).unwrap();
        assert_eq!(editor.cel().get(Point::new(1, 1)), Some(CLEAR));
        assert_eq!(editor.cel().get(Point::new(1, 0)), Some(CLEAR));
    }
    let before = editor.cel().clone();
    editor.edit(&Edit::ClearSelectionPixels).unwrap();
    assert_eq!(editor.cel().pixels(), &[CLEAR; 9]);
    assert!(editor.undo());
    assert_eq!(editor.cel(), &before);
}

#[test]
fn extreme_offsets_and_huge_unions_fail_without_losing_layers() {
    let pos = Point::new(i32::MAX, i32::MAX);
    let mut editor = Editor::new(Cel::from_pixels(1, 1, pos, vec![RED]).unwrap());
    assert_eq!(editor.composite().pixels(), &[CLEAR]);
    editor.edit(&Edit::DuplicateLayer).unwrap();
    editor.edit(&Edit::MergeDown).unwrap();
    assert_eq!(editor.cel().get(pos), Some(RED));
    editor.edit(&Edit::AddLayer).unwrap();
    let rev = editor.revision();
    assert!(editor.edit(&Edit::MergeDown).is_err());
    assert_eq!(editor.layers().len(), 2);
    assert_eq!(editor.revision(), rev);
    assert!(editor.undo());
    assert_eq!(editor.cel().get(pos), Some(RED));
}

#[test]
fn layer_limit_still_allows_undo_and_redo() {
    let mut editor = blank(1, 1);
    for _ in 1..MAX_LAYERS {
        editor.edit(&Edit::DuplicateLayer).unwrap();
    }
    assert_eq!(editor.edit(&Edit::AddLayer), Err(EngineError::LayerLimit));
    assert_eq!(
        editor.edit(&Edit::DuplicateLayer),
        Err(EngineError::LayerLimit)
    );
    assert!(editor.undo());
    assert_eq!(editor.layers().len(), MAX_LAYERS - 1);
    assert!(editor.redo());
    assert_eq!(editor.layers().len(), MAX_LAYERS);
}

#[test]
fn blend_modes_change_the_composite_not_just_the_stored_setting() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, [200, 100, 50, 255])]).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, [100, 200, 150, 255])]).unwrap();
    let normal = editor.composite().get(ORIGIN).unwrap();
    assert_eq!(normal, [100, 200, 150, 255]);

    editor
        .edit(&Edit::SetBlendMode(BlendMode::Multiply))
        .unwrap();
    let multiplied = editor.composite().get(ORIGIN).unwrap();
    assert_eq!(multiplied, [78, 78, 29, 255]);
    assert_ne!(multiplied, normal);

    editor.edit(&Edit::SetBlendMode(BlendMode::Screen)).unwrap();
    assert_eq!(
        editor.composite().get(ORIGIN).unwrap(),
        [222, 222, 171, 255]
    );

    editor
        .edit(&Edit::SetBlendMode(BlendMode::Difference))
        .unwrap();
    assert_eq!(
        editor.composite().get(ORIGIN).unwrap(),
        [100, 100, 100, 255]
    );

    // Undo returns to the previous mode and its composite.
    assert!(editor.undo());
    assert_eq!(
        editor.composite().get(ORIGIN).unwrap(),
        [222, 222, 171, 255]
    );
    assert_eq!(editor.layers()[1].blend_mode(), BlendMode::Screen);
}

#[test]
fn blend_mode_leaves_transparent_destination_untouched() {
    let mut editor = blank(2, 1);
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, [100, 200, 150, 255])]).unwrap();
    editor
        .edit(&Edit::SetBlendMode(BlendMode::Multiply))
        .unwrap();
    // Nothing underneath: a blend mode must not darken against empty space.
    assert_eq!(
        editor.composite().get(ORIGIN).unwrap(),
        [100, 200, 150, 255]
    );
    assert_eq!(editor.composite().get(Point::new(1, 0)).unwrap(), CLEAR);
}

#[test]
fn blend_mode_survives_merge_down() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, [200, 100, 50, 255])]).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, [100, 200, 150, 255])]).unwrap();
    editor
        .edit(&Edit::SetBlendMode(BlendMode::Multiply))
        .unwrap();
    let expected = editor.composite().get(ORIGIN).unwrap();
    editor.edit(&Edit::MergeDown).unwrap();
    assert_eq!(editor.layers().len(), 1);
    assert_eq!(editor.cel().get(ORIGIN).unwrap(), expected);
}

#[test]
fn clipped_layer_only_shows_where_the_layer_below_is_opaque() {
    let mut editor = blank(3, 1);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor
        .apply(&[Command::Line {
            from: Point::new(0, 0),
            to: Point::new(2, 0),
            color: BLUE,
        }])
        .unwrap();
    // Unclipped, the blue layer covers the whole row.
    assert_eq!(editor.composite().get(Point::new(2, 0)), Some(BLUE));
    editor.edit(&Edit::SetClipped(true)).unwrap();
    assert_eq!(editor.composite().get(Point::new(0, 0)), Some(BLUE));
    assert_eq!(editor.composite().get(Point::new(1, 0)), Some(CLEAR));
    assert_eq!(editor.composite().get(Point::new(2, 0)), Some(CLEAR));
    // The layer's own pixels are untouched by the clip.
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(BLUE));
}

#[test]
fn clipped_layer_follows_a_partially_transparent_base() {
    let mut editor = blank(2, 1);
    editor
        .apply(&[dot(Point::new(0, 0), [255, 0, 0, 128])])
        .unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor
        .apply(&[Command::Line {
            from: Point::new(0, 0),
            to: Point::new(1, 0),
            color: BLUE,
        }])
        .unwrap();
    editor.edit(&Edit::SetClipped(true)).unwrap();
    // Half-opaque base gives half-opaque blue over it, not full blue.
    let clipped = editor.composite().get(Point::new(0, 0)).unwrap();
    assert_eq!(clipped[3], 192, "half-opaque base plus half-clipped blue");
    assert_ne!(clipped, BLUE);
    assert_eq!(editor.composite().get(Point::new(1, 0)), Some(CLEAR));
}

#[test]
fn a_clipped_layer_with_no_base_is_invisible() {
    let mut editor = blank(1, 1);
    editor.edit(&Edit::AddLayer).unwrap();
    editor.apply(&[dot(ORIGIN, BLUE)]).unwrap();
    editor.edit(&Edit::SetClipped(true)).unwrap();
    // Bottom layer cannot clip to anything, so it must not paint.
    assert_eq!(editor.composite().get(ORIGIN), Some(CLEAR));
    assert_eq!(editor.cel().get(ORIGIN), Some(BLUE));
}

#[test]
fn clipping_is_undoable_and_survives_merge_down() {
    let mut editor = blank(2, 1);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor.edit(&Edit::AddLayer).unwrap();
    editor
        .apply(&[Command::Line {
            from: Point::new(0, 0),
            to: Point::new(1, 0),
            color: BLUE,
        }])
        .unwrap();
    editor.edit(&Edit::SetClipped(true)).unwrap();
    let expected = editor.composite().get(Point::new(1, 0)).unwrap();
    assert_eq!(expected, CLEAR);
    assert!(editor.undo());
    assert_eq!(editor.composite().get(Point::new(1, 0)), Some(BLUE));
    assert!(editor.redo());
    editor.edit(&Edit::MergeDown).unwrap();
    assert_eq!(editor.layers().len(), 1);
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(BLUE));
}
