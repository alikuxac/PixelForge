mod dialog;
mod io;
mod menu;
mod new_canvas;
mod palette;
mod session;

use crate::{Document, PixelForgeApp, recovery::Draft, timeline::TagForm};
use pixelforge_engine::Point;
use pixelforge_formats::ExportConfig;
use std::path::{Path, PathBuf};

pub struct Files {
    source: Option<PathBuf>,
    saved: Option<(u64, usize)>,
    closing: bool,
    title: String,
    #[expect(dead_code)]
    label: String,
}
impl Default for Files {
    fn default() -> Self {
        Self {
            source: None,
            saved: Some((0, 0)),
            closing: false,
            title: String::new(),
            label: String::new(),
        }
    }
}

impl Files {
    pub fn document_name(&self) -> String {
        self.source
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(
                || "Untitled".into(),
                |name| name.to_string_lossy().into_owned(),
            )
    }

    pub fn has_path(&self) -> bool {
        self.source.is_some()
    }

    pub fn closing(&self) -> bool {
        self.closing
    }

    pub fn saved(&self) -> Option<(u64, usize)> {
        self.saved
    }
}

#[derive(Clone)]
#[expect(dead_code)]
pub enum Output {
    Project,
    Png,
    Sheet(usize),
    Gif,
    Apng,
    Custom {
        kind: CustomKind,
        config: ExportConfig,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomKind {
    Png,
    Gif,
    Sheet(usize),
}

impl Output {
    fn format(self) -> (&'static str, &'static str) {
        match self {
            Self::Project => ("PixelForge project", "pxf"),
            Self::Png => ("Frame PNG", "png"),
            Self::Sheet(_) => ("Sprite sheet", "png"),
            Self::Gif => ("Animated GIF", "gif"),
            Self::Apng => ("Animated PNG", "png"),
            Self::Custom { kind, .. } => match kind {
                CustomKind::Png => ("Frame PNG", "png"),
                CustomKind::Gif => ("Animated GIF", "gif"),
                CustomKind::Sheet(_) => ("Sprite sheet", "png"),
            },
        }
    }
}

pub enum Replace {
    New([u32; 2]),
    Open(PathBuf),
    OpenDialog,
    #[expect(dead_code)]
    CloseTab(usize),
    CloseWindow,
    Update,
}

pub enum Dialog {
    About,
    Shortcuts,
    Updates,
    Welcome,
    Recover(Draft),
    CloseWarning(String),
    New([u32; 2]),
    Confirm(Replace),
    Notice(String, String),
    Sheet(usize),
    Tags(TagForm),
    CustomExport {
        kind: CustomKind,
        config: ExportConfig,
    },
    AdjustColor(ColorAdjust),
    Outline([f32; 4]),
    ReplaceColor {
        from: [f32; 4],
        to: [f32; 4],
    },
    Text {
        text: String,
        scale: u32,
        at: Point,
        color: [u8; 4],
    },
    Effects(EffectChoice),
    ResizeCanvas {
        width: u32,
        height: u32,
        anchor: u8,
    },
    ScaleCanvas {
        factor: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorAdjust {
    pub hue_degrees: i32,
    pub saturation_multiplier: f32,
    pub brightness: i32,
    pub contrast: i32,
    pub red: i32,
    pub green: i32,
    pub blue: i32,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        Self {
            hue_degrees: 0,
            saturation_multiplier: 1.0,
            brightness: 0,
            contrast: 0,
            red: 0,
            green: 0,
            blue: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectKind {
    Invert,
    Desaturate,
    Posterize,
    Threshold,
    Blur,
    Sharpen,
    Noise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectChoice {
    pub kind: EffectKind,
    pub amount: u32,
    pub seed: u64,
}

impl Default for EffectChoice {
    fn default() -> Self {
        Self {
            kind: EffectKind::Invert,
            amount: 4,
            seed: 1,
        }
    }
}

impl EffectChoice {
    pub fn effect(self) -> pixelforge_engine::Effect {
        use pixelforge_engine::Effect;
        match self.kind {
            EffectKind::Invert => Effect::Invert,
            EffectKind::Desaturate => Effect::Desaturate,
            EffectKind::Posterize => Effect::Posterize {
                levels: self.amount.clamp(2, 8) as u8,
            },
            EffectKind::Threshold => Effect::Threshold {
                level: self.amount.clamp(0, 255) as u8,
            },
            EffectKind::Blur => Effect::Blur {
                radius: self.amount.clamp(1, 32),
            },
            EffectKind::Sharpen => Effect::Sharpen,
            EffectKind::Noise => Effect::Noise {
                amount: self.amount.clamp(1, 128) as u8,
                seed: self.seed,
            },
        }
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

impl PixelForgeApp {
    pub(super) fn any_dirty(&self) -> bool {
        self.documents.iter().any(Document::dirty)
    }
}
