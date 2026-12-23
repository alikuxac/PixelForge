use std::error::Error as StdError;
use std::fmt;

mod command;
mod editor;
mod effects;
mod font;
mod project;
mod render;
mod scene3d;
mod selection;
mod tilemap;
pub use command::Command;
pub use editor::{
    Clipboard, Edit, EditPreview, EditSnapshot, EditTarget, Editor, Layer, PreparedBatch,
    adjust_brightness_contrast, adjust_color_balance, adjust_hue_saturation, blend_pixel,
    source_over,
};
pub use effects::Effect;
pub use font::{ADVANCE as FONT_ADVANCE, LINE_HEIGHT as FONT_LINE_HEIGHT};
pub use project::{Frame, FrameCel, LayerInfo, Project, Tag};
pub use render::line_points;
pub use scene3d::{Camera3d, Primitive3d, Scene3d, Shape3d};
pub use selection::{Combine, Selection, Transform};
pub use tilemap::{Terrain, TerrainMode, TerrainSample, Tile, TileCell, Tilemap};

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum LayerContent {
    #[default]
    Raster,
    Scene3d(Scene3d),
    Tilemap(Tilemap),
}

impl LayerContent {
    pub fn validate(&self, canvas: [u32; 2]) -> Result<(), EngineError> {
        match self {
            Self::Raster => Ok(()),
            Self::Scene3d(scene) => scene.validate(),
            Self::Tilemap(tilemap) => tilemap.validate(canvas),
        }
    }

    pub fn render(&self, canvas: [u32; 2]) -> Result<Cel, EngineError> {
        match self {
            Self::Raster => Err(EngineError::WrongLayerType),
            Self::Scene3d(scene) => scene.render(canvas),
            Self::Tilemap(tilemap) => tilemap.render(canvas),
        }
    }

    pub fn heap_bytes(&self) -> usize {
        match self {
            Self::Raster => 0,
            Self::Scene3d(scene) => {
                scene.objects.len() * size_of::<Shape3d>()
                    + scene
                        .objects
                        .iter()
                        .map(|object| object.name.len())
                        .sum::<usize>()
            }
            Self::Tilemap(tilemap) => tilemap.heap_bytes(),
        }
    }

    pub fn estimated_work(&self, canvas: [u32; 2]) -> Result<u64, EngineError> {
        match self {
            Self::Raster => Ok(0),
            Self::Scene3d(scene) => scene.estimated_work(canvas),
            Self::Tilemap(tilemap) => {
                tilemap.validate(canvas)?;
                Ok(u64::from(canvas[0]) * u64::from(canvas[1]))
            }
        }
    }

    pub fn is_raster(&self) -> bool {
        matches!(self, Self::Raster)
    }

    pub(crate) fn same_kind(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

pub type Rgba = [u8; 4];

pub const MAX_CEL_PIXELS: usize = 16_777_216;
pub const MAX_COMMANDS_PER_BATCH: usize = 65_536;
pub const MAX_RASTER_WORK_PER_BATCH: u64 = 64 * 1024 * 1024;
pub const MAX_HISTORY_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_HISTORY_ENTRIES: usize = 256;
pub const MAX_DOCUMENT_PIXELS: usize = MAX_CEL_PIXELS * 4;
pub const MAX_FRAMES: usize = 1024;
pub const MAX_DURATION_MS: u32 = 600_000;
pub const MAX_TAGS: usize = 1024;
pub const MAX_LAYERS: usize = 256;
pub const MAX_LAYER_NAME_CHARS: usize = 128;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    Difference,
    Exclusion,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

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
    InvalidEffect,
    InvalidScene3d,
    InvalidTilemap,
    WrongLayerType,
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
            Self::InvalidEffect => f.write_str("effect parameter is out of range"),
            Self::InvalidScene3d => f.write_str("3D scene parameters are invalid or exceed the scene limit"),
            Self::InvalidTilemap => f.write_str("tilemap dimensions, cells, tiles or terrain properties are invalid"),
            Self::WrongLayerType => f.write_str("this operation requires a compatible layer type; use RasterizeLayer before editing raster pixels"),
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
    pub fn into_pixels(self) -> Vec<Rgba> {
        self.pixels
    }

    pub fn get(&self, point: Point) -> Option<Rgba> {
        self.index_of(point).map(|index| self.pixels[index])
    }

    fn scaled(&self, factor: u32) -> Result<Self, EngineError> {
        let width = self
            .width
            .checked_mul(factor)
            .ok_or(EngineError::InvalidTransform)?;
        let height = self
            .height
            .checked_mul(factor)
            .ok_or(EngineError::InvalidTransform)?;
        let offset = Point::new(
            self.offset
                .x
                .checked_mul(factor as i32)
                .ok_or(EngineError::InvalidTransform)?,
            self.offset
                .y
                .checked_mul(factor as i32)
                .ok_or(EngineError::InvalidTransform)?,
        );
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            let sy = (y / factor) as usize;
            for x in 0..width {
                let sx = (x / factor) as usize;
                pixels.push(self.pixels[sy * self.width as usize + sx]);
            }
        }
        Self::from_pixels(width, height, offset, pixels)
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

pub(crate) fn validate_dimensions(
    width: u32,
    height: u32,
    offset: Point,
) -> Result<usize, EngineError> {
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

#[cfg(test)]
mod tests;
