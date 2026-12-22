use super::{Cel, EngineError, Point, Rgba, line_points, validate_dimensions};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Selection {
    origin: Point,
    width: u32,
    height: u32,
    mask: Arc<[bool]>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Combine {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}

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
    Point::new(origin.x + x as i32, origin.y + y as i32)
}

impl Selection {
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

    pub fn ellipse(from: Point, to: Point) -> Result<Self, EngineError> {
        let origin = Point::new(from.x.min(to.x), from.y.min(to.y));
        let width = span(from.x, to.x)?;
        let height = span(from.y, to.y)?;
        let len = validate_dimensions(width, height, origin)
            .map_err(|_| EngineError::InvalidSelection)?;
        let (left, top, right, bottom) = (0i64, 0i64, width as i64 - 1, height as i64 - 1);
        let width_squared = i128::from(right - left + (right - left) % 2).pow(2);
        let height_squared = i128::from(bottom - top + (bottom - top) % 2).pow(2);
        let boundary = width_squared * height_squared;
        let contains = |x: i64, y: i64| {
            let dx = 2 * x - left - right;
            let dy = 2 * y - top - bottom;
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

    pub fn lasso(points: &[Point]) -> Result<Self, EngineError> {
        if points.len() < 3 {
            return Err(EngineError::InvalidSelection);
        }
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
    pub fn mask(&self) -> &[bool] {
        &self.mask
    }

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
mod tests;
