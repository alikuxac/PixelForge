use super::{Cel, EngineError, Point, Rgba, line_points, validate_dimensions};
use std::sync::Arc;

/// A nonempty, tightly cropped mask in signed document coordinates.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Selection {
    origin: Point,
    width: u32,
    height: u32,
    mask: Arc<[bool]>,
}

/// How two masks combine. Used by the selection tools' mode buttons.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Combine {
    /// The new mask replaces the old one. This is the default.
    #[default]
    Replace,
    /// Union: pixels in either mask.
    Add,
    /// Difference: pixels in the first mask but not the second.
    Subtract,
    /// Intersection: pixels in both masks.
    Intersect,
}

/// Resize and quarter turns are anchored at the selection's top left.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Transform {
    Move(Point),
    Resize { width: u32, height: u32 },
    RotateCw,
    RotateCcw,
    FlipHorizontal,
    FlipVertical,
}

fn span(a: i32, b: i32) -> Result<u32, EngineError> {
    a.abs_diff(b)
        .checked_add(1)
        .ok_or(EngineError::InvalidSelection)
}

fn point_at(origin: Point, x: u32, y: u32) -> Point {
    // All buffers are validated before indexing, including their signed extent.
    Point::new(origin.x + x as i32, origin.y + y as i32)
}

