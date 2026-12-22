use super::*;
#[test]
fn pointer_mapping_floors_and_rejects_canvas_edges() {
    let t = CanvasTransform {
        rect: Rect::from_min_size(Pos2::new(20.0, 30.0), Vec2::splat(32.0)),
        physical_zoom: 4,
        pixels_per_point: 1.0,
        clip_rect: Rect::EVERYTHING,
    };
    assert_eq!(
        t.pointer_to_document(Pos2::new(27.99, 35.0)),
        Some(Point::new(1, 1))
    );
    assert_eq!(t.pointer_to_document(Pos2::new(52.0, 35.0)), None);
}
#[test]
fn pixel_rect_center_maps_to_same_pixel() {
    let t = CanvasTransform {
        rect: Rect::from_min_size(Pos2::new(8.0, 12.0), Vec2::splat(80.0)),
        physical_zoom: 10,
        pixels_per_point: 1.0,
        clip_rect: Rect::EVERYTHING,
    };
    let p = Point::new(4, 2);
    assert_eq!(
        t.pointer_to_document(t.document_pixel_rect(p).center()),
        Some(p)
    );
}

#[test]
fn fractional_dpi_keeps_pixel_edges_physically_aligned() {
    let pixels_per_point = 1.25;
    let aligned = snap_to_physical_pixel(Pos2::new(20.0, 30.0), pixels_per_point);
    assert_eq!(aligned.x * pixels_per_point, 25.0);
    assert_eq!(aligned.y * pixels_per_point, 38.0);

    let points_per_pixel = 4.0 / pixels_per_point;
    let t = CanvasTransform {
        rect: Rect::from_min_size(aligned, Vec2::splat(32.0 * points_per_pixel)),
        physical_zoom: 4,
        pixels_per_point,
        clip_rect: Rect::EVERYTHING,
    };
    let pixel = Point::new(5, 7);
    assert_eq!(
        t.pointer_to_document(t.document_pixel_rect(pixel).center()),
        Some(pixel)
    );
    assert!((t.document_pixel_rect(pixel).width() * pixels_per_point - 4.0).abs() < 1e-5);

    let visible_x = visible_pixel_range(
        aligned.x,
        aligned.x,
        aligned.x + 4.0 * points_per_pixel,
        points_per_pixel,
        4,
    );
    assert_eq!(visible_x, 1..4);
    let grid: Vec<_> = visible_x
        .map(|pixel| aligned.x + pixel as f32 * points_per_pixel)
        .collect();
    assert!(grid.iter().all(|position| {
        (position * pixels_per_point - (position * pixels_per_point).round()).abs() < 1e-5
    }));
    assert!(
        grid.windows(2)
            .all(|pair| { ((pair[1] - pair[0]) * pixels_per_point - 4.0).abs() < 1e-5 })
    );
}

#[test]
fn checker_and_grid_ranges_only_visit_visible_tiles_and_pixels() {
    assert_eq!(visible_tile_range(0.0, 804.0, 892.0, 8.0, 512), 100..112);
    assert_eq!(visible_pixel_range(0.0, 804.0, 892.0, 4.0, 2048), 201..224);
}

#[test]
fn pointer_mapping_rejects_positions_outside_the_scroll_viewport() {
    let t = CanvasTransform {
        rect: Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::splat(64.0)),
        physical_zoom: 4,
        pixels_per_point: 1.0,
        clip_rect: Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::splat(32.0)),
    };
    assert_eq!(t.pointer_to_document(Pos2::new(40.0, 40.0)), None);
}
