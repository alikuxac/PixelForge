//! Portable integer raster operations and transactional editing for RGBA cels.
//!
//! Coordinates are document-space signed integers. Cels retain their full
//! rectangular pixel buffer at their signed offset, including pixels outside
//! any host canvas.

use std::error::Error as StdError;
use std::fmt;

mod editor;
mod project;
mod selection;
pub use editor::{
    Clipboard, Edit, EditPreview, EditSnapshot, EditTarget, Editor, Layer, PreparedBatch,
    adjust_brightness_contrast, adjust_color_balance, adjust_hue_saturation, source_over,
};
pub use project::{Frame, FrameCel, LayerInfo, Project, Tag};
pub use selection::{Selection, Transform};

/// A straight-alpha red, green, blue, alpha pixel.
pub type Rgba = [u8; 4];

/// Maximum number of pixels in one cel (64 MiB of raw RGBA data).
pub const MAX_CEL_PIXELS: usize = 16_777_216;
/// Maximum commands accepted by a single atomic batch.
pub const MAX_COMMANDS_PER_BATCH: usize = 65_536;
/// Maximum estimated pixels visited by one batch.
pub const MAX_RASTER_WORK_PER_BATCH: u64 = 64 * 1024 * 1024;
/// Budget for extra pixel buffers and selection masks retained by undo and redo.
pub const MAX_HISTORY_BYTES: usize = 128 * 1024 * 1024;
/// Maximum undo and redo operations retained in total.
pub const MAX_HISTORY_ENTRIES: usize = 256;
/// Total pixel storage allowed across every editable layer and frame.
pub const MAX_DOCUMENT_PIXELS: usize = MAX_CEL_PIXELS * 4;
pub const MAX_FRAMES: usize = 1024;
pub const MAX_DURATION_MS: u32 = 600_000;
pub const MAX_TAGS: usize = 1024;
/// Maximum layers in one document.
pub const MAX_LAYERS: usize = 256;
/// Maximum Unicode scalar values in a layer name.
pub const MAX_LAYER_NAME_CHARS: usize = 128;

/// An integer point in document coordinates.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// How one layer blends into the layers beneath it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BlendMode {
    /// Straight-alpha source-over compositing (the default).
    #[default]
    Normal,
    /// Darkens the result: each channel is the minimum of source and destination.
    Multiply,
    /// Lightens the result: each channel is the maximum of source and destination.
    Screen,
    /// Multiplies or screens depending on the destination channel value.
    Overlay,
    /// Each channel is the darker of source or destination.
    Darken,
    /// Each channel is the lighter of source or destination.
    Lighten,
    /// Brightens the destination to reflect the source.
    ColorDodge,
    /// Darkens the destination to reflect the source.
    ColorBurn,
    /// The absolute difference between source and destination.
    Difference,
    /// Like Difference but with lower contrast.
    Exclusion,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Errors returned for invalid cels or drawing batches.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EngineError {
    InvalidDimensions { width: u32, height: u32 },
    PixelCountMismatch { expected: usize, actual: usize },
    CoordinateOutOfBounds { point: Point },
    TooManyCommands { actual: usize, maximum: usize },
    RasterWorkLimitExceeded { estimated: u64, maximum: u64 },
    InvalidSelection,
    InvalidCrop,
    InvalidTransform,
    InvalidLayer,
    LockedLayer,
    HiddenLayer,
    LastLayer,
    InvalidLayerName,
    LayerLimit,
    InvalidFrame,
    LastFrame,
    FrameLimit,
    InvalidDuration,
    InvalidTag,
    TagLimit,
    InvalidCelCount,
    HistoryLimit,
    StaleBatch,
    RevisionExhausted,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions { width, height } => write!(
                f,
                "invalid cel dimensions {width}x{height}. Dimensions must be nonzero, fit document coordinates, and use at most {MAX_CEL_PIXELS} pixels"
            ),
            Self::PixelCountMismatch { expected, actual } => write!(
                f,
                "cel has {actual} pixels, but its dimensions require {expected}"
            ),
            Self::CoordinateOutOfBounds { point } => write!(
                f,
                "document coordinate ({}, {}) is outside the cel",
                point.x, point.y
            ),
            Self::TooManyCommands { actual, maximum } => {
                write!(
                    f,
                    "batch contains {actual} commands, with a maximum of {maximum}"
                )
            }
            Self::RasterWorkLimitExceeded { estimated, maximum } => write!(
                f,
                "batch requires up to {estimated} pixel visits, with a maximum of {maximum}"
            ),
            Self::InvalidSelection => f.write_str("select a valid region first"),
            Self::InvalidCrop => f.write_str("crop must be a nonempty rectangle inside the canvas"),
            Self::InvalidTransform => {
                f.write_str("transform would produce an invalid selection or cel")
            }
            Self::InvalidLayer => f.write_str("layer index is out of range"),
            Self::LockedLayer => f.write_str("unlock the layer first"),
            Self::HiddenLayer => f.write_str("show the layer first"),
            Self::LastLayer => f.write_str("a document needs at least one layer"),
            Self::InvalidLayerName => {
                f.write_str("use a nonempty layer name of up to 128 characters")
            }
            Self::LayerLimit => f.write_str("the document layer or pixel limit would be exceeded"),
            Self::InvalidFrame => f.write_str("frame index is out of range"),
            Self::LastFrame => f.write_str("a document needs at least one frame"),
            Self::FrameLimit => write!(f, "a document supports up to {MAX_FRAMES} frames"),
            Self::InvalidDuration => write!(
                f,
                "frame duration must be between 1 and {MAX_DURATION_MS} ms"
            ),
            Self::InvalidTag => f.write_str(
                "use a valid frame range and a nonempty tag name of up to 128 characters",
            ),
            Self::TagLimit => write!(f, "a document supports up to {MAX_TAGS} tags"),
            Self::InvalidCelCount => f.write_str("each frame must contain one cel per layer"),
            Self::HistoryLimit => f.write_str("edit would exceed the undo memory budget"),
            Self::StaleBatch => f.write_str(
                "the document, frame, layer or selection changed since this preview was prepared",
            ),
            Self::RevisionExhausted => f.write_str("document revision counter is exhausted"),
        }
    }
}