impl Selection {
    /// Includes both endpoints in any drag direction.
    pub fn rectangle(from: Point, to: Point) -> Result<Self, EngineError> {
        let origin = Point::new(from.x.min(to.x), from.y.min(to.y));
        let width = span(from.x, to.x)?;
        let height = span(from.y, to.y)?;
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidSelection)?;
        Ok(Self {
            origin,
            width,
            height,
            mask: vec![true; len].into(),
        })
    }

    /// Inclusive ellipse inscribed in the rectangle spanned by both corners.
    /// Uses the same containment as the ellipse drawing tool so the two agree.
    pub fn ellipse(from: Point, to: Point) -> Result<Self, EngineError> {
        let origin = Point::new(from.x.min(to.x), from.y.min(to.y));
        let width = span(from.x, to.x)?;
        let height = span(from.y, to.y)?;
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidSelection)?;
        let (left, top, right, bottom) = (0i64, 0i64, width as i64 - 1, height as i64 - 1);
        // Work in doubled coordinates so half-pixel centers remain exact.
        let width_squared = i128::from(right - left + (right - left) % 2).pow(2);
        let height_squared = i128::from(bottom - top + (bottom - top) % 2).pow(2);
        let boundary = width_squared * height_squared;
        let contains = |x: i64, y: i64| {
            let dx = 2 * x - left - right;
            let dy = 2 * y - top - bottom;
            // The nearest pixel centers on either axis always belong to the
            // ellipse, even at the tips of a long, narrow bounding box.
            dx.abs() <= 1
                || dy.abs() <= 1
                || i128::from(dx).pow(2) * height_squared + i128::from(dy).pow(2) * width_squared
                    <= boundary
        };
        let mut mask = Vec::with_capacity(len);
        for y in top..=bottom {
            for x in left..=right {
                mask.push(contains(x, y));
            }
        }
        Self::crop(origin, width, mask).map_err(|_| EngineError::InvalidSelection)
    }

    /// Even-odd polygon fill through the given pixel centers. Pixels whose
    /// center lies on an edge are included, so an axis-aligned loop selects the
    /// same rectangle as [`Selection::rectangle`].
    pub fn lasso(points: &[Point]) -> Result<Self, EngineError> {
        if points.len() < 3 {
            return Err(EngineError::InvalidSelection);
        }
        // A collinear or retraced path encloses no area, so reject it rather
        // than selecting the pixels that happen to sit on its edges.
        let mut area: i128 = 0;
        for i in 0..points.len() {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            area += i128::from(a.x) * i128::from(b.y) - i128::from(b.x) * i128::from(a.y);
        }
        if area == 0 {
            return Err(EngineError::InvalidSelection);
        }
        let min_x = points
            .iter()
            .map(|p| p.x)
            .min()
            .ok_or(EngineError::InvalidSelection)?;
        let max_x = points
            .iter()
            .map(|p| p.x)
            .max()
            .ok_or(EngineError::InvalidSelection)?;
        let min_y = points
            .iter()
            .map(|p| p.y)
            .min()
            .ok_or(EngineError::InvalidSelection)?;
        let max_y = points
            .iter()
            .map(|p| p.y)
            .max()
            .ok_or(EngineError::InvalidSelection)?;
        let origin = Point::new(min_x, min_y);
        let width = span(min_x, max_x)?;
        let height = span(min_y, max_y)?;
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidSelection)?;
        let on_edge = |x: i64, y: i64| {
            let n = points.len();
            for i in 0..n {
                let a = points[i];
                let b = points[(i + 1) % n];
                let (ax, ay) = (i64::from(a.x), i64::from(a.y));
                let (bx, by) = (i64::from(b.x), i64::from(b.y));
                let cross = (x - ax) * (by - ay) - (y - ay) * (bx - ax);
                if cross == 0
                    && x >= ax.min(bx)
                    && x <= ax.max(bx)
                    && y >= ay.min(by)
                    && y <= ay.max(by)
                {
                    return true;
                }
            }
            false
        };
        let inside = |x: i64, y: i64| {
            let (px, py) = (x as f64, y as f64);
            let mut inside = false;
            let n = points.len();
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = (f64::from(points[i].x), f64::from(points[i].y));
                let (xj, yj) = (f64::from(points[j].x), f64::from(points[j].y));
                if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
                    inside = !inside;
                }
                j = i;
            }
            inside
        };
        let mut mask = Vec::with_capacity(len);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let (x, y) = (i64::from(x), i64::from(y));
                mask.push(on_edge(x, y) || inside(x, y));
            }
        }
        Self::crop(origin, width, mask).map_err(|_| EngineError::InvalidSelection)
    }

    /// Selects every pixel in the cel within `tolerance` of the seed's RGBA
    /// bytes, regardless of connectivity. Zero is an exact match.
    pub fn color(cel: &Cel, at: Point, tolerance: u8) -> Result<Self, EngineError> {
        let seed = cel
            .index_of(at)
            .ok_or(EngineError::CoordinateOutOfBounds { point: at })?;
        let target = cel.pixels()[seed];
        let close = |pixel: Rgba| {
            pixel
                .iter()
                .zip(target.iter())
                .all(|(a, b)| a.abs_diff(*b) <= tolerance)
        };
        let mask: Vec<bool> = cel.pixels().iter().map(|&pixel| close(pixel)).collect();
        Self::crop(cel.offset(), cel.width(), mask)
    }

    /// Combine this mask with another. Returns None when nothing is selected
    /// afterwards, so a subtract that removes everything clears the selection.
    pub fn combine(&self, other: &Self, mode: Combine) -> Option<Self> {
        let (a, b) = (self.bounds(), other.bounds());
        let left = a.0.x.min(b.0.x);
        let top = a.0.y.min(b.0.y);
        let right = a.1.x.max(b.1.x);
        let bottom = a.1.y.max(b.1.y);
        let width = right.checked_sub(left)?.checked_add(1)? as u32;
        let height = bottom.checked_sub(top)?.checked_add(1)? as u32;
        let origin = Point::new(left, top);
        validate_dimensions(width, height, origin).ok()?;
        let mut mask = Vec::with_capacity(width as usize * height as usize);
        for y in top..=bottom {
            for x in left..=right {
                let point = Point::new(x, y);
                let (in_a, in_b) = (self.contains(point), other.contains(point));
                mask.push(match mode {
                    Combine::Replace => in_b,
                    Combine::Add => in_a || in_b,
                    Combine::Subtract => in_a && !in_b,
                    Combine::Intersect => in_a && in_b,
                });
            }
        }
        Self::from_mask(origin, width, height, mask).ok()
    }

    /// Select every canvas pixel this mask does not cover. Returns None when
    /// the mask already covers the whole canvas.
    pub fn invert(&self, [width, height]: [u32; 2]) -> Option<Self> {
        validate_dimensions(width, height, Point::default()).ok()?;
        let mut mask = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                mask.push(!self.contains(Point::new(x, y)));
            }
        }
        Self::from_mask(Point::default(), width, height, mask).ok()
    }

    /// Selects the four-connected region whose pixels are within `tolerance`
    /// of the seed's RGBA bytes on every channel. Zero is an exact match.
    pub fn wand(cel: &Cel, at: Point, tolerance: u8) -> Result<Self, EngineError> {
        let seed = cel
            .index_of(at)
            .ok_or(EngineError::CoordinateOutOfBounds { point: at })?;
        let pixels = cel.pixels();
        let target = pixels[seed];
        let close = |pixel: Rgba| {
            pixel
                .iter()
                .zip(target.iter())
                .all(|(a, b)| a.abs_diff(*b) <= tolerance)
        };
        let mut mask = vec![false; pixels.len()];
        let mut pending = vec![seed as u32];
        let width = cel.width() as usize;
        mask[seed] = true;
        while let Some(index) = pending.pop() {
            let i = index as usize;
            let mut visit = |j: usize| {
                if !mask[j] && close(pixels[j]) {
                    mask[j] = true;
                    pending.push(j as u32);
                }
            };
            if !i.is_multiple_of(width) {
                visit(i - 1);
            }
            if i % width + 1 < width {
                visit(i + 1);
            }
            if i >= width {
                visit(i - width);
            }
            if i + width < pixels.len() {
                visit(i + width);
            }
        }
        Self::crop(cel.offset(), cel.width(), mask)
    }

    /// The square brush stamp swept along `from`..`to`, the same shape the
    /// brush command draws. Used by the paint-select tool, which unions these
    /// stamps into a mask.
    pub fn brush(from: Point, to: Point, size: u32) -> Result<Self, EngineError> {
        let size = i64::from(size.max(1));
        let start = -(size / 2);
        let end = start + size - 1;
        let left = i64::from(from.x.min(to.x)) + start;
        let top = i64::from(from.y.min(to.y)) + start;
        let right = i64::from(from.x.max(to.x)) + end;
        let bottom = i64::from(from.y.max(to.y)) + end;
        let origin = Point::new(left as i32, top as i32);
        let width = (right - left + 1) as u32;
        let height = (bottom - top + 1) as u32;
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidSelection)?;
        let mut mask = vec![false; len];
        line_points(from, to, |point| {
            for dy in start..=end {
                for dx in start..=end {
                    let x = i64::from(point.x) + dx - left;
                    let y = i64::from(point.y) + dy - top;
                    if x >= 0 && y >= 0 && x < i64::from(width) && y < i64::from(height) {
                        mask[y as usize * width as usize + x as usize] = true;
                    }
                }
            }
        });
        Self::from_mask(origin, width, height, mask)
    }

    /// Build a mask from a row-major buffer, trimming empty margins.
    pub(crate) fn from_mask(
        origin: Point,
        width: u32,
        height: u32,
        mask: Vec<bool>,
    ) -> Result<Self, EngineError> {
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidSelection)?;
        if mask.len() != len {
            return Err(EngineError::InvalidSelection);
        }
        Self::crop(origin, width, mask)
    }

    // Both a wand and a downsampled mask may have empty margins.
    fn crop(origin: Point, stride: u32, mask: Vec<bool>) -> Result<Self, EngineError> {
        let (mut left, mut top, mut right, mut bottom) = (stride, u32::MAX, 0, 0);
        for (i, &selected) in mask.iter().enumerate() {
            if selected {
                let (x, y) = (i as u32 % stride, i as u32 / stride);
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
            }
        }
        // Shrinking a sparse selection can miss every selected pixel.
        if left == stride {
            return Err(EngineError::InvalidTransform);
        }
        let width = right - left + 1;
        let height = bottom - top + 1;
        let mask = if width == stride && mask.len() == (width * height) as usize {
            mask
        } else {
            let mut trimmed = Vec::with_capacity((width * height) as usize);
            for y in top..=bottom {
                let start = (y * stride + left) as usize;
                trimmed.extend_from_slice(&mask[start..start + width as usize]);
            }
            trimmed
        };
        Ok(Self {
            origin: point_at(origin, left, top),
            width,
            height,
            mask: mask.into(),
        })
    }

    pub fn origin(&self) -> Point {
        self.origin
    }
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    /// Row-major mask, indexed relative to origin().
    pub fn mask(&self) -> &[bool] {
        &self.mask
    }

    /// Inclusive top-left and bottom-right points.
    pub fn bounds(&self) -> (Point, Point) {
        (
            self.origin,
            point_at(self.origin, self.width - 1, self.height - 1),
        )
    }

    pub fn contains(&self, point: Point) -> bool {
        let x = i64::from(point.x) - i64::from(self.origin.x);
        let y = i64::from(point.y) - i64::from(self.origin.y);
        (0..i64::from(self.width)).contains(&x)
            && (0..i64::from(self.height)).contains(&y)
            && self.mask[y as usize * self.width as usize + x as usize]
    }

    /// Move the whole mask by a delta. Returns None when the result would
    /// leave valid document coordinates.
    pub(super) fn translated(&self, delta: Point) -> Option<Self> {
        let origin = Point::new(
            self.origin.x.checked_add(delta.x)?,
            self.origin.y.checked_add(delta.y)?,
        );
        validate_dimensions(self.width, self.height, origin).ok()?;
        Some(Self {
            origin,
            width: self.width,
            height: self.height,
            mask: self.mask.clone(),
        })
    }

    /// Scale the mask by an integer factor with nearest neighbor.
    pub(super) fn scaled(&self, factor: u32) -> Option<Self> {
        let width = self.width.checked_mul(factor)?;
        let height = self.height.checked_mul(factor)?;
        let origin = Point::new(
            self.origin.x.checked_mul(factor as i32)?,
            self.origin.y.checked_mul(factor as i32)?,
        );
        validate_dimensions(width, height, origin).ok()?;
        let mut mask = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            let sy = (y / factor) as usize;
            for x in 0..width {
                let sx = (x / factor) as usize;
                mask.push(self.mask[sy * self.width as usize + sx]);
            }
        }
        Self::from_mask(origin, width, height, mask).ok()
    }

    /// Intersect the mask with a canvas crop rectangle and re-origin it so the
    /// rectangle's top-left becomes (0, 0). Returns None when nothing selected
    /// survives inside the rectangle.
    pub(super) fn cropped(&self, origin: Point, width: u32, height: u32) -> Option<Self> {
        let left = self.origin.x.max(origin.x);
        let top = self.origin.y.max(origin.y);
        let right = (self.origin.x + (self.width - 1) as i32).min(origin.x + (width - 1) as i32);
        let bottom = (self.origin.y + (self.height - 1) as i32).min(origin.y + (height - 1) as i32);
        if right < left || bottom < top {
            return None;
        }
        let (new_width, new_height) = ((right - left + 1) as u32, (bottom - top + 1) as u32);
        let mut mask = Vec::with_capacity(new_width as usize * new_height as usize);
        for y in top..=bottom {
            for x in left..=right {
                mask.push(self.contains(Point::new(x, y)));
            }
        }
        let relative = Point::new(left - origin.x, top - origin.y);
        Self::crop(relative, new_width, mask).ok()
    }

    pub(super) fn clear(&self, cel: &mut Cel) {
        for (i, &selected) in self.mask.iter().enumerate() {
            if selected {
                let point = point_at(self.origin, i as u32 % self.width, i as u32 / self.width);
                if let Some(index) = cel.index_of(point) {
                    cel.pixels[index] = [0; 4];
                }
            }
        }
    }

    /// Read from the original cel throughout, even where source and target overlap.
    pub(super) fn transform(&self, cel: &Cel, op: Transform) -> Result<(Cel, Self), EngineError> {
        let (w, h) = (self.width, self.height);
        let mut origin = self.origin;
        let (width, height) = match op {
            Transform::Move(delta) => {
                origin.x = origin
                    .x
                    .checked_add(delta.x)
                    .ok_or(EngineError::InvalidTransform)?;
                origin.y = origin
                    .y
                    .checked_add(delta.y)
                    .ok_or(EngineError::InvalidTransform)?;
                (w, h)
            }
            Transform::Resize { width, height } => (width, height),
            Transform::RotateCw | Transform::RotateCcw => (h, w),
            _ => (w, h),
        };
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidTransform)?;
        let end = point_at(origin, width - 1, height - 1);
        let mut out = cel.expanded_to(origin, end)?;
        self.clear(&mut out);
        let mut mask = vec![false; len];
        // Sample the source pixel containing the destination pixel center.
        let sample = |p: u32, src: u32, dst: u32| {
            ((2 * u64::from(p) + 1) * u64::from(src) / (2 * u64::from(dst))) as u32
        };
        for dy in 0..height {
            for dx in 0..width {
                let (x, y) = match op {
                    Transform::Move(_) => (dx, dy),
                    Transform::RotateCw => (dy, h - 1 - dx),
                    Transform::RotateCcw => (w - 1 - dy, dx),
                    Transform::FlipHorizontal => (w - 1 - dx, dy),
                    Transform::FlipVertical => (dx, h - 1 - dy),
                    Transform::Resize { .. } => (sample(dx, w, width), sample(dy, h, height)),
                };
                if self.mask[(y * w + x) as usize] {
                    mask[(dy * width + dx) as usize] = true;
                    let index = out
                        .index_of(point_at(origin, dx, dy))
                        .expect("union contains target");
                    out.pixels[index] = cel.get(point_at(self.origin, x, y)).unwrap_or_default();
                }
            }
        }
        Ok((out, Self::crop(origin, width, mask)?))
    }
}

#[cfg(test)]
mod tests {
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
}
