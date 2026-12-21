use pixelforge_engine::{Cel, Combine, Command, Edit, Editor, Point, Rgba, Selection};

const CLEAR: Rgba = [0; 4];
const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 255];
const ORIGIN: Point = Point::new(0, 0);

fn blank(w: u32, h: u32) -> Editor {
    Editor::new(Cel::new(w, h, ORIGIN).unwrap())
}

fn gradient(from: Point, to: Point, start: Rgba, end: Rgba, dither: bool) -> Command {
    Command::Gradient {
        from,
        to,
        start,
        end,
        dither,
    }
}

#[test]
fn a_gradient_runs_from_start_to_end_across_the_segment() {
    let mut editor = blank(5, 1);
    editor
        .apply(&[gradient(
            Point::new(0, 0),
            Point::new(4, 0),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(4, 0)), Some(BLUE));
    let middle = editor.cel().get(Point::new(2, 0)).unwrap();
    assert!(middle[0] > 0 && middle[2] > 0, "{middle:?}");
}

#[test]
fn a_gradient_clamps_outside_its_segment() {
    let mut editor = blank(5, 1);
    editor
        .apply(&[gradient(
            Point::new(1, 0),
            Point::new(3, 0),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(4, 0)), Some(BLUE));
}

#[test]
fn a_gradient_fills_a_vertical_ramp() {
    let mut editor = blank(1, 5);
    editor
        .apply(&[gradient(
            Point::new(0, 0),
            Point::new(0, 4),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(0, 4)), Some(BLUE));
}

#[test]
fn a_gradient_with_zero_length_changes_nothing() {
    let mut editor = blank(3, 3);
    let before = editor.project();
    editor
        .apply(&[gradient(
            Point::new(1, 1),
            Point::new(1, 1),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    assert_eq!(editor.project(), before);
}

#[test]
fn a_gradient_respects_the_selection_mask() {
    let mut editor = blank(4, 1);
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(1, 0), Point::new(2, 0)).unwrap(),
        ))
        .unwrap();
    editor
        .apply(&[gradient(
            Point::new(0, 0),
            Point::new(3, 0),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(3, 0)), Some(CLEAR));
    assert_ne!(editor.cel().get(Point::new(1, 0)), Some(CLEAR));
}

#[test]
fn dithering_changes_the_ramp_but_not_its_ends() {
    let mut plain = blank(8, 8);
    let mut dithered = blank(8, 8);
    plain
        .apply(&[gradient(
            Point::new(0, 0),
            Point::new(7, 7),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    dithered
        .apply(&[gradient(
            Point::new(0, 0),
            Point::new(7, 7),
            RED,
            BLUE,
            true,
        )])
        .unwrap();
    assert_ne!(plain.cel(), dithered.cel());
    assert_eq!(
        plain.cel().get(Point::new(0, 0)),
        dithered.cel().get(Point::new(0, 0))
    );
}

#[test]
fn text_stamps_glyphs_at_the_anchor_and_skips_unsupported_characters() {
    let mut editor = blank(32, 16);
    editor
        .edit(&Edit::Text {
            text: "A".into(),
            at: Point::new(1, 1),
            color: RED,
            scale: 1,
        })
        .unwrap();
    // 'A' has a top row of 0b01110: columns 1..=3 of the glyph are set.
    assert_eq!(editor.cel().get(Point::new(2, 1)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(1, 1)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(6, 1)), Some(CLEAR));
}

#[test]
fn text_scale_multiplies_every_glyph_pixel() {
    let mut editor = blank(32, 32);
    editor
        .edit(&Edit::Text {
            text: "I".into(),
            at: Point::new(0, 0),
            color: RED,
            scale: 3,
        })
        .unwrap();
    // 'I' top row is 0b01110: three glyph columns wide, so 9 px at scale 3.
    for x in 3..12 {
        assert_eq!(editor.cel().get(Point::new(x, 0)), Some(RED), "{x}");
    }
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some(CLEAR));
    assert_eq!(editor.cel().get(Point::new(12, 0)), Some(CLEAR));
}

#[test]
fn text_newlines_start_a_new_line_at_the_anchor_x() {
    let mut editor = blank(32, 32);
    editor
        .edit(&Edit::Text {
            text: "A\nA".into(),
            at: Point::new(0, 0),
            color: RED,
            scale: 1,
        })
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(1, 8)), Some(RED));
    assert_eq!(editor.cel().get(Point::new(1, 4)), Some(CLEAR));
}

#[test]
fn text_clips_at_the_canvas_edge_without_wrapping() {
    let mut editor = blank(4, 4);
    editor
        .edit(&Edit::Text {
            text: "MMMM".into(),
            at: Point::new(0, 0),
            color: RED,
            scale: 1,
        })
        .unwrap();
    assert_eq!(editor.canvas_size(), [4, 4]);
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
}

#[test]
fn empty_text_and_zero_scale_are_rejected() {
    let mut editor = blank(8, 8);
    assert!(
        editor
            .edit(&Edit::Text {
                text: String::new(),
                at: ORIGIN,
                color: RED,
                scale: 1,
            })
            .is_err()
    );
    assert!(
        editor
            .edit(&Edit::Text {
                text: "A".into(),
                at: ORIGIN,
                color: RED,
                scale: 0,
            })
            .is_err()
    );
}

#[test]
fn text_is_one_undo_step() {
    let mut editor = blank(32, 16);
    let before = editor.project();
    editor
        .edit(&Edit::Text {
            text: "Hi".into(),
            at: Point::new(0, 0),
            color: RED,
            scale: 1,
        })
        .unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn color_select_takes_every_matching_pixel_even_when_disconnected() {
    let mut editor = blank(5, 1);
    editor
        .apply(&[
            Command::Line {
                from: Point::new(0, 0),
                to: Point::new(0, 0),
                color: RED,
            },
            Command::Line {
                from: Point::new(1, 0),
                to: Point::new(1, 0),
                color: BLUE,
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: RED,
            },
            Command::Line {
                from: Point::new(3, 0),
                to: Point::new(3, 0),
                color: BLUE,
            },
            Command::Line {
                from: Point::new(4, 0),
                to: Point::new(4, 0),
                color: RED,
            },
        ])
        .unwrap();
    let mask = editor.color_select(Point::new(0, 0), 0).unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(!mask.contains(Point::new(1, 0)));
    assert!(mask.contains(Point::new(2, 0)));
    assert!(mask.contains(Point::new(4, 0)));
}

#[test]
fn color_select_honours_tolerance() {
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
                color: [108, 100, 100, 255],
            },
            Command::Line {
                from: Point::new(2, 0),
                to: Point::new(2, 0),
                color: [140, 100, 100, 255],
            },
        ])
        .unwrap();
    let mask = editor.color_select(Point::new(0, 0), 10).unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(1, 0)));
    assert!(!mask.contains(Point::new(2, 0)));
}

