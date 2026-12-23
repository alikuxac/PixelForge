use pixelforge_engine::{Cel, Command, Edit, Editor, EngineError, Point, Rgba, Selection};

const ORIGIN: Point = Point::new(0, 0);
const BASE: Rgba = [100, 150, 200, 128];

fn solid(width: u32, height: u32, color: Rgba) -> Editor {
    Editor::new(
        Cel::from_pixels(
            width,
            height,
            ORIGIN,
            vec![color; (width * height) as usize],
        )
        .unwrap(),
    )
}

fn shade(from: Point, to: Point, size: u32, amount: i16) -> Command {
    Command::Shade {
        from,
        to,
        size,
        amount,
    }
}

#[test]
fn shading_lightens_or_darkens_rgb_while_preserving_alpha() {
    let mut editor = solid(3, 1, BASE);
    editor
        .apply(&[
            shade(ORIGIN, ORIGIN, 1, 20),
            shade(Point::new(1, 0), Point::new(1, 0), 1, -20),
        ])
        .unwrap();
    assert_eq!(editor.cel().get(ORIGIN), Some([131, 171, 211, 128]));
    assert_eq!(
        editor.cel().get(Point::new(1, 0)),
        Some([80, 120, 160, 128])
    );
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(BASE));
}

#[test]
fn shading_keeps_fully_transparent_rgb_and_zero_strength_is_a_no_op() {
    let transparent = [10, 20, 30, 0];
    let mut editor = solid(1, 1, transparent);
    assert_eq!(editor.apply(&[shade(ORIGIN, ORIGIN, 1, 100)]), Ok(false));
    assert_eq!(editor.cel().get(ORIGIN), Some(transparent));
    let mut editor = solid(1, 1, BASE);
    assert_eq!(editor.apply(&[shade(ORIGIN, ORIGIN, 1, 0)]), Ok(false));
    assert!(!editor.can_undo());
}

#[test]
fn overlapping_stamps_and_segments_shade_each_pixel_once_per_stroke() {
    let mut editor = solid(8, 5, BASE);
    editor
        .apply(&[
            shade(Point::new(1, 2), Point::new(5, 2), 3, -50),
            shade(Point::new(5, 2), Point::new(3, 2), 3, -50),
            shade(Point::new(3, 1), Point::new(3, 3), 3, -50),
        ])
        .unwrap();
    for y in 1..=3 {
        for x in 0..=6 {
            assert_eq!(editor.cel().get(Point::new(x, y)), Some([50, 75, 100, 128]));
        }
    }
    assert_eq!(editor.cel().get(Point::new(7, 2)), Some(BASE));
    editor
        .apply(&[shade(Point::new(3, 2), Point::new(3, 2), 1, -50)])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(3, 2)), Some([25, 38, 50, 128]));
}

#[test]
fn shading_preview_matches_accept_and_one_undo_restores_the_stroke() {
    let mut editor = solid(5, 3, BASE);
    let before = editor.project();
    let edit = Edit::Draw(vec![shade(ORIGIN, Point::new(4, 2), 2, 50)]);
    let preview = editor.preview_edit(&edit).unwrap();
    let prepared = editor.prepare_batch(&[edit]).unwrap();
    assert_eq!(editor.project(), before);
    assert_eq!(editor.accept_batch(prepared), Ok(true));
    assert_eq!(editor.cel(), preview.active_cel());
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.cel(), preview.active_cel());
}

#[test]
fn shading_respects_selection_and_layer_editability() {
    let mut editor = solid(5, 3, BASE);
    let mask = Selection::rectangle(Point::new(1, 1), Point::new(2, 1)).unwrap();
    editor.set_selection(Some(mask.clone())).unwrap();
    let commands = [shade(ORIGIN, Point::new(4, 2), 5, -100)];
    editor.apply(&commands).unwrap();
    for y in 0..3 {
        for x in 0..5 {
            let point = Point::new(x, y);
            let expected = if mask.contains(point) {
                [0, 0, 0, 128]
            } else {
                BASE
            };
            assert_eq!(editor.cel().get(point), Some(expected));
        }
    }
    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert_eq!(editor.apply(&commands), Err(EngineError::LockedLayer));
    editor.edit(&Edit::SetLocked(false)).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(editor.apply(&commands), Err(EngineError::HiddenLayer));
}

#[test]
fn invalid_shading_parameters_reject_the_entire_normal_or_tiled_batch() {
    for (size, amount) in [(0, 20), (65, 20), (1, -101), (1, 101)] {
        for tiled in [false, true] {
            let mut editor = solid(2, 2, BASE);
            let before = editor.project();
            let commands = vec![
                Command::Line {
                    from: ORIGIN,
                    to: ORIGIN,
                    color: [255; 4],
                },
                shade(ORIGIN, ORIGIN, size, amount),
            ];
            let edit = if tiled {
                Edit::DrawTiled(commands)
            } else {
                Edit::Draw(commands)
            };
            assert_eq!(editor.edit(&edit), Err(EngineError::InvalidEffect));
            assert_eq!(editor.project(), before);
            assert!(!editor.can_undo());
        }
    }
}

#[test]
fn a_tiled_shading_brush_wraps_and_deduplicates_on_small_canvases() {
    let mut editor = solid(2, 2, BASE);
    let edit = Edit::DrawTiled(vec![
        shade(ORIGIN, ORIGIN, 64, -50),
        shade(ORIGIN, Point::new(1, 1), 64, -50),
    ]);
    let preview = editor.preview_edit(&edit).unwrap();
    editor.edit(&edit).unwrap();
    assert_eq!(editor.cel(), preview.active_cel());
    for y in 0..2 {
        for x in 0..2 {
            assert_eq!(editor.cel().get(Point::new(x, y)), Some([50, 75, 100, 128]));
        }
    }
}

