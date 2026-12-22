use super::Clipboard;
use crate::{BlendMode, Command, Effect, Point, Rgba, Selection, Tag, Transform};

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Draw(Vec<Command>),
    DrawTiled(Vec<Command>),
    SetSelection(Option<Selection>),
    CopyRegion {
        from: Point,
        to: Point,
        width: u32,
        height: u32,
    },
    ReplaceColor {
        from: Rgba,
        to: Rgba,
    },
    Outline(Rgba),
    MovePixels(Point),
    AddLayer,
    DuplicateLayer,
    DeleteLayer,
    MoveLayer(usize),
    MergeDown,
    SetVisible(bool),
    SetLocked(bool),
    SetOpacity(u8),
    SetBlendMode(BlendMode),
    SetClipped(bool),
    AdjustColor {
        hue_degrees: i32,
        saturation_multiplier: f32,
    },
    AdjustBrightnessContrast {
        brightness: i32,
        contrast: i32,
    },
    AdjustColorBalance {
        red: i32,
        green: i32,
        blue: i32,
    },
    RenameLayer(String),
    SetCelOpacity(u8),
    AddFrame,
    DuplicateFrame,
    DeleteFrame,
    MoveFrame(usize),
    SetDuration(u32),
    AddTag(Tag),
    UpdateTag(usize, Tag),
    DeleteTag(usize),
    Transform(Transform),
    ClearSelectionPixels,
    Paste {
        clipboard: Clipboard,
        at: Point,
    },
    Crop {
        origin: Point,
        width: u32,
        height: u32,
    },
    Text {
        text: String,
        at: Point,
        color: Rgba,
        scale: u32,
    },
    ColorSelect {
        at: Point,
        tolerance: u8,
    },
    InvertSelection,
    Effect(Effect),
    ResizeCanvas {
        width: u32,
        height: u32,
        anchor: u8,
    },
    ScaleCanvas {
        factor: u32,
    },
}

impl Edit {
    pub(super) fn writes_pixels(&self) -> bool {
        matches!(
            self,
            Self::Draw(_)
                | Self::ReplaceColor { .. }
                | Self::Outline(_)
                | Self::MovePixels(_)
                | Self::Transform(_)
                | Self::AdjustColor { .. }
                | Self::AdjustBrightnessContrast { .. }
                | Self::AdjustColorBalance { .. }
                | Self::ClearSelectionPixels
                | Self::Paste { .. }
                | Self::DrawTiled(_)
                | Self::CopyRegion { .. }
                | Self::Text { .. }
                | Self::Effect(_)
                | Self::ResizeCanvas { .. }
                | Self::ScaleCanvas { .. }
        )
    }
}