impl StdError for EngineError {}

/// An RGBA cel with a document-space origin and row-major pixels.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cel {
    width: u32,
    height: u32,
    offset: Point,
    pixels: Vec<Rgba>,
}

impl Cel {
    pub fn new(width: u32, height: u32, offset: Point) -> Result<Self, EngineError> {
        let len = validate_dimensions(width, height, offset)?;
        Ok(Self {
            width,
            height,
            offset,
            pixels: vec![[0; 4]; len],
        })
    }

    pub fn from_pixels(
        width: u32,
        height: u32,
        offset: Point,
        pixels: Vec<Rgba>,
    ) -> Result<Self, EngineError> {
        let expected = validate_dimensions(width, height, offset)?;
        if pixels.len() != expected {
            return Err(EngineError::PixelCountMismatch {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            offset,
            pixels,
        })
    }

    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub const fn offset(&self) -> Point {
        self.offset
    }
    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }
    /// Transfer ownership of a rendered buffer to an encoder without copying it.
    pub fn into_pixels(self) -> Vec<Rgba> {
        self.pixels
    }

    /// Returns the pixel at a document-space point, or None outside the cel.
    pub fn get(&self, point: Point) -> Option<Rgba> {
        self.index_of(point).map(|index| self.pixels[index])
    }

    fn translate(&mut self, delta: Point) -> Result<(), EngineError> {
        let add = |a: i32, b| a.checked_add(b).ok_or(EngineError::InvalidTransform);
        let offset = Point::new(add(self.offset.x, delta.x)?, add(self.offset.y, delta.y)?);
        validate_dimensions(self.width, self.height, offset)
            .map_err(|_| EngineError::InvalidTransform)?;
        self.offset = offset;
        Ok(())
    }

