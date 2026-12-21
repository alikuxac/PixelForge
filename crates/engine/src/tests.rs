use super::*;

const CLEAR: Rgba = [0; 4];
const INK: Rgba = [213, 97, 52, 37];

fn dot(at: Point, color: Rgba) -> Command {
    Command::Line {
        from: at,
        to: at,
        color,
    }
}

fn blank(width: u32, height: u32) -> Editor {
    Editor::new(Cel::new(width, height, Point::new(0, 0)).unwrap())
}

fn assert_pattern(cel: &Cel, rows: &[&str]) {
    assert_eq!(cel.height() as usize, rows.len());
    for (i, row) in cel.pixels().chunks_exact(cel.width() as usize).enumerate() {
        let expected: Vec<_> = rows[i]
            .bytes()
            .map(|b| if b == b'#' { INK } else { CLEAR })
            .collect();
        assert_eq!(row, expected, "row {i}");
    }
}

#[test]
fn invalid_sizes_offsets_and_buffers_are_rejected() {
    let origin = Point::new(0, 0);
    for (width, height) in [(0, 2), (1, 0), (u32::MAX, u32::MAX), (32_768, 32_768)] {
        assert!(Cel::new(width, height, origin).is_err());
    }
    for count in [3, 5] {
        assert!(Cel::from_pixels(2, 2, origin, vec![INK; count]).is_err());
    }
    assert!(Cel::new(2, 1, Point::new(i32::MAX, 0)).is_err());
    assert!(Cel::new(1, 2, Point::new(0, i32::MAX)).is_err());
}

#[test]
fn sampling_preserves_off_canvas_and_transparent_rgb_in_row_order() {
    let hidden = [50, 60, 70, 0];
    let origin = Point::new(-1, -1);
    let cel = Cel::from_pixels(2, 2, origin, vec![hidden, INK, CLEAR, [255; 4]]).unwrap();
    assert_eq!(cel.offset(), origin);
    assert_eq!(cel.get(origin), Some(hidden));
    assert_eq!(cel.get(Point::new(0, -1)), Some(INK));
    assert_eq!(cel.get(Point::new(-1, 0)), Some(CLEAR));
    assert_eq!(cel.get(Point::new(0, 0)), Some([255; 4]));
    assert_eq!(cel.get(Point::new(1, -1)), None);
    assert_eq!(cel.get(Point::new(-2, 0)), None);
    assert_eq!(cel.get(Point::new(i32::MAX, i32::MIN)), None);
}

#[test]
fn lines_include_endpoints_in_every_octant_and_are_reversible() {
    let editor = blank(5, 5);
    let center = Point::new(2, 2);
    for x in 0..5 {
        for y in 0..5 {
            let end = Point::new(x, y);
            let line = |from, to| {
                editor
                    .preview(&[Command::Line {
                        from,
                        to,
                        color: INK,
                    }])
                    .unwrap()
            };
            let cel = line(center, end);
            assert_eq!(cel, line(end, center));
            assert_eq!(cel.get(center), Some(INK));
            assert_eq!(cel.get(end), Some(INK));
            let expected = x.abs_diff(2).max(y.abs_diff(2)) + 1;
            assert_eq!(
                cel.pixels().iter().filter(|&&p| p == INK).count(),
                expected as usize
            );
        }
    }
}

#[test]
fn rectangles_use_inclusive_corners_and_respect_negative_offsets() {
    let editor = Editor::new(Cel::new(6, 4, Point::new(-2, -1)).unwrap());
    let rect = |filled| {
        editor
            .preview(&[Command::Rectangle {
                from: Point::new(2, 1),
                to: Point::new(-1, -1),
                color: INK,
                filled,
            }])
            .unwrap()
    };
    assert_pattern(&rect(false), &[".####.", ".#..#.", ".####.", "......"]);
    assert_pattern(&rect(true), &[".####.", ".####.", ".####.", "......"]);
}

#[test]
fn ellipses_are_symmetric_with_closed_outlines_and_solid_interiors() {
    let editor = blank(5, 5);
    let ellipse = |filled| {
        editor
            .preview(&[Command::Ellipse {
                from: Point::new(4, 4),
                to: Point::new(0, 0),
                color: INK,
                filled,
            }])
            .unwrap()
    };
    assert_pattern(
        &ellipse(false),
        &["..#..", ".#.#.", "#...#", ".#.#.", "..#.."],
    );
    assert_pattern(
        &ellipse(true),
        &["..#..", ".###.", "#####", ".###.", "..#.."],
    );
}

