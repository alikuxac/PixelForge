use pixelforge_engine::{Cel, Command, Edit, Editor, Point, Rgba, Selection};

const RED: Rgba = [220, 40, 20, 255];
const CLEAR: Rgba = [0; 4];

fn blank() -> Editor {
    Editor::new(Cel::new(4, 4, Point::default()).unwrap())
}

#[test]
fn tiled_lines_from_distant_positive_and_negative_tiles_preserve_the_segment() {
    for offset in [Point::new(1000, 2000), Point::new(-1000, -2000)] {
        let mut editor = blank();
        editor
            .edit(&Edit::DrawTiled(vec![Command::Line {
                from: Point::new(offset.x + 1, offset.y + 1),
                to: Point::new(offset.x + 6, offset.y + 3),
                color: RED,
            }]))
            .unwrap();
        for y in 0..4 {
            for x in 0..4 {
                let drawn = [(1, 1), (2, 1), (3, 2), (0, 2), (1, 3), (2, 3)].contains(&(x, y));
                assert_eq!(
                    editor.cel().get(Point::new(x, y)),
                    Some(if drawn { RED } else { CLEAR })
                );
            }
        }
    }
}

#[test]
fn a_tiled_line_can_visit_more_than_three_horizontal_repeats() {
    let mut editor = blank();
    editor
        .edit(&Edit::DrawTiled(vec![Command::Line {
            from: Point::default(),
            to: Point::new(20, 3),
            color: RED,
        }]))
        .unwrap();
    assert!(editor.cel().pixels().iter().all(|pixel| *pixel == RED));
}

#[test]
fn a_distant_tiled_brush_and_rectangle_respect_the_selection() {
    for rectangle in [false, true] {
        let mut editor = blank();
        editor
            .set_selection(Some(
                Selection::rectangle(Point::new(0, 0), Point::new(1, 1)).unwrap(),
            ))
            .unwrap();
        let command = if rectangle {
            Command::Rectangle {
                from: Point::new(1000, 2000),
                to: Point::new(1002, 2002),
                color: RED,
                filled: true,
            }
        } else {
            Command::Brush {
                from: Point::new(1001, 2001),
                to: Point::new(1001, 2001),
                color: RED,
                size: 3,
            }
        };
        let edit = Edit::DrawTiled(vec![command]);
        let before = editor.project();
        let preview = editor.preview_edit(&edit).unwrap();
        editor.edit(&edit).unwrap();
        assert_eq!(editor.cel(), preview.active_cel());
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(
                    editor.cel().get(Point::new(x, y)),
                    Some(if x <= 1 && y <= 1 { RED } else { CLEAR })
                );
            }
        }
        assert!(editor.undo());
        assert_eq!(editor.project(), before);
    }
}

#[test]
fn distant_tiled_rectangle_outlines_keep_their_hollow_middle() {
    let mut editor = blank();
    editor
        .edit(&Edit::DrawTiled(vec![Command::Rectangle {
            from: Point::new(-999, -1999),
            to: Point::new(-997, -1997),
            color: RED,
            filled: false,
        }]))
        .unwrap();
    for y in 0..4 {
        for x in 0..4 {
            let drawn = (1..=3).contains(&x) && (1..=3).contains(&y) && (x != 2 || y != 2);
            assert_eq!(
                editor.cel().get(Point::new(x, y)),
                Some(if drawn { RED } else { CLEAR })
            );
        }
    }
}

#[test]
fn tiled_fallback_shapes_can_start_at_distant_and_extreme_offsets() {
    for offset in [0, 1000, -1000, i32::MIN, i32::MAX - 3] {
        for curve in [false, true] {
            let command = |offset| {
                if curve {
                    Command::Curve {
                        from: Point::new(offset, 0),
                        to: Point::new(offset + 3, 3),
                        control: Point::new(offset + 3, 0),
                        color: RED,
                    }
                } else {
                    Command::Ellipse {
                        from: Point::new(offset, 0),
                        to: Point::new(offset + 3, 3),
                        color: RED,
                        filled: false,
                    }
                }
            };
            let mut expected = blank();
            expected
                .edit(&Edit::DrawTiled(vec![command(offset.rem_euclid(4))]))
                .unwrap();
            let mut editor = blank();
            editor
                .edit(&Edit::DrawTiled(vec![command(offset)]))
                .unwrap();
            assert_eq!(
                editor.cel(),
                expected.cel(),
                "offset {offset}, curve {curve}"
            );
        }
    }
}