    fn replace_color(&mut self, from: Rgba, to: Rgba, selection: Option<&Selection>) {
        let width = self.width as usize;
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            if *pixel == from
                && selection.is_none_or(|mask| {
                    mask.contains(Point::new(
                        self.offset.x + (i % width) as i32,
                        self.offset.y + (i / width) as i32,
                    ))
                })
            {
                *pixel = to;
            }
        }
    }

    fn outlined(
        &self,
        color: Rgba,
        selection: Option<&Selection>,
        [width, height]: [u32; 2],
    ) -> Result<Self, EngineError> {
        // Inspect the original cel for every neighbor so newly outlined pixels
        // never spread. Only destinations are clipped to the canvas.
        let source = |point| {
            self.get(point).is_some_and(|pixel| pixel[3] != 0)
                && selection.is_none_or(|mask| mask.contains(point))
        };
        let start = Point::new(
            self.offset.x.saturating_sub(1).max(0),
            self.offset.y.saturating_sub(1).max(0),
        );
        let end = Point::new(
            self.offset
                .x
                .saturating_add(self.width as i32)
                .min(width as i32 - 1),
            self.offset
                .y
                .saturating_add(self.height as i32)
                .min(height as i32 - 1),
        );
        let mut result = self.clone();
        for y in start.y..=end.y {
            for x in start.x..=end.x {
                let at = Point::new(x, y);
                if self.get(at).is_some_and(|pixel| pixel[3] != 0)
                    || !(source(Point::new(x - 1, y))
                        || source(Point::new(x + 1, y))
                        || source(Point::new(x, y - 1))
                        || source(Point::new(x, y + 1)))
                {
                    continue;
                }
                // Grow only the edges the outline actually touches. A one-pixel
                // outline can extend each edge at most once.
                if result.index_of(at).is_none() {
                    result = result.expanded_to(at, at)?;
                }
                let index = result
                    .index_of(at)
                    .expect("outline destination in expanded cel");
                result.pixels[index] = color;
            }
        }
        Ok(result)
    }

    fn covers_canvas(&self, width: u32, height: u32) -> bool {
        self.index_of(Point::default()).is_some()
            && self
                .index_of(Point::new(width as i32 - 1, height as i32 - 1))
                .is_some()
    }

    /// Preserve the exact bytes at their signed offsets when growing a cropped cel.
    fn expanded_to(&self, origin: Point, end: Point) -> Result<Self, EngineError> {
        let extent = |offset: i32, length: u32, start: i32, stop: i32| {
            let right = offset + (length - 1) as i32;
            start
                .abs_diff(right.max(stop))
                .checked_add(1)
                .ok_or(EngineError::InvalidTransform)
        };
        let offset = Point::new(self.offset.x.min(origin.x), self.offset.y.min(origin.y));
        let width = extent(self.offset.x, self.width, offset.x, end.x)?;
        let height = extent(self.offset.y, self.height, offset.y, end.y)?;
        let mut out =
            Self::new(width, height, offset).map_err(|_| EngineError::InvalidTransform)?;
        let start = out
            .index_of(self.offset)
            .expect("union contains original cel");
        for (row, source) in self.pixels.chunks_exact(self.width as usize).enumerate() {
            let base = start + row * width as usize;
            out.pixels[base..base + source.len()].copy_from_slice(source);
        }
        Ok(out)
    }

    /// Intersect this cel with a document-space rectangle and re-origin the
    /// result so the rectangle's top-left becomes (0, 0). A cel that lies
    /// entirely outside the rectangle becomes a single transparent pixel.
    fn cropped_to(&self, origin: Point, width: u32, height: u32) -> Result<Self, EngineError> {
        let left = self.offset.x.max(origin.x);
        let top = self.offset.y.max(origin.y);
        let right = (self.offset.x + (self.width - 1) as i32).min(origin.x + (width - 1) as i32);
        let bottom = (self.offset.y + (self.height - 1) as i32).min(origin.y + (height - 1) as i32);
        if right < left || bottom < top {
            return Self::new(1, 1, Point::default());
        }
        let new_width = (right - left + 1) as u32;
        let new_height = (bottom - top + 1) as u32;
        let offset = Point::new(left - origin.x, top - origin.y);
        let mut out = Self::new(new_width, new_height, offset)?;
        let start = self
            .index_of(Point::new(left, top))
            .expect("intersection lies inside the cel");
        let source_width = self.width as usize;
        let target_width = new_width as usize;
        for row in 0..new_height as usize {
            let source = start + row * source_width;
            let target = row * target_width;
            out.pixels[target..target + target_width]
                .copy_from_slice(&self.pixels[source..source + target_width]);
        }
        Ok(out)
    }

    fn expanded_to_canvas(&self, [width, height]: [u32; 2]) -> Result<Self, EngineError> {
        self.expanded_to(
            Point::default(),
            Point::new(width as i32 - 1, height as i32 - 1),
        )
    }

    fn index_of(&self, point: Point) -> Option<usize> {
        let x = i64::from(point.x) - i64::from(self.offset.x);
        let y = i64::from(point.y) - i64::from(self.offset.y);
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return None;
        }
        Some(y as usize * self.width as usize + x as usize)
    }
}

