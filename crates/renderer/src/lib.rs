//! Nearest-neighbor presentation and origin-based document pointer mapping.
use egui::{ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use pixelforge_engine::{Cel, Point, Selection};

pub const MAX_ZOOM: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasTransform {
    pub rect: Rect,
    /// Physical display pixels per document pixel.
    pub physical_zoom: u32,
    /// egui points per physical display pixel at the current window scale.
    pub pixels_per_point: f32,
    /// Visible viewport bounds, used to reject pointer input outside the scrolled canvas.
    pub clip_rect: Rect,
}

impl CanvasTransform {
    fn valid_scale(&self) -> bool {
        (1..=MAX_ZOOM).contains(&self.physical_zoom)
            && self.pixels_per_point.is_finite()
            && self.pixels_per_point > 0.0
    }

    pub fn pointer_to_document(&self, position: Pos2) -> Option<Point> {
        if !self.rect.contains(position)
            || position.x >= self.rect.max.x
            || position.y >= self.rect.max.y
            || !self.clip_rect.contains(position)
            || position.x >= self.clip_rect.max.x
            || position.y >= self.clip_rect.max.y
            || !self.valid_scale()
        {
            return None;
        }
        let points_per_pixel = self.physical_zoom as f32 / self.pixels_per_point;
        let x = ((position.x - self.rect.min.x) / points_per_pixel).floor();
        let y = ((position.y - self.rect.min.y) / points_per_pixel).floor();
        (x >= 0.0 && y >= 0.0 && x < i32::MAX as f32 && y < i32::MAX as f32)
            .then_some(Point::new(x as i32, y as i32))
    }
    /// Map any point inside the viewport to a document pixel, wrapping across
    /// the canvas edges. Used by tiling mode so strokes continue on the
    /// opposite side.
    pub fn pointer_to_document_wrapped(&self, position: Pos2) -> Option<Point> {
        if !self.clip_rect.contains(position) || !self.valid_scale() {
            return None;
        }
        let points_per_pixel = self.physical_zoom as f32 / self.pixels_per_point;
        let width = (self.rect.width() / points_per_pixel).round() as i64;
        let height = (self.rect.height() / points_per_pixel).round() as i64;
        if width <= 0 || height <= 0 {
            return None;
        }
        let x = ((position.x - self.rect.min.x) / points_per_pixel).floor() as i64;
        let y = ((position.y - self.rect.min.y) / points_per_pixel).floor() as i64;
        Some(Point::new(
            x.rem_euclid(width) as i32,
            y.rem_euclid(height) as i32,
        ))
    }

    pub fn document_pixel_rect(&self, point: Point) -> Rect {
        let points_per_pixel = self.physical_zoom as f32 / self.pixels_per_point;
        Rect::from_min_size(
            self.rect.min
                + Vec2::new(
                    point.x as f32 * points_per_pixel,
                    point.y as f32 * points_per_pixel,
                ),
            Vec2::splat(points_per_pixel),
        )
    }
}

fn snap_to_physical_pixel(position: Pos2, pixels_per_point: f32) -> Pos2 {
    Pos2::new(
        (position.x * pixels_per_point).round() / pixels_per_point,
        (position.y * pixels_per_point).round() / pixels_per_point,
    )
}

fn visible_tile_range(
    origin: f32,
    visible_min: f32,
    visible_max: f32,
    tile_size: f32,
    tile_count: u32,
) -> std::ops::Range<u32> {
    let first = ((visible_min - origin) / tile_size).floor().max(0.0) as u32;
    let after_last = ((visible_max - origin) / tile_size).ceil().max(0.0) as u32;
    first.min(tile_count)..after_last.min(tile_count)
}

fn visible_pixel_range(
    origin: f32,
    visible_min: f32,
    visible_max: f32,
    points_per_pixel: f32,
    pixel_count: u32,
) -> std::ops::Range<u32> {
    let first = (((visible_min - origin) / points_per_pixel).ceil() as i64)
        .clamp(1, i64::from(pixel_count)) as u32;
    let after_last = (((visible_max - origin) / points_per_pixel).floor() as i64 + 1)
        .clamp(i64::from(first), i64::from(pixel_count)) as u32;
    first..after_last
}

pub fn upload_cel(ui: &mut Ui, mut texture: Option<TextureHandle>, cel: &Cel) -> TextureHandle {
    let rgba = cel
        .pixels()
        .iter()
        .flat_map(|px| px.iter().copied())
        .collect::<Vec<_>>();
    let image =
        ColorImage::from_rgba_unmultiplied([cel.width() as usize, cel.height() as usize], &rgba);
    if let Some(t) = texture.as_mut() {
        t.set(image, TextureOptions::NEAREST);
    } else {
        texture = Some(
            ui.ctx()
                .load_texture("pixelforge-cel", image, TextureOptions::NEAREST),
        );
    }
    texture.expect("texture is initialized")
}

pub fn paint_canvas(
    ui: &mut Ui,
    cel: &Cel,
    texture: &TextureHandle,
    canvas_size: [u32; 2],
    physical_zoom: u32,
) -> (egui::Response, CanvasTransform) {
    let physical_zoom = physical_zoom.clamp(1, MAX_ZOOM);
    let pixels_per_point = ui.ctx().pixels_per_point().max(f32::EPSILON);
    let points_per_pixel = physical_zoom as f32 / pixels_per_point;
    let size = Vec2::new(
        canvas_size[0] as f32 * points_per_pixel,
        canvas_size[1] as f32 * points_per_pixel,
    );
    let (layout_rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let rect = Rect::from_min_size(
        snap_to_physical_pixel(layout_rect.min, pixels_per_point),
        size,
    );
    let transform = CanvasTransform {
        rect,
        physical_zoom,
        pixels_per_point,
        clip_rect: ui.clip_rect(),
    };
    paint_canvas_content(ui, cel, texture, transform, canvas_size, true);
    (response, transform)
}

/// Draw an already composited canvas at the viewport's pixel-snapped origin.
/// The caller owns viewport allocation and shares this transform with input.
pub fn paint_canvas_at(
    ui: &mut Ui,
    cel: &Cel,
    texture: &TextureHandle,
    transform: CanvasTransform,
    grid: bool,
) {
    paint_canvas_content(
        ui,
        cel,
        texture,
        transform,
        [cel.width(), cel.height()],
        grid,
    );
}

/// Repeat the composited canvas around itself so tiling mode shows the
/// neighbouring tiles. The centre tile is drawn by `paint_canvas_at`; this
/// only paints the surrounding copies, clipped to the viewport.
pub fn paint_tile_repeats(ui: &Ui, texture: &TextureHandle, transform: CanvasTransform) {
    if !transform.valid_scale() {
        return;
    }
    let CanvasTransform {
        rect, clip_rect, ..
    } = transform;
    let painter = ui.painter().with_clip_rect(clip_rect);
    let visible = rect.intersect(clip_rect);
    if !visible.is_positive() || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let first_x = ((visible.min.x - rect.min.x) / rect.width()).floor() as i32;
    let last_x = ((visible.max.x - rect.min.x) / rect.width()).ceil() as i32;
    let first_y = ((visible.min.y - rect.min.y) / rect.height()).floor() as i32;
    let last_y = ((visible.max.y - rect.min.y) / rect.height()).ceil() as i32;
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    for ty in first_y..last_y {
        for tx in first_x..last_x {
            if tx == 0 && ty == 0 {
                continue;
            }
            let dest = rect.translate(Vec2::new(
                tx as f32 * rect.width(),
                ty as f32 * rect.height(),
            ));
            if dest.intersects(visible) {
                painter.image(texture.id(), dest, uv, egui::Color32::from_white_alpha(200));
            }
        }
    }
}

fn paint_canvas_content(
    ui: &Ui,
    cel: &Cel,
    texture: &TextureHandle,
    transform: CanvasTransform,
    canvas_size: [u32; 2],
    grid: bool,
) {
    if !transform.valid_scale() {
        return;
    }
    let CanvasTransform {
        rect,
        physical_zoom,
        pixels_per_point,
        clip_rect,
    } = transform;
    let points_per_pixel = physical_zoom as f32 / pixels_per_point;
    // Keep the painter clipped to the scroll viewport so the outside-only border does not
    // consume any pixels at the canvas edge.
    let painter = ui.painter().with_clip_rect(clip_rect);
    let visible = rect.intersect(painter.clip_rect());
    painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(58, 64, 78));
    // Checkerboard transparency and the image use the same integer pixel grid.
    if physical_zoom >= 4 {
        let step = points_per_pixel * 2.0;
        if visible.width() > 0.0 && visible.height() > 0.0 {
            let tile_count_x = canvas_size[0].div_ceil(2);
            let tile_count_y = canvas_size[1].div_ceil(2);
            let visible_x =
                visible_tile_range(rect.min.x, visible.min.x, visible.max.x, step, tile_count_x);
            let visible_y =
                visible_tile_range(rect.min.y, visible.min.y, visible.max.y, step, tile_count_y);
            for tile_y in visible_y {
                for tile_x in visible_x.clone() {
                    if (tile_x + tile_y).is_multiple_of(2) {
                        let min = rect.min + Vec2::new(tile_x as f32 * step, tile_y as f32 * step);
                        let max = Pos2::new(
                            (min.x + step).min(rect.max.x),
                            (min.y + step).min(rect.max.y),
                        );
                        painter.rect_filled(
                            Rect::from_min_max(min, max),
                            0.0,
                            egui::Color32::from_rgb(73, 80, 96),
                        );
                    }
                }
            }
        }
    }
    // Clip a cel with a signed origin and crop its UVs by the matching amount.
    let o = cel.offset();
    let mx = canvas_size[0].min(i32::MAX as u32) as i32;
    let my = canvas_size[1].min(i32::MAX as u32) as i32;
    let x0 = o.x.clamp(0, mx);
    let y0 = o.y.clamp(0, my);
    let x1 =
        o.x.saturating_add(cel.width().min(i32::MAX as u32) as i32)
            .clamp(0, mx);
    let y1 =
        o.y.saturating_add(cel.height().min(i32::MAX as u32) as i32)
            .clamp(0, my);
    if x1 > x0 && y1 > y0 && cel.width() > 0 && cel.height() > 0 {
        let dest = Rect::from_min_size(
            rect.min + Vec2::new(x0 as f32 * points_per_pixel, y0 as f32 * points_per_pixel),
            Vec2::new(
                (x1 - x0) as f32 * points_per_pixel,
                (y1 - y0) as f32 * points_per_pixel,
            ),
        );
        let uv = Rect::from_min_max(
            Pos2::new(
                (x0 as i64 - o.x as i64) as f32 / cel.width() as f32,
                (y0 as i64 - o.y as i64) as f32 / cel.height() as f32,
            ),
            Pos2::new(
                (x1 as i64 - o.x as i64) as f32 / cel.width() as f32,
                (y1 as i64 - o.y as i64) as f32 / cel.height() as f32,
            ),
        );
        painter.image(texture.id(), dest, uv, egui::Color32::WHITE);
    }
    // Draw a 1-physical-pixel grid when individual pixels are large enough to read.
    if grid && physical_zoom >= 4 {
        let grid_stroke =
            egui::Stroke::new(1.0 / pixels_per_point, egui::Color32::from_black_alpha(72));
        if visible.width() > 0.0 && visible.height() > 0.0 {
            let visible_x = visible_pixel_range(
                rect.min.x,
                visible.min.x,
                visible.max.x,
                points_per_pixel,
                canvas_size[0],
            );
            let visible_y = visible_pixel_range(
                rect.min.y,
                visible.min.y,
                visible.max.y,
                points_per_pixel,
                canvas_size[1],
            );
            for pixel in visible_x {
                let x = rect.min.x + pixel as f32 * points_per_pixel;
                painter.line_segment(
                    [Pos2::new(x, rect.min.y), Pos2::new(x, rect.max.y)],
                    grid_stroke,
                );
            }
            for pixel in visible_y {
                let y = rect.min.y + pixel as f32 * points_per_pixel;
                painter.line_segment(
                    [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
                    grid_stroke,
                );
            }
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0 / pixels_per_point, egui::Color32::from_gray(115)),
        egui::StrokeKind::Outside,
    );
}

/// Trace the exposed sides of selected pixels, including the edges of holes.
/// Dashes sit one physical pixel inside the mask, even at the canvas boundary.
pub fn paint_selection(ui: &mut Ui, transform: CanvasTransform, selection: &Selection) {
    let clip = transform
        .rect
        .intersect(transform.clip_rect)
        .intersect(ui.clip_rect());
    if !clip.is_positive() || !transform.valid_scale() {
        return;
    }
    let zoom = transform.physical_zoom;
    let unit = 1.0 / transform.pixels_per_point;
    let step = zoom as f32 * unit;
    let (min, max) = selection.bounds();
    let visible = |origin, start, end, low: i32, high: i32| {
        let range = visible_tile_range(
            origin,
            start,
            end,
            step,
            high.saturating_add(1).max(0) as u32,
        );
        low.max(range.start as i32)..range.end as i32
    };
    let xs = visible(transform.rect.min.x, clip.min.x, clip.max.x, min.x, max.x);
    let ys = visible(transform.rect.min.y, clip.min.y, clip.max.y, min.y, max.y);

    // Batch the black and white dashes into one non-antialiased mesh. Anchor
    // their phase in document space so panning doesn't move the pattern.
    let mut mesh = egui::Mesh::default();
    let mut edge = |start: Pos2, axis: Vec2, index: i32| {
        let mut d = 0;
        while d < zoom {
            let phase = (index as u32 % 8 * zoom + d) % 8;
            let len = (4 - phase % 4).min(zoom - d);
            let color = if phase < 4 {
                egui::Color32::WHITE
            } else {
                egui::Color32::BLACK
            };
            let size = (Vec2::splat(1.0) + axis * (len - 1) as f32) * unit;
            mesh.add_colored_rect(
                Rect::from_min_size(start + axis * (d as f32 * unit), size),
                color,
            );
            d += len;
        }
    };
    for y in ys {
        for x in xs.clone() {
            let point = Point::new(x, y);
            if !selection.contains(point) {
                continue;
            }
            let rect = transform.document_pixel_rect(point);
            if !selection.contains(Point::new(x, y - 1)) {
                edge(rect.min, Vec2::X, x);
            }
            if !selection.contains(Point::new(x, y + 1)) {
                edge(rect.left_bottom() - Vec2::Y * unit, Vec2::X, x);
            }
            if !selection.contains(Point::new(x - 1, y)) {
                edge(rect.min, Vec2::Y, y);
            }
            if !selection.contains(Point::new(x + 1, y)) {
                edge(rect.right_top() - Vec2::X * unit, Vec2::Y, y);
            }
        }
    }
    if !mesh.is_empty() {
        ui.painter().with_clip_rect(clip).add(mesh);
    }
}

#[cfg(test)]
mod tests {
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
}
