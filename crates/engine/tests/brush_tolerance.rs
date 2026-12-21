use pixelforge_engine::{Cel, Command, Edit, Editor, Point, Rgba, Selection};

const CLEAR: Rgba = [0; 4];
const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 255];
const ORIGIN: Point = Point::new(0, 0);

fn blank(w: u32, h: u32) -> Editor {
    Editor::new(Cel::new(w, h, ORIGIN).unwrap())
}

fn brush(from: Point, to: Point, color: Rgba, size: u32) -> Command {
    Command::Brush {
        from,
        to,
        color,
        size,
    }
}

fn fill(at: Point, color: Rgba, tolerance: u8) -> Command {
    Command::Fill {
        at,
        color,
        tolerance,
    }
}

#[test]
fn a_size_one_brush_draws_exactly_the_same_pixels_as_a_line() {
    let mut line = blank(8, 8);
    let mut brushed = blank(8, 8);
    line.apply(&[Command::Line {
        from: Point::new(1, 1),
        to: Point::new(6, 4),
        color: RED,
    }])
    .unwrap();
    brushed
        .apply(&[brush(Point::new(1, 1), Point::new(6, 4), RED, 1)])
        .unwrap();
    assert_eq!(brushed.cel(), line.cel());
}

#[test]
fn a_three_pixel_brush_stamps_a_square_around_every_point() {
    let mut editor = blank(8, 8);
    editor
        .apply(&[brush(Point::new(3, 3), Point::new(3, 3), RED, 3)])
        .unwrap();
    for y in 2..=4 {
        for x in 2..=4 {
            assert_eq!(editor.cel().get(Point::new(x, y)), Some(RED), "{x},{y}");
        }
    }
    // The stamp stops one pixel out from the centre.
    assert_eq!(editor.cel().get(Point::new(1, 3)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(5, 3)), Some(CLEAR));
}

#[test]
fn an_even_brush_extends_one_pixel_further_left_and_up() {
    let mut editor = blank(8, 8);
    editor
        .apply(&[brush(Point::new(4, 4), Point::new(4, 4), RED, 4)])
        .unwrap();
    // A 4 px stamp centred on (4,4) covers 2..=5 on both axes.
    for y in 2..=5 {
        for x in 2..=5 {
            assert_eq!(editor.cel().get(Point::new(x, y)), Some(RED), "{x},{y}");
        }
    }
    assert_eq!(editor.cel().get(Point::new(1, 4)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(6, 4)), Some(CLEAR));
}

#[test]
fn a_wide_brush_clips_at_the_canvas_edge_without_wrapping() {
    let mut editor = blank(6, 6);
    editor
        .apply(&[brush(Point::new(0, 0), Point::new(0, 0), RED, 5)])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(2, 2)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(5, 5)), Some(CLEAR));
    assert_eq!(editor.canvas_size(), [6, 6]);
}

#[test]
fn a_wide_brush_respects_the_selection_mask() {
    let mut editor = blank(8, 8);
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(2, 2), Point::new(3, 3)).unwrap(),
        ))
        .unwrap();
    editor
        .apply(&[brush(Point::new(2, 2), Point::new(2, 2), RED, 5)])
        .unwrap();
    for y in 0..8 {
        for x in 0..8 {
            let inside = (2..=3).contains(&x) && (2..=3).contains(&y);
            let expected = if inside { RED } else { CLEAR };
            assert_eq!(
                editor.cel().get(Point::new(x, y)),
                Some(expected),
                "{x},{y}"
            );
        }
    }
}

#[test]
fn a_wide_brush_on_a_cropped_cel_grows_it_without_losing_offscreen_pixels() {
    let mut editor = blank(8, 8);
    // Shrink the cel to a 4x4 corner so the brush must expand it again.
    editor
        .apply(&[Command::Line {
            from: Point::new(0, 0),
            to: Point::new(0, 0),
            color: BLUE,
        }])
        .unwrap();
    editor
        .edit(&Edit::Crop {
            origin: Point::new(0, 0),
            width: 4,
            height: 4,
        })
        .unwrap();
    editor
        .apply(&[brush(Point::new(0, 0), Point::new(0, 0), RED, 3)])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(1, 1)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(CLEAR));
}

#[test]
fn a_tiled_brush_wraps_across_the_canvas_edge() {
    let mut editor = blank(4, 4);
    editor
        .edit(&Edit::DrawTiled(vec![brush(
            Point::new(0, 0),
            Point::new(0, 0),
            RED,
            3,
        )]))
        .unwrap();
    // The stamp centred on (0,0) reaches x=3 and y=3 on the far side.
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(3, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(0, 3)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(RED));
}

#[test]
fn zero_tolerance_matches_only_the_exact_seed_color() {
    let mut editor = blank(4, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: [101, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(3, 0),
                to: Point::new(3, 0),
                color: [100, 100, 100, 255],
            },
        ])
        .unwrap();
    editor.apply(&[fill(Point::new(0, 0), RED, 0)]).unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(
        editor.cel().get(Point::new(1, 0)),
        Some([101, 100, 100, 255])
    );
    // The near-miss pixel at x=1 blocks the four-connected flood from x=2 on.
    assert_eq!(
        editor.cel().get(Point::new(2, 0)),
        Some([100, 100, 100, 255])
    );
    assert_eq!(
        editor.cel().get(Point::new(3, 0)),
        Some([100, 100, 100, 255])
    );
}