fn validate_dimensions(width: u32, height: u32, offset: Point) -> Result<usize, EngineError> {
    let pixels = (width as u64).checked_mul(height as u64);
    let valid_extent = |origin: i32, length: u32| {
        length > 0 && i64::from(origin) + i64::from(length) - 1 <= i64::from(i32::MAX)
    };
    match pixels {
        Some(count)
            if width > 0
                && height > 0
                && count <= MAX_CEL_PIXELS as u64
                && valid_extent(offset.x, width)
                && valid_extent(offset.y, height) =>
        {
            Ok(count as usize)
        }
        _ => Err(EngineError::InvalidDimensions { width, height }),
    }
}

/// A drawing operation. Endpoints and fill seeds must be within the cel or canvas.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Line {
        from: Point,
        to: Point,
        color: Rgba,
    },
    Rectangle {
        from: Point,
        to: Point,
        color: Rgba,
        filled: bool,
    },
    Ellipse {
        from: Point,
        to: Point,
        color: Rgba,
        filled: bool,
    },
    Fill {
        at: Point,
        color: Rgba,
    },
}

impl Command {
    fn needs_expansion(&self, cel: &Cel, [width, height]: [u32; 2]) -> Result<bool, EngineError> {
        let (first, second) = match self {
            Self::Line { from, to, .. }
            | Self::Rectangle { from, to, .. }
            | Self::Ellipse { from, to, .. } => (*from, Some(*to)),
            Self::Fill { at, .. } => (*at, None),
        };
        // Flood fills may reach empty canvas pixels even when the seed is inside the cel.
        let mut expand = matches!(self, Self::Fill { at, .. } if (at.x as u32) < width && (at.y as u32) < height)
            && !cel.covers_canvas(width, height);
        for point in std::iter::once(first).chain(second) {
            if cel.index_of(point).is_none() {
                if point.x as u32 >= width || point.y as u32 >= height {
                    return Err(EngineError::CoordinateOutOfBounds { point });
                }
                expand = true;
            }
        }
        Ok(expand)
    }

    fn estimated_work(&self, cel: &Cel) -> u64 {
        match self {
            Self::Line { from, to, .. } => {
                let dx = (i64::from(to.x) - i64::from(from.x)).unsigned_abs();
                let dy = (i64::from(to.y) - i64::from(from.y)).unsigned_abs();
                dx.max(dy) + 1
            }
            Self::Rectangle { from, to, .. } | Self::Ellipse { from, to, .. } => {
                let width = u64::from(to.x.abs_diff(from.x)) + 1;
                let height = u64::from(to.y.abs_diff(from.y)) + 1;
                if matches!(self, Self::Rectangle { filled: false, .. }) {
                    2 * width + 2 * height
                } else {
                    width * height
                }
            }
            Self::Fill { .. } => u64::from(cel.width) * u64::from(cel.height),
        }
    }
}

fn shift_command(command: Command, dx: i32, dy: i32) -> Command {
    let shift = |p: Point| Point::new(p.x + dx, p.y + dy);
    match command {
        Command::Line { from, to, color } => Command::Line {
            from: shift(from),
            to: shift(to),
            color,
        },
        Command::Rectangle {
            from,
            to,
            color,
            filled,
        } => Command::Rectangle {
            from: shift(from),
            to: shift(to),
            color,
            filled,
        },
        Command::Ellipse {
            from,
            to,
            color,
            filled,
        } => Command::Ellipse {
            from: shift(from),
            to: shift(to),
            color,
            filled,
        },
        Command::Fill { at, color } => Command::Fill {
            at: shift(at),
            color,
        },
    }
}