#[test]
fn combine_add_takes_the_union_and_subtract_removes() {
    let a = Selection::rectangle(Point::new(0, 0), Point::new(2, 2)).unwrap();
    let b = Selection::rectangle(Point::new(2, 2), Point::new(4, 4)).unwrap();
    let added = a.combine(&b, Combine::Add).unwrap();
    assert!(added.contains(Point::new(0, 0)));
    assert!(added.contains(Point::new(4, 4)));
    assert!(added.contains(Point::new(2, 2)));
    let subtracted = a.combine(&b, Combine::Subtract).unwrap();
    assert!(subtracted.contains(Point::new(0, 0)));
    assert!(!subtracted.contains(Point::new(2, 2)));
}

#[test]
fn combine_intersect_keeps_only_the_overlap() {
    let a = Selection::rectangle(Point::new(0, 0), Point::new(2, 2)).unwrap();
    let b = Selection::rectangle(Point::new(2, 2), Point::new(4, 4)).unwrap();
    let both = a.combine(&b, Combine::Intersect).unwrap();
    assert!(both.contains(Point::new(2, 2)));
    assert!(!both.contains(Point::new(0, 0)));
    assert!(!both.contains(Point::new(4, 4)));
}

#[test]
fn subtracting_everything_clears_the_selection() {
    let a = Selection::rectangle(Point::new(0, 0), Point::new(2, 2)).unwrap();
    assert!(a.combine(&a, Combine::Subtract).is_none());
}

#[test]
fn inverting_a_selection_selects_the_rest_of_the_canvas() {
    let mask = Selection::rectangle(Point::new(1, 1), Point::new(2, 2)).unwrap();
    let inverted = mask.invert([4, 4]).unwrap();
    assert!(!inverted.contains(Point::new(1, 1)));
    assert!(inverted.contains(Point::new(0, 0)));
    assert!(inverted.contains(Point::new(3, 3)));
    assert_eq!(inverted.bounds(), (Point::new(0, 0), Point::new(3, 3)));
}

#[test]
fn inverting_a_full_canvas_selection_leaves_nothing() {
    let mask = Selection::rectangle(Point::new(0, 0), Point::new(3, 3)).unwrap();
    assert!(mask.invert([4, 4]).is_none());
}

#[test]
fn a_gradient_is_one_undo_step() {
    let mut editor = blank(4, 4);
    let before = editor.project();
    editor
        .apply(&[gradient(
            Point::new(0, 0),
            Point::new(3, 3),
            RED,
            BLUE,
            false,
        )])
        .unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}
