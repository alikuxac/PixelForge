use pixelforge_engine::{Scene3d, TerrainSample, TileCell, Tilemap};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Response {
    pub(super) summary: String,
    pub(super) commands: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Operation {
    Pixel {
        x: i32,
        y: i32,
        color: String,
    },
    Fill {
        x: i32,
        y: i32,
        color: String,
    },
    Line {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
    },
    Brush {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        size: u32,
    },
    Shade {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        size: u32,
        amount: i16,
    },
    FillTolerance {
        x: i32,
        y: i32,
        color: String,
        tolerance: u8,
    },
    Rectangle {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
    Ellipse {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
    Gradient {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        start: String,
        end: String,
        dither: bool,
    },
    Curve {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        cx: i32,
        cy: i32,
        color: String,
    },
    Text {
        text: String,
        x: i32,
        y: i32,
        color: String,
        scale: u32,
    },
    ColorSelect {
        x: i32,
        y: i32,
        tolerance: u8,
    },
    InvertSelection {},
    Effect {
        kind: String,
        amount: u32,
        seed: u64,
    },
    ResizeCanvas {
        width: u32,
        height: u32,
        anchor: u8,
    },
    ScaleCanvas {
        factor: u32,
    },
    Outline {
        color: String,
    },
    ReplaceColor {
        from: String,
        to: String,
    },
    Move {
        dx: i32,
        dy: i32,
    },
    AddLayer {
        name: String,
    },
    AddScene3dLayer {
        name: String,
    },
    AddTilemapLayer {
        name: String,
        tile_width: u32,
        tile_height: u32,
    },
    ConvertToTilemap {
        tile_width: u32,
        tile_height: u32,
    },
    RasterizeLayer {},
    SetScene3d {
        scene: Scene3d,
    },
    SetTilemap {
        tilemap: Tilemap,
    },
    PaintTileTerrain {
        samples: Vec<TerrainSample>,
        terrain: i16,
    },
    PaintTileCells {
        cells: Vec<[u32; 2]>,
        tile: Option<TileCell>,
    },
    AddFrame {},
    DuplicateFrame {},
    Duration {
        ms: u32,
    },
    Crop {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    CopyRegion {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        dx: i32,
        dy: i32,
    },
    SelectRect {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
    },
    SelectEllipse {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
    },
    SelectLasso {
        points: Vec<i32>,
    },
    Deselect {},
    ClearSelection {},
    BrightnessContrast {
        brightness: i32,
        contrast: i32,
    },
    ColorBalance {
        red: i32,
        green: i32,
        blue: i32,
    },
    HueSaturation {
        hue: i32,
        saturation: i32,
    },
    TiledPixel {
        x: i32,
        y: i32,
        color: String,
    },
    TiledFill {
        x: i32,
        y: i32,
        color: String,
    },
    TiledLine {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
    },
    TiledBrush {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        size: u32,
    },
    TiledShade {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        size: u32,
        amount: i16,
    },
    TiledRectangle {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
    TiledEllipse {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
}