#[test]
fn tolerance_absorbs_nearby_colors_on_every_channel() {
    let mut editor = blank(4, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: [110, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(3, 0),
                to: Point::new(3, 0),
                color: [100, 100, 100, 255],
            },
        ])
        .unwrap();
    editor.apply(&[fill(Point::new(0, 0), RED, 10)]).unwrap();
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(3, 0)), Some(RED));
}

#[test]
fn tolerance_still_stops_at_a_color_outside_the_range() {
    let mut editor = blank(3, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: [120, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: [100, 100, 100, 255],
            },
        ])
        .unwrap();
    editor.apply(&[fill(Point::new(0, 0), RED, 10)]).unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(
        editor.cel().get(Point::new(1, 0)),
        Some([120, 100, 100, 255])
    );
    assert_eq!(
        editor.cel().get(Point::new(2, 0)),
        Some([100, 100, 100, 255])
    );
}

#[test]
fn a_tiled_fill_honours_tolerance_across_the_wrap() {
    let mut editor = blank(3, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: [105, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: [100, 100, 100, 255],
            },
        ])
        .unwrap();
    editor
        .edit(&Edit::DrawTiled(vec![fill(Point::new(0, 0), RED, 10)]))
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(RED));
}

#[test]
fn wand_tolerance_selects_adjacent_colors_within_range() {
    let mut editor = blank(4, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: [108, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: [140, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(3, 0),
                to: Point::new(3, 0),
                color: [100, 100, 100, 255],
            },
        ])
        .unwrap();
    let mask = editor.wand(Point::new(0, 0), 10).unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(1, 0)));
    assert!(!mask.contains(Point::new(2, 0)));
    assert!(!mask.contains(Point::new(3, 0)));
}

#[test]
fn wand_with_zero_tolerance_is_still_an_exact_match() {
    let mut editor = blank(3, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: [100, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: [101, 100, 100, 255],
            },
        ])
        .unwrap();
    let mask = editor.wand(Point::new(0, 0), 0).unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(!mask.contains(Point::new(1, 0)));
}

#[test]
fn wand_tolerance_reaches_into_a_cropped_cel_padding() {
    let mut editor = blank(4, 4);
    editor
        .apply(&[Command::Line {
            from: Point::new(1, 1),
            to: Point::new(1, 1),
            color: [100, 100, 100, 255],
        }])
        .unwrap();
    editor
        .edit(&Edit::Crop {
            origin: Point::new(1, 1),
            width: 2,
            height: 2,
        })
        .unwrap();
    let mask = editor.wand(Point::new(1, 1), 5).unwrap();
    assert!(mask.contains(Point::new(1, 1)));
}

#[test]
fn a_brush_stroke_undoes_in_one_step() {
    let mut editor = blank(8, 8);
    let before = editor.project();
    editor
        .apply(&[brush(Point::new(2, 2), Point::new(5, 2), RED, 3)])
        .unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn a_brush_stroke_is_rejected_on_a_locked_layer() {
    let mut editor = blank(8, 8);
    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert!(
        editor
            .apply(&[brush(Point::new(2, 2), Point::new(2, 2), RED, 3)])
            .is_err()
    );
    assert_eq!(editor.cel().get(Point::new(2, 2)), Some(CLEAR));
}

#[test]
fn a_brush_stroke_keeps_off_canvas_pixels_of_a_signed_offset_cel() {
    let mut editor = blank(8, 8);
    // Draw near the top-left, then crop so the cel has a positive origin.
    editor
        .apply(&[Command::Line {
            from: Point::new(0, 0),
            to: Point::new(0, 0),
            color: BLUE,
        }])
        .unwrap();
    editor
        .edit(&Edit::Crop {
            origin: Point::new(0, 0),
            width: 6,
            height: 6,
        })
        .unwrap();
    editor
        .apply(&[brush(Point::new(4, 4), Point::new(4, 4), RED, 2)])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(BLUE));
    assert_eq!(editor.cel().get(Point::new(4, 4)), Some(RED));
}

#[test]
fn selection_wand_tolerance_is_four_connected_only() {
    let mut pixels = vec![CLEAR; 9];
    pixels[0] = [100, 100, 100, 255];
    pixels[1] = [105, 100, 100, 255];
    pixels[3] = [105, 100, 100, 255];
    pixels[4] = [105, 100, 100, 255];
    let cel = Cel::from_pixels(3, 3, ORIGIN, pixels).unwrap();
    let mask = Selection::wand(&cel, Point::new(0, 0), 10).unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(1, 0)));
    assert!(mask.contains(Point::new(0, 1)));
    assert!(mask.contains(Point::new(1, 1)));
    assert!(!mask.contains(Point::new(2, 0)));
}