/// Rasterize one command on a torus: the command is drawn at every wrap offset
/// so anything crossing a canvas edge continues on the opposite edge.
pub(crate) fn render_tiled_command(cel: &mut Cel, command: Command, selection: Option<&Selection>) {
    let (width, height) = (cel.width as i64, cel.height as i64);
    if let Command::Fill { at, color } = command {
        flood_fill_tiled(cel, at, color, selection);
        return;
    }
    for oy in [-height, 0, height] {
        for ox in [-width, 0, width] {
            render_command(cel, shift_command(command, ox as i32, oy as i32), selection);
        }
    }
}

fn flood_fill_tiled(cel: &mut Cel, at: Point, color: Rgba, selection: Option<&Selection>) {
    let width = cel.width as i64;
    let height = cel.height as i64;
    if width == 0 || height == 0 {
        return;
    }
    let start_x = i64::from(at.x).rem_euclid(width);
    let start_y = i64::from(at.y).rem_euclid(height);
    let start = (start_y * width + start_x) as usize;
    let target = cel.pixels[start];
    if color == target {
        return;
    }
    let selected =
        |x: i64, y: i64| selection.is_none_or(|mask| mask.contains(Point::new(x as i32, y as i32)));
    if !selected(start_x, start_y) {
        return;
    }
    let mut pending = vec![start as u32];
    cel.pixels[start] = color;
    while let Some(index) = pending.pop() {
        let i = index as usize;
        let x = (i as i64) % width;
        let y = (i as i64) / width;
        let mut visit = |nx: i64, ny: i64| {
            let nx = nx.rem_euclid(width);
            let ny = ny.rem_euclid(height);
            let j = (ny * width + nx) as usize;
            if cel.pixels[j] == target && selected(nx, ny) {
                cel.pixels[j] = color;
                pending.push(j as u32);
            }
        };
        visit(x - 1, y);
        visit(x + 1, y);
        visit(x, y - 1);
        visit(x, y + 1);
    }
}

fn render_command(cel: &mut Cel, command: Command, selection: Option<&Selection>) {
    match command {
        Command::Line { from, to, color } => draw_line(cel, from, to, color, selection),
        Command::Rectangle {
            from,
            to,
            color,
            filled,
        } => draw_shape(cel, from, to, color, filled, false, selection),
        Command::Ellipse {
            from,
            to,
            color,
            filled,
        } => draw_shape(cel, from, to, color, filled, true, selection),
        Command::Fill { at, color } => flood_fill(cel, at, color, selection),
    }
}

fn set_pixel(cel: &mut Cel, x: i64, y: i64, color: Rgba, selection: Option<&Selection>) {
    if x < 0 || y < 0 || x >= i64::from(cel.width) || y >= i64::from(cel.height) {
        return;
    }
    if let Some(selection) = selection {
        let point = Point::new(
            (i64::from(cel.offset.x) + x) as i32,
            (i64::from(cel.offset.y) + y) as i32,
        );
        if !selection.contains(point) {
            return;
        }
    }
    let index = y as usize * cel.width as usize + x as usize;
    cel.pixels[index] = color;
}

/// Visits the canonical integer Bresenham path in document coordinates.
pub fn line_points(from: Point, to: Point, mut visit: impl FnMut(Point)) {
    // Canonical endpoint order makes tie pixels identical when the stroke is
    // submitted in reverse, while keeping the same integer Bresenham path.
    let (from, to) = if (from.x, from.y) <= (to.x, to.y) {
        (from, to)
    } else {
        (to, from)
    };
    let mut x = i64::from(from.x);
    let mut y = i64::from(from.y);
    let end_x = i64::from(to.x);
    let end_y = i64::from(to.y);
    let dx = (end_x - x).abs();
    let sx = if x < end_x { 1 } else { -1 };
    let dy = -(end_y - y).abs();
    let sy = if y < end_y { 1 } else { -1 };
    let mut error = dx + dy;
    loop {
        visit(Point::new(x as i32, y as i32));
        if x == end_x && y == end_y {
            break;
        }
        let twice_error = 2 * error;
        if twice_error >= dy {
            error += dy;
            x += sx;
        }
        if twice_error <= dx {
            error += dx;
            y += sy;
        }
    }
}

