use pixelforge_engine::{Cel, Command, Edit, Editor, Effect, Point, Rgba, Selection};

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

#[test]
fn invert_swaps_channels_and_keeps_alpha() {
    let mut editor = blank(2, 1);
    editor
        .apply(&[dot(Point::new(0, 0), [10, 20, 30, 128])])
        .unwrap();
    editor.edit(&Edit::Effect(Effect::Invert)).unwrap();
    assert_eq!(
        editor.cel().get(Point::new(0, 0)),
        Some([245, 235, 225, 128])
    );
    // A fully transparent pixel keeps its hidden bytes untouched.
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some(CLEAR));
}

#[test]
fn desaturate_drops_color_to_luminance() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, [255, 0, 0, 255])]).unwrap();
    editor.edit(&Edit::Effect(Effect::Desaturate)).unwrap();
    let pixel = editor.cel().get(ORIGIN).unwrap();
    assert_eq!(pixel[0], pixel[1]);
    assert_eq!(pixel[1], pixel[2]);
    assert_eq!(pixel[3], 255);
}

#[test]
fn posterize_reduces_the_number_of_levels() {
    let mut editor = blank(1, 1);
    editor.apply(&[dot(ORIGIN, [100, 100, 100, 255])]).unwrap();
    editor
        .edit(&Edit::Effect(Effect::Posterize { levels: 2 }))
        .unwrap();
    let pixel = editor.cel().get(ORIGIN).unwrap();
    assert!(pixel[0] == 0 || pixel[0] == 255, "{pixel:?}");
}

#[test]
fn threshold_splits_into_black_and_white() {
    let mut editor = blank(2, 1);
    editor
        .apply(&[
            dot(Point::new(0, 0), [10, 10, 10, 255]),
            dot(Point::new(1, 0), [250, 250, 250, 255]),
        ])
        .unwrap();
    editor
        .edit(&Edit::Effect(Effect::Threshold { level: 128 }))
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some([0, 0, 0, 255]));
    assert_eq!(
        editor.cel().get(Point::new(1, 0)),
        Some([255, 255, 255, 255])
    );
}

#[test]
fn blur_averages_neighbours_without_touching_alpha_zero() {
    let mut editor = blank(3, 1);
    editor
        .apply(&[
            dot(Point::new(0, 0), [0, 0, 0, 255]),
            dot(Point::new(1, 0), [0, 0, 0, 255]),
            dot(Point::new(2, 0), [255, 255, 255, 255]),
        ])
        .unwrap();
    editor
        .edit(&Edit::Effect(Effect::Blur { radius: 1 }))
        .unwrap();
    let middle = editor.cel().get(Point::new(1, 0)).unwrap();
    assert!(middle[0] > 0 && middle[0] < 255, "{middle:?}");
    assert_eq!(middle[3], 255);
}

#[test]
fn sharpen_keeps_a_flat_region_unchanged() {
    let mut editor = blank(3, 3);
    editor
        .apply(&[Command::Rectangle {
            from: ORIGIN,
            to: Point::new(2, 2),
            color: [80, 80, 80, 255],
            filled: true,
        }])
        .unwrap();
    let before = editor.cel().clone();
    editor.edit(&Edit::Effect(Effect::Sharpen)).unwrap();
    assert_eq!(editor.cel(), &before);
}

#[test]
fn noise_is_deterministic_for_a_seed() {
    let mut first = blank(4, 4);
    let mut second = blank(4, 4);
    for editor in [&mut first, &mut second] {
        editor
            .apply(&[Command::Rectangle {
                from: ORIGIN,
                to: Point::new(3, 3),
                color: [100, 100, 100, 255],
                filled: true,
            }])
            .unwrap();
        editor
            .edit(&Edit::Effect(Effect::Noise {
                amount: 40,
                seed: 7,
            }))
            .unwrap();
    }
    assert_eq!(first.cel(), second.cel());
    assert_ne!(first.cel().get(ORIGIN), Some([100, 100, 100, 255]));
}

