use super::*;

fn rgba(r: u8) -> [u8; 4] {
    [r, 0, 0, 255]
}
fn cel(width: u32, height: u32, offset: Point, pixels: Vec<[u8; 4]>) -> Cel {
    Cel::from_pixels(width, height, offset, pixels).unwrap()
}

#[test]
fn rectangle_is_inclusive_reversible_and_signed() {
    let s = Selection::rectangle(Point::new(5, -2), Point::new(3, -4)).unwrap();
    assert_eq!(s.origin(), Point::new(3, -4));
    assert_eq!(s.bounds(), (Point::new(3, -4), Point::new(5, -2)));
    assert_eq!((s.width(), s.height()), (3, 3));
    assert!(s.contains(Point::new(5, -2)));
    assert!(!s.contains(Point::new(6, -2)));
}

#[test]
fn wand_is_exact_rgba_and_four_connected() {
    let c = cel(
        3,
        3,
        Point::new(-1, 4),
        vec![
            rgba(1),
            rgba(2),
            rgba(1),
            rgba(2),
            rgba(1),
            rgba(2),
            rgba(1),
            rgba(2),
            rgba(1),
        ],
    );
    let s = Selection::wand(&c, Point::new(-1, 4), 0).unwrap();
    assert_eq!(s.bounds(), (Point::new(-1, 4), Point::new(-1, 4)));
    assert_eq!(s.mask(), &[true]);
    let s = Selection::wand(&c, Point::new(0, 5), 0).unwrap();
    assert_eq!(s.bounds(), (Point::new(0, 5), Point::new(0, 5)));
}

#[test]
fn wand_includes_neighbor_pixels_with_exact_alpha_and_rejects_bad_seed() {
    let c = cel(3, 1, Point::new(0, 0), vec![rgba(7), rgba(7), [7, 0, 0, 0]]);
    let s = Selection::wand(&c, Point::new(0, 0), 0).unwrap();
    assert_eq!(s.bounds(), (Point::new(0, 0), Point::new(1, 0)));
    assert_eq!(s.mask(), &[true, true]);
    assert!(Selection::wand(&c, Point::new(3, 0), 0).is_err());
}

#[test]
fn moving_selection_reads_before_clearing_and_expands_cel() {
    let c = cel(3, 1, Point::new(-2, 0), vec![rgba(1), rgba(2), rgba(3)]);
    let s = Selection::rectangle(Point::new(-1, 0), Point::new(0, 0)).unwrap();
    let (moved, moved_s) = s.transform(&c, Transform::Move(Point::new(1, 0))).unwrap();
    assert_eq!(moved.offset(), Point::new(-2, 0));
    assert_eq!(moved.width(), 4);
    assert_eq!(moved.pixels(), &[rgba(1), [0; 4], rgba(2), rgba(3)]);
    assert_eq!(moved_s.bounds(), (Point::new(0, 0), Point::new(1, 0)));
}

#[test]
fn moving_sparse_mask_preserves_unselected_pixels_and_holes() {
    let c = cel(
        5,
        1,
        Point::new(0, 0),
        vec![rgba(1), rgba(2), rgba(3), rgba(4), rgba(5)],
    );
    let s = Selection {
        origin: Point::new(0, 0),
        width: 3,
        height: 1,
        mask: vec![true, false, true].into(),
    };
    let (moved, s) = s.transform(&c, Transform::Move(Point::new(3, 0))).unwrap();
    assert_eq!(
        moved.pixels(),
        &[[0; 4], rgba(2), [0; 4], rgba(1), rgba(5), rgba(3)]
    );
    assert_eq!(s.mask(), &[true, false, true]);
    assert_eq!(s.origin(), Point::new(3, 0));
}

#[test]
fn rotate_and_flip_are_exact_for_mask_and_rgba() {
    let c = cel(
        2,
        2,
        Point::new(-2, -3),
        vec![rgba(1), rgba(2), rgba(3), rgba(4)],
    );
    let s = Selection::rectangle(Point::new(-2, -3), Point::new(-1, -2)).unwrap();
    let (cw, _) = s.transform(&c, Transform::RotateCw).unwrap();
    assert_eq!(cw.pixels(), &[rgba(3), rgba(1), rgba(4), rgba(2)]);
    let (ccw, _) = s.transform(&c, Transform::RotateCcw).unwrap();
    assert_eq!(ccw.pixels(), &[rgba(2), rgba(4), rgba(1), rgba(3)]);
    let (flip, _) = s.transform(&c, Transform::FlipHorizontal).unwrap();
    assert_eq!(flip.pixels(), &[rgba(2), rgba(1), rgba(4), rgba(3)]);
    let (vertical, _) = s.transform(&c, Transform::FlipVertical).unwrap();
    assert_eq!(vertical.pixels(), &[rgba(3), rgba(4), rgba(1), rgba(2)]);
}