#[test]
fn even_sized_ellipses_cover_the_inclusive_pixel_bounds() {
    for (width, height) in [(2, 2), (2, 4)] {
        let editor = blank(width, height);
        for filled in [false, true] {
            let cel = editor
                .preview(&[Command::Ellipse {
                    from: Point::new(0, 0),
                    to: Point::new(width as i32 - 1, height as i32 - 1),
                    color: INK,
                    filled,
                }])
                .unwrap();
            assert!(
                cel.pixels().iter().all(|&pixel| pixel == INK),
                "expected {width}x{height} ellipse with filled={filled} to include all bounded pixels"
            );
        }
    }
}

#[test]
fn ellipses_touch_all_edges_with_no_empty_rows_or_columns() {
    for width in 1..=17 {
        for height in 1..=17 {
            let editor = blank(width, height);
            for filled in [false, true] {
                let cel = editor
                    .preview(&[Command::Ellipse {
                        from: Point::new(0, 0),
                        to: Point::new(width as i32 - 1, height as i32 - 1),
                        color: INK,
                        filled,
                    }])
                    .unwrap();
                let pixel = |x: u32, y: u32| cel.pixels()[(y * width + x) as usize];
                for y in 0..height {
                    assert!(
                        (0..width).any(|x| pixel(x, y) == INK),
                        "empty row {y} in {width}x{height}, filled={filled}"
                    );
                    for x in 0..width {
                        assert_eq!(pixel(x, y), pixel(width - 1 - x, y));
                        assert_eq!(pixel(x, y), pixel(x, height - 1 - y));
                    }
                }
                for x in 0..width {
                    assert!(
                        (0..height).any(|y| pixel(x, y) == INK),
                        "empty column {x} in {width}x{height}, filled={filled}"
                    );
                }
            }
        }
    }
}

#[test]
fn thin_shapes_and_single_points_still_paint_their_bounds() {
    let editor = blank(4, 5);
    let from = Point::new(3, 0);
    for filled in [true, false] {
        for to in [from, Point::new(3, 4), Point::new(0, 0)] {
            let line = Command::Line {
                from,
                to,
                color: INK,
            };
            let rect = Command::Rectangle {
                from,
                to,
                color: INK,
                filled,
            };
            let ellipse = Command::Ellipse {
                from,
                to,
                color: INK,
                filled,
            };
            assert_eq!(editor.preview(&[line]), editor.preview(&[rect]));
            assert_eq!(editor.preview(&[line]), editor.preview(&[ellipse]));
        }
    }
}

#[test]
fn fill_compares_all_channels_and_cannot_cross_diagonals_or_row_edges() {
    let barrier = [1, 2, 3, 0];
    let cel = Cel::from_pixels(
        3,
        3,
        Point::new(-2, 4),
        vec![
            CLEAR, CLEAR, CLEAR, barrier, CLEAR, barrier, CLEAR, barrier, CLEAR,
        ],
    )
    .unwrap();
    let editor = Editor::new(cel);
    let preview = editor
        .preview(&[Command::Fill {
            at: Point::new(-2, 4),
            color: INK,
            tolerance: 0,
        }])
        .unwrap();
    assert_eq!(
        preview.pixels(),
        &[INK, INK, INK, barrier, INK, barrier, CLEAR, barrier, CLEAR,]
    );
}

#[test]
fn batches_preview_and_commit_in_order_then_undo_and_redo_exactly() {
    let start = Point::new(i32::MIN, i32::MAX - 1);
    let end = Point::new(i32::MIN + 1, i32::MAX);
    let original = Cel::from_pixels(2, 2, start, vec![[20, 40, 70, 0]; 4]).unwrap();
    let mut editor = Editor::new(original.clone());
    let edits = [
        Command::Fill {
            at: end,
            color: INK,
            tolerance: 0,
        },
        Command::Line {
            from: start,
            to: end,
            color: CLEAR,
        },
    ];
    let preview = editor.preview(&edits).unwrap();
    assert_eq!(preview.pixels(), &[CLEAR, INK, INK, CLEAR]);
    assert_eq!(editor.cel(), &original);
    assert!(!editor.can_undo());
    assert_eq!(editor.revision(), 0);
    assert!(editor.apply(&edits).unwrap());
    assert_eq!(editor.cel(), &preview);
    assert_eq!(editor.revision(), 1);
    assert!(editor.undo());
    assert!(!editor.undo());
    assert_eq!(editor.cel(), &original);
    assert_eq!(editor.revision(), 2);
    assert!(editor.redo());
    assert!(!editor.redo());
    assert_eq!(editor.cel(), &preview);
    assert_eq!(editor.revision(), 3);
}