#[test]
fn effects_respect_the_selection_mask() {
    let mut editor = blank(2, 1);
    editor
        .apply(&[
            dot(Point::new(0, 0), [10, 20, 30, 255]),
            dot(Point::new(1, 0), [10, 20, 30, 255]),
        ])
        .unwrap();
    editor
        .set_selection(Some(Selection::rectangle(ORIGIN, ORIGIN).unwrap()))
        .unwrap();
    editor.edit(&Edit::Effect(Effect::Invert)).unwrap();
    assert_eq!(
        editor.cel().get(Point::new(0, 0)),
        Some([245, 235, 225, 255])
    );
    assert_eq!(editor.cel().get(Point::new(1, 0)), Some([10, 20, 30, 255]));
}

#[test]
fn an_effect_is_one_undo_step_and_rejects_bad_parameters() {
    let mut editor = blank(2, 2);
    editor.apply(&[dot(ORIGIN, RED)]).unwrap();
    let before = editor.project();
    editor.edit(&Edit::Effect(Effect::Invert)).unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(
        editor
            .edit(&Edit::Effect(Effect::Posterize { levels: 1 }))
            .is_err()
    );
    assert!(
        editor
            .edit(&Edit::Effect(Effect::Blur { radius: 0 }))
            .is_err()
    );
    assert!(
        editor
            .edit(&Edit::Effect(Effect::Noise { amount: 0, seed: 1 }))
            .is_err()
    );
}

#[test]
fn resize_canvas_keeps_artwork_anchored_and_does_not_scale() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(1, 1), RED)]).unwrap();
    editor
        .edit(&Edit::ResizeCanvas {
            width: 6,
            height: 6,
            anchor: 0,
        })
        .unwrap();
    assert_eq!(editor.canvas_size(), [6, 6]);
    assert_eq!(editor.cel().get(Point::new(1, 1)), Some(RED));
    // The cel keeps its original 4x4 extent; the new canvas area is empty.
    assert_eq!(editor.cel().get(Point::new(5, 5)), None);
}

#[test]
fn resize_canvas_with_center_anchor_shifts_by_half_the_delta() {
    let mut editor = blank(4, 4);
    editor.apply(&[dot(Point::new(0, 0), RED)]).unwrap();
    editor
        .edit(&Edit::ResizeCanvas {
            width: 6,
            height: 6,
            anchor: 1,
        })
        .unwrap();
    assert_eq!(editor.cel().get(Point::new(1, 1)), Some(RED));
}

#[test]
fn resize_canvas_can_shrink_and_drops_pixels_outside() {
    let mut editor = blank(4, 4);
    editor
        .apply(&[dot(Point::new(0, 0), RED), dot(Point::new(3, 3), BLUE)])
        .unwrap();
    editor
        .edit(&Edit::ResizeCanvas {
            width: 2,
            height: 2,
            anchor: 0,
        })
        .unwrap();
    assert_eq!(editor.canvas_size(), [2, 2]);
    assert_eq!(editor.cel().get(Point::new(0, 0)), Some(RED));
    // Off-canvas pixels stay in the cel; the canvas is what shrank.
    assert_eq!(editor.cel().get(Point::new(3, 3)), Some(BLUE));
}

#[test]
fn scale_canvas_doubles_every_pixel_and_the_canvas() {
    let mut editor = blank(2, 2);
    editor
        .apply(&[dot(Point::new(0, 0), RED), dot(Point::new(1, 1), BLUE)])
        .unwrap();
    editor.edit(&Edit::ScaleCanvas { factor: 2 }).unwrap();
    assert_eq!(editor.canvas_size(), [4, 4]);
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        assert_eq!(editor.cel().get(Point::new(x, y)), Some(RED), "{x},{y}");
    }
    for (x, y) in [(2, 2), (3, 2), (2, 3), (3, 3)] {
        assert_eq!(editor.cel().get(Point::new(x, y)), Some(BLUE), "{x},{y}");
    }
}