#[test]
fn non_square_wand_rotates_with_its_pixels_and_skips_holes() {
    let c = cel(
        3,
        2,
        Point::default(),
        vec![rgba(1), rgba(1), rgba(1), rgba(1), rgba(2), rgba(3)],
    );
    let s = Selection::wand(&c, Point::default(), 0).unwrap();
    let (turned, mask) = s.transform(&c, Transform::RotateCw).unwrap();
    assert_eq!((mask.width(), mask.height()), (2, 3));
    assert_eq!(mask.mask(), &[true, true, false, true, false, true]);
    assert_eq!(
        turned.pixels(),
        &[
            rgba(1),
            rgba(1),
            [0; 4],
            [0; 4],
            rgba(1),
            rgba(3),
            [0; 4],
            rgba(1),
            [0; 4],
        ]
    );
}

#[test]
fn moving_off_canvas_and_back_retains_hidden_rgb_and_partial_alpha() {
    let pixels = vec![[3, 4, 5, 0], [7, 8, 9, 127]];
    let c = cel(2, 1, Point::default(), pixels.clone());
    let s = Selection::rectangle(Point::default(), Point::new(1, 0)).unwrap();
    let (outside, mask) = s
        .transform(&c, Transform::Move(Point::new(-3, -2)))
        .unwrap();
    assert_eq!(outside.offset(), Point::new(-3, -2));
    assert_eq!(outside.get(Point::new(-3, -2)), Some(pixels[0]));
    let (inside, mask) = mask
        .transform(&outside, Transform::Move(Point::new(3, 2)))
        .unwrap();
    assert_eq!(mask, s);
    assert_eq!(inside.get(Point::default()), Some(pixels[0]));
    assert_eq!(inside.get(Point::new(1, 0)), Some(pixels[1]));
    assert_eq!(inside.get(Point::new(-3, -2)), Some([0; 4]));
}

#[test]
fn empty_downsampling_is_rejected_and_remaining_pixels_are_tightly_cropped() {
    let c = cel(
        3,
        3,
        Point::default(),
        vec![
            rgba(1),
            rgba(1),
            rgba(1),
            rgba(1),
            rgba(2),
            rgba(2),
            rgba(1),
            rgba(2),
            rgba(2),
        ],
    );
    let s = Selection::wand(&c, Point::default(), 0).unwrap();
    assert_eq!(
        s.transform(
            &c,
            Transform::Resize {
                width: 1,
                height: 1
            }
        ),
        Err(EngineError::InvalidTransform)
    );
    let (resized, mask) = s
        .transform(
            &c,
            Transform::Resize {
                width: 1,
                height: 3,
            },
        )
        .unwrap();
    assert_eq!(mask.bounds(), (Point::default(), Point::default()));
    assert_eq!(resized.get(Point::default()), Some(rgba(1)));
    assert_eq!(resized.get(Point::new(1, 1)), Some(rgba(2)));
}

#[test]
fn resize_uses_nearest_neighbor_for_pixels_and_mask() {
    let c = cel(2, 1, Point::new(0, 0), vec![rgba(1), rgba(2)]);
    let s = Selection::rectangle(Point::new(0, 0), Point::new(1, 0)).unwrap();
    let (resized, transformed) = s
        .transform(
            &c,
            Transform::Resize {
                width: 4,
                height: 1,
            },
        )
        .unwrap();
    assert_eq!(transformed.mask(), &[true; 4]);
    assert_eq!(resized.pixels(), &[rgba(1), rgba(1), rgba(2), rgba(2)]);
}

#[test]
fn clear_only_changes_selected_pixels_inside_the_cel() {
    let mut c = cel(3, 1, Point::new(-1, 0), vec![rgba(1), rgba(2), rgba(3)]);
    let s = Selection {
        origin: Point::new(-2, 0),
        width: 3,
        height: 1,
        mask: vec![true, false, true].into(),
    };
    s.clear(&mut c);
    assert_eq!(c.pixels(), &[rgba(1), [0; 4], rgba(3)]);
}

#[test]
fn invalid_dimensions_and_signed_extent_fail_cleanly() {
    assert!(Selection::rectangle(Point::new(i32::MIN, 0), Point::new(i32::MAX, 0)).is_err());
    let at_limit = Point::new(i32::MAX, i32::MIN);
    let extreme = Selection::rectangle(at_limit, at_limit).unwrap();
    let edge = cel(1, 1, at_limit, vec![rgba(1)]);
    assert_eq!(extreme.bounds(), (at_limit, at_limit));
    assert_eq!(
        extreme.transform(&edge, Transform::Move(Point::new(1, 0))),
        Err(EngineError::InvalidTransform)
    );
    assert_eq!(
        extreme.transform(&edge, Transform::Move(Point::new(0, -1))),
        Err(EngineError::InvalidTransform)
    );
    let c = cel(1, 1, Point::new(0, 0), vec![rgba(1)]);
    let s = Selection::rectangle(Point::new(0, 0), Point::new(0, 0)).unwrap();
    assert!(
        s.transform(&c, Transform::Move(Point::new(i32::MAX, 0)))
            .is_err()
    );
    assert!(
        s.transform(
            &c,
            Transform::Resize {
                width: 0,
                height: 1
            }
        )
        .is_err()
    );
}