#[test]
fn invalid_and_no_op_batches_preserve_pixels_revision_and_redo() {
    let mut editor = blank(2, 2);
    let at = Point::new(0, 0);
    let draw = dot(at, INK);
    editor.apply(&[draw]).unwrap();
    editor.undo();
    let before = editor.cel().clone();
    let outside = Point::new(i32::MAX, i32::MIN);
    for bad in [
        Command::Line {
            from: outside,
            to: at,
            color: INK,
        },
        Command::Rectangle {
            from: at,
            to: outside,
            color: INK,
            filled: true,
        },
        Command::Ellipse {
            from: outside,
            to: at,
            color: INK,
            filled: false,
        },
        Command::Fill {
            at: outside,
            color: INK,
            tolerance: 0,
        },
    ] {
        assert!(editor.preview(&[draw, bad]).is_err());
        assert!(editor.apply(&[draw, bad]).is_err());
    }
    assert!(!editor.apply(&[]).unwrap());
    assert!(
        !editor
            .apply(&[Command::Fill {
                at,
                color: CLEAR,
                tolerance: 0
            }])
            .unwrap()
    );
    assert!(!editor.apply(&[draw, dot(at, CLEAR)]).unwrap());
    assert_eq!(editor.cel(), &before);
    assert_eq!(editor.revision(), 2);
    assert!(editor.can_redo());
    assert!(!editor.can_undo());
    assert!(editor.apply(&[dot(Point::new(1, 1), INK)]).unwrap());
    assert!(!editor.can_redo());
}

#[test]
fn five_small_fills_share_one_history_entry() {
    let mut editor = blank(4, 3);
    let edits = [INK, CLEAR, INK, CLEAR, INK].map(|color| Command::Fill {
        at: Point::new(0, 0),
        color,
        tolerance: 0,
    });
    assert!(editor.apply(&edits).unwrap());
    assert_eq!(editor.cel().pixels(), &[INK; 12]);
    assert!(editor.undo());
    assert_eq!(editor.cel().pixels(), &[CLEAR; 12]);
    assert!(!editor.can_undo());
}

#[test]
fn excessive_command_counts_and_raster_work_are_rejected() {
    let mut editor = blank(512, 512);
    let at = Point::new(0, 0);
    assert!(editor.apply(&vec![dot(at, INK); 100_000]).is_err());
    assert!(
        editor
            .apply(
                &[Command::Fill {
                    at,
                    color: INK,
                    tolerance: 0
                }; 1000]
            )
            .is_err()
    );
    let ellipse = Command::Ellipse {
        from: Point::new(0, 0),
        to: Point::new(511, 511),
        color: INK,
        filled: false,
    };
    assert!(editor.apply(&[ellipse; 257]).is_err());
    assert_eq!(editor.revision(), 0);
    assert_eq!(editor.cel().get(at), Some(CLEAR));
}

#[test]
fn history_entry_limit_evicts_oldest_change_without_breaking_redo() {
    let mut editor = blank(1, 1);
    let at = Point::new(0, 0);
    for index in 0..=MAX_HISTORY_ENTRIES {
        let color = if index % 2 == 0 { INK } else { CLEAR };
        assert!(editor.apply(&[dot(at, color)]).unwrap());
    }
    for _ in 0..MAX_HISTORY_ENTRIES {
        assert!(editor.undo());
    }
    assert!(!editor.undo());
    assert_eq!(editor.cel().get(at), Some(INK));
    for _ in 0..MAX_HISTORY_ENTRIES {
        assert!(editor.redo());
    }
    assert!(!editor.redo());
    assert_eq!(editor.cel().get(at), Some(INK));
}