#[test]
fn scale_canvas_scales_the_selection_too() {
    let mut editor = blank(2, 2);
    editor
        .set_selection(Some(Selection::rectangle(ORIGIN, ORIGIN).unwrap()))
        .unwrap();
    editor.edit(&Edit::ScaleCanvas { factor: 3 }).unwrap();
    let mask = editor.selection().unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(2, 2)));
    assert!(!mask.contains(Point::new(3, 3)));
}

#[test]
fn scale_canvas_rejects_factors_outside_the_range() {
    let mut editor = blank(2, 2);
    assert!(editor.edit(&Edit::ScaleCanvas { factor: 1 }).is_err());
    assert!(editor.edit(&Edit::ScaleCanvas { factor: 17 }).is_err());
}

#[test]
fn resize_and_scale_are_single_undo_steps() {
    let mut editor = blank(2, 2);
    let before = editor.project();
    editor
        .edit(&Edit::ResizeCanvas {
            width: 4,
            height: 4,
            anchor: 0,
        })
        .unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    editor.edit(&Edit::ScaleCanvas { factor: 2 }).unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
}

#[test]
fn curve_bends_toward_its_control_point_and_hits_both_ends() {
    let mut editor = blank(9, 9);
    editor
        .edit(&Edit::Draw(vec![Command::Curve {
            from: Point::new(0, 8),
            to: Point::new(8, 8),
            control: Point::new(4, 0),
            color: RED,
        }]))
        .unwrap();
    let cel = editor.cel();
    assert_eq!(cel.get(Point::new(0, 8)), Some(RED));
    assert_eq!(cel.get(Point::new(8, 8)), Some(RED));
    // The midpoint of a quadratic with the control at y=0 sits near y=4.
    assert_eq!(cel.get(Point::new(4, 4)), Some(RED));
    // A straight chord would have painted (4, 8); the bend must not.
    assert_ne!(cel.get(Point::new(4, 8)), Some(RED));
}

#[test]
fn a_curve_with_its_control_on_the_chord_is_a_straight_line() {
    let mut editor = blank(6, 6);
    editor
        .edit(&Edit::Draw(vec![Command::Curve {
            from: Point::new(0, 0),
            to: Point::new(5, 5),
            control: Point::new(2, 2),
            color: RED,
        }]))
        .unwrap();
    for i in 0..6 {
        assert_eq!(editor.cel().get(Point::new(i, i)), Some(RED));
    }
}

#[test]
fn curve_respects_the_selection_and_is_one_undo_step() {
    let mut editor = blank(9, 9);
    editor
        .edit(&Edit::SetSelection(Some(
            Selection::rectangle(Point::new(0, 0), Point::new(4, 8)).unwrap(),
        )))
        .unwrap();
    let revision = editor.revision();
    editor
        .edit(&Edit::Draw(vec![Command::Curve {
            from: Point::new(0, 8),
            to: Point::new(8, 8),
            control: Point::new(4, 0),
            color: RED,
        }]))
        .unwrap();
    assert_eq!(editor.revision(), revision + 1);
    assert_eq!(editor.cel().get(Point::new(0, 8)), Some(RED));
    assert_ne!(editor.cel().get(Point::new(8, 8)), Some(RED));
    assert!(editor.undo());
    assert_ne!(editor.cel().get(Point::new(0, 8)), Some(RED));
}

#[test]
fn a_brush_selection_stamps_a_square_along_the_drag() {
    let mask = Selection::brush(Point::new(0, 0), Point::new(4, 0), 3).unwrap();
    assert_eq!(mask.bounds(), (Point::new(-1, -1), Point::new(5, 1)));
    for x in 0..=4 {
        for y in -1..=1 {
            assert!(mask.contains(Point::new(x, y)), "{x},{y}");
        }
    }
    assert!(!mask.contains(Point::new(0, 2)));
    // Size 1 is the plain line.
    let thin = Selection::brush(Point::new(0, 0), Point::new(2, 2), 1).unwrap();
    assert_eq!(thin.bounds(), (Point::new(0, 0), Point::new(2, 2)));
    assert!(thin.contains(Point::new(1, 1)));
    assert!(!thin.contains(Point::new(1, 0)));
}