#[test]
fn normal_shading_clips_wide_brushes_and_tiled_shading_obeys_selection() {
    let mut editor = solid(4, 4, BASE);
    editor.apply(&[shade(ORIGIN, ORIGIN, 3, 100)]).unwrap();
    assert_eq!(
        editor.cel().get(Point::new(1, 1)),
        Some([255, 255, 255, 128])
    );
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(BASE));
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(3, 3), Point::new(3, 3)).unwrap(),
        ))
        .unwrap();
    editor
        .edit(&Edit::DrawTiled(vec![shade(ORIGIN, ORIGIN, 3, -100)]))
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some([0, 0, 0, 128]));
    assert_eq!(editor.cel().get(ORIGIN), Some([255, 255, 255, 128]));
}

#[test]
fn a_different_command_or_strength_starts_a_new_shading_pass() {
    for middle in [
        shade(ORIGIN, ORIGIN, 1, 0),
        Command::Line {
            from: Point::new(1, 0),
            to: Point::new(1, 0),
            color: BASE,
        },
    ] {
        let mut editor = solid(2, 1, BASE);
        editor
            .apply(&[
                shade(ORIGIN, ORIGIN, 1, -50),
                middle,
                shade(ORIGIN, ORIGIN, 1, -50),
            ])
            .unwrap();
        assert_eq!(editor.cel().get(ORIGIN), Some([25, 38, 50, 128]));
    }
}

#[test]
fn an_extremely_long_tiled_shading_command_is_rejected_before_rasterizing() {
    let mut editor = solid(2, 1, BASE);
    let before = editor.project();
    let edit = Edit::DrawTiled(vec![shade(ORIGIN, Point::new(i32::MAX, 0), 64, -50)]);
    assert!(matches!(
        editor.edit(&edit),
        Err(EngineError::RasterWorkLimitExceeded { .. })
    ));
    assert_eq!(editor.project(), before);
    assert!(!editor.can_undo());
}

#[test]
fn shading_a_signed_offset_cel_preserves_unvisited_off_canvas_pixels() {
    let mut editor = solid(4, 4, BASE);
    editor.edit(&Edit::MovePixels(Point::new(-1, -1))).unwrap();
    let before = editor.project();
    editor.apply(&[shade(ORIGIN, ORIGIN, 1, -100)]).unwrap();
    assert_eq!(editor.cel().get(ORIGIN), Some([0, 0, 0, 128]));
    assert_eq!(editor.cel().get(Point::new(-1, -1)), Some(BASE));
    assert_eq!(editor.cel().get(Point::new(2, 2)), Some(BASE));
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn even_shading_brushes_accept_padded_centers_and_reflect_exactly_at_edges() {
    for size in [2, 4, 64] {
        for point in [ORIGIN, Point::new(1, 3), Point::new(7, 7), Point::new(0, 7)] {
            let mut original = solid(8, 8, BASE);
            original.apply(&[shade(point, point, size, -50)]).unwrap();
            for axes in [[true, false], [false, true], [true, true]] {
                let mirrored = Point::new(
                    if axes[0] { 8 - point.x } else { point.x },
                    if axes[1] { 8 - point.y } else { point.y },
                );
                let mut reflected = solid(8, 8, BASE);
                let command = shade(mirrored, mirrored, size, -50);
                let preview = reflected.preview(&[command]).unwrap();
                reflected.apply(&[command]).unwrap();
                assert_eq!(reflected.cel(), &preview);
                for y in 0..8 {
                    for x in 0..8 {
                        let expected = Point::new(
                            if axes[0] { 7 - x } else { x },
                            if axes[1] { 7 - y } else { y },
                        );
                        assert_eq!(
                            reflected.cel().get(Point::new(x, y)),
                            original.cel().get(expected),
                            "size {size}, point {point:?}, axes {axes:?}, pixel {x},{y}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn shading_padding_does_not_allow_brushes_wholly_outside_the_canvas() {
    for (point, size) in [
        (Point::new(-1, 0), 2),
        (Point::new(9, 0), 2),
        (Point::new(0, 9), 2),
        (Point::new(8, 0), 1),
        (Point::new(i32::MAX, 0), 64),
    ] {
        let mut editor = solid(8, 8, BASE);
        let before = editor.project();
        assert_eq!(
            editor.apply(&[shade(ORIGIN, point, size, -50)]),
            Err(EngineError::CoordinateOutOfBounds { point })
        );
        assert_eq!(editor.project(), before);
        assert!(!editor.can_undo());
    }
}

#[test]
fn shading_at_a_canvas_edge_keeps_stored_off_canvas_pixels_unchanged() {
    let mut editor = solid(4, 4, BASE);
    editor.edit(&Edit::MovePixels(Point::new(-1, -1))).unwrap();
    editor.apply(&[shade(ORIGIN, ORIGIN, 2, -100)]).unwrap();
    assert_eq!(editor.cel().get(ORIGIN), Some([0, 0, 0, 128]));
    for point in [Point::new(-1, -1), Point::new(-1, 0), Point::new(0, -1)] {
        assert_eq!(editor.cel().get(point), Some(BASE));
    }
}