fn draw_line(cel: &mut Cel, from: Point, to: Point, color: Rgba, selection: Option<&Selection>) {
    line_points(from, to, |point| {
        let x = i64::from(point.x) - i64::from(cel.offset.x);
        let y = i64::from(point.y) - i64::from(cel.offset.y);
        set_pixel(cel, x, y, color, selection);
    });
}

fn bounds(cel: &Cel, from: Point, to: Point) -> (i64, i64, i64, i64) {
    let x1 = i64::from(from.x) - i64::from(cel.offset.x);
    let y1 = i64::from(from.y) - i64::from(cel.offset.y);
    let x2 = i64::from(to.x) - i64::from(cel.offset.x);
    let y2 = i64::from(to.y) - i64::from(cel.offset.y);
    (x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2))
}

fn draw_shape(
    cel: &mut Cel,
    from: Point,
    to: Point,
    color: Rgba,
    filled: bool,
    ellipse: bool,
    selection: Option<&Selection>,
) {
    let (left, top, right, bottom) = bounds(cel, from, to);
    if !ellipse {
        // The row-fill fast path assumes the rectangle lies inside the cel.
        // Tiled drawing shifts commands past the edges, so fall back to the
        // bounds-checked per-pixel path there.
        let inside =
            left >= 0 && top >= 0 && right < i64::from(cel.width) && bottom < i64::from(cel.height);
        for y in top..=bottom {
            if filled || y == top || y == bottom {
                if selection.is_none() && inside {
                    let row = y as usize * cel.width as usize;
                    cel.pixels[row + left as usize..=row + right as usize].fill(color);
                } else {
                    for x in left..=right {
                        set_pixel(cel, x, y, color, selection);
                    }
                }
            } else {
                set_pixel(cel, left, y, color, selection);
                set_pixel(cel, right, y, color, selection);
            }
        }
        return;
    }

    // Work in doubled coordinates so half-pixel centers remain exact.
    let width_squared = i128::from(right - left + (right - left) % 2).pow(2);
    let height_squared = i128::from(bottom - top + (bottom - top) % 2).pow(2);
    let boundary = width_squared * height_squared;
    let contains = |x: i64, y: i64| {
        if x < left || x > right || y < top || y > bottom {
            return false;
        }
        let dx = 2 * x - left - right;
        let dy = 2 * y - top - bottom;
        // The nearest pixel centers on either axis always belong to the
        // ellipse, even at the tips of a long, narrow bounding box.
        dx.abs() <= 1
            || dy.abs() <= 1
            || i128::from(dx).pow(2) * height_squared + i128::from(dy).pow(2) * width_squared
                <= boundary
    };
    for y in top..=bottom {
        for x in left..=right {
            if contains(x, y)
                && (filled
                    || !contains(x - 1, y)
                    || !contains(x + 1, y)
                    || !contains(x, y - 1)
                    || !contains(x, y + 1))
            {
                set_pixel(cel, x, y, color, selection);
            }
        }
    }
}

fn flood_fill(cel: &mut Cel, at: Point, color: Rgba, selection: Option<&Selection>) {
    let start = cel
        .index_of(at)
        .expect("batch validation checked fill coordinate");
    let target = cel.pixels[start];
    if color == target || selection.is_some_and(|mask| !mask.contains(at)) {
        return;
    }
    let width = cel.width as usize;
    let len = cel.pixels.len();
    let mut pending = vec![start as u32];
    cel.pixels[start] = color;
    while let Some(index) = pending.pop() {
        let i = index as usize;
        let mut visit = |j: usize| {
            if cel.pixels[j] != target {
                return;
            }
            if let Some(mask) = selection {
                let point = Point::new(
                    cel.offset.x + (j % width) as i32,
                    cel.offset.y + (j / width) as i32,
                );
                if !mask.contains(point) {
                    return;
                }
            }
            cel.pixels[j] = color;
            pending.push(j as u32);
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
        if i + width < len {
            visit(i + width);
        }
    }
}

#[cfg(test)]
mod tests;
