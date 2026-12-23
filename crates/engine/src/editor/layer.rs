use crate::{BlendMode, Cel, LayerContent, LayerInfo, Point, Rgba};
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Layer {
    pub(super) info: Arc<LayerInfo>,
    pub(super) cel: Arc<Cel>,
    pub(super) content: Arc<LayerContent>,
    pub(super) cel_opacity: u8,
}

impl Layer {
    pub(super) fn new(name: String, cel: Cel) -> Self {
        Self {
            info: Arc::new(LayerInfo {
                name,
                blend_mode: BlendMode::default(),
                visible: true,
                locked: false,
                opacity: 255,
                clipped: false,
            }),
            cel: Arc::new(cel),
            content: Arc::new(LayerContent::Raster),
            cel_opacity: 255,
        }
    }
    pub const fn cel_opacity(&self) -> u8 {
        self.cel_opacity
    }

    pub fn combined_opacity(&self) -> u8 {
        ((u16::from(self.info.opacity) * u16::from(self.cel_opacity) + 127) / 255) as u8
    }
    pub fn name(&self) -> &str {
        &self.info.name
    }
    pub fn visible(&self) -> bool {
        self.info.visible
    }
    pub fn locked(&self) -> bool {
        self.info.locked
    }
    pub fn opacity(&self) -> u8 {
        self.info.opacity
    }
    pub fn blend_mode(&self) -> BlendMode {
        self.info.blend_mode
    }
    pub fn clipped(&self) -> bool {
        self.info.clipped
    }
    pub fn cel(&self) -> &Cel {
        &self.cel
    }
    pub fn content(&self) -> &LayerContent {
        &self.content
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Clipboard {
    pub(super) origin: Point,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) pixels: Vec<Rgba>,
    pub(super) mask: Vec<bool>,
}

impl Clipboard {
    pub const fn origin(&self) -> Point {
        self.origin
    }
    pub const fn width(&self) -> u32 {
        self.width
    }
    pub const fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }
    pub fn mask(&self) -> &[bool] {
        &self.mask
    }
}
