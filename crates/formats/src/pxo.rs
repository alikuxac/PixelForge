//! Read-only import of ZIP-based Pixelorama projects (PXO versions 7 and 8).
//! See the tagged Project.serialize, OpenSave.save_pxo_file and Frame.get_duration_in_seconds.

use crate::{Import, Result, read_entry};
use anyhow::{Context, bail, ensure};
use pixelforge_engine::{
    BlendMode, Cel, Editor, Frame, FrameCel, LayerInfo, MAX_CEL_PIXELS, MAX_DOCUMENT_PIXELS,
    MAX_DURATION_MS, MAX_FRAMES, MAX_LAYERS, MAX_TAGS, Point, Project, Tag,
};
use serde::{Deserialize, de::IgnoredAny};
use std::io::{Read, Seek};
use zip::ZipArchive;

#[derive(Deserialize)]
struct Pxo {
    pxo_version: u32,
    color_mode: i32,
    size_x: u32,
    size_y: u32,
    fps: f64,
    #[serde(default)]
    current_frame: usize,
    #[serde(default)]
    current_layer: usize,
    layers: Vec<PxoLayer>,
    frames: Vec<PxoFrame>,
    #[serde(default)]
    tags: Vec<PxoTag>,
    #[serde(default)]
    palettes: Vec<IgnoredAny>,
    #[serde(default)]
    brushes: Vec<IgnoredAny>,
    #[serde(default)]
    reference_images: Vec<IgnoredAny>,
    #[serde(default)]
    tilesets: Vec<IgnoredAny>,
    #[serde(default)]
    guides: Vec<IgnoredAny>,
    #[serde(default)]
    vanishing_points: Vec<IgnoredAny>,
    #[serde(default)]
    has_mask: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PxoLayer {
    #[serde(rename = "type")]
    kind: i32,
    name: String,
    visible: Option<bool>,
    locked: bool,
    opacity: Option<f64>,
    blend_mode: i32,
    clipping_mask: bool,
    parent: Option<i32>,
    effects: Vec<IgnoredAny>,
    animated_params: String,
    link_sets: Vec<IgnoredAny>,
    new_cels_linked: bool,
}

#[derive(Deserialize)]
struct PxoFrame {
    duration: f64,
    cels: Vec<PxoCel>,
}

#[derive(Deserialize)]
struct PxoCel {
    image_size: Option<String>,
    offset: Option<String>,
    opacity: Option<f64>,
    #[serde(default)]
    z_index: i32,
}

#[derive(Deserialize)]
struct PxoTag {
    name: String,
    from: usize,
    to: usize,
}

/// Imports editable RGBA cels. Never substitutes the optional flattened images
/// for missing pixel data, or extracts files from the archive to disk.
pub fn import_pxo(reader: impl Read + Seek) -> Result<Import> {
    let mut archive = ZipArchive::new(reader).context("Expected a ZIP-based Pixelorama project")?;
    let bytes = read_entry(&mut archive, "data.json", 16 * 1024 * 1024)?;
    let pxo: Pxo = serde_json::from_slice(&bytes).context("Invalid Pixelorama data.json")?;
    ensure!(
        (7..=8).contains(&pxo.pxo_version),
        "Unsupported PXO version {}. PixelForge supports PXO 7-8",
        pxo.pxo_version
    );
    ensure!(
        pxo.color_mode == 5,
        "Unsupported Pixelorama color mode {}. Only RGBA8 is supported",
        pxo.color_mode
    );
    ensure!(pxo.fps > 0.0, "Invalid Pixelorama frame rate");
    pixel_count(pxo.size_x, pxo.size_y)?;
    ensure!(
        (1..=MAX_LAYERS).contains(&pxo.layers.len()) && pxo.current_layer < pxo.layers.len(),
        "Invalid PXO layer count or active layer"
    );
    ensure!(
        (1..=MAX_FRAMES).contains(&pxo.frames.len()) && pxo.current_frame < pxo.frames.len(),
        "Invalid PXO frame count or active frame"
    );
    ensure!(pxo.tags.len() <= MAX_TAGS, "Too many PXO tags");

    let mut warnings = Vec::new();
    for (omitted, label) in [
        (!pxo.palettes.is_empty(), "project palettes"),
        (!pxo.brushes.is_empty(), "brushes"),
        (!pxo.reference_images.is_empty(), "reference images"),
        (
            !pxo.tilesets.is_empty() || pxo.has_mask,
            "tile sets or masks",
        ),
        (
            !pxo.guides.is_empty() || !pxo.vanishing_points.is_empty(),
            "guides or vanishing points",
        ),
    ] {
        if omitted {
            warnings.push(format!("Skipped Pixelorama {label}."));
        }
    }
    if pxo
        .layers
        .iter()
        .any(|layer| layer.new_cels_linked || !layer.link_sets.is_empty())
    {
        warnings.push("Linked cels were imported as independent copies.".into());
    }
    let mut layers = Vec::with_capacity(pxo.layers.len());
    for (index, layer) in pxo.layers.into_iter().enumerate() {
        layers.push(layer.into_info(index + 1)?);
    }
    let mut tags = Vec::with_capacity(pxo.tags.len());
    for tag in pxo.tags {
        // UI tag ranges are one-based and inclusive. Current layer and frame are zero-based.
        ensure!(
            tag.from > 0 && tag.from <= tag.to && tag.to <= pxo.frames.len(),
            "Invalid PXO tag range"
        );
        tags.push(Tag {
            name: tag.name,
            from: tag.from - 1,
            to: tag.to - 1,
        });
    }
    let mut frames = Vec::with_capacity(pxo.frames.len());
    let mut remaining = MAX_DOCUMENT_PIXELS;
    for (index, frame) in pxo.frames.into_iter().enumerate() {
        let number = index + 1;
        let duration_ms = (frame.duration * 1000.0 / pxo.fps).round();
        ensure!(
            (1.0..=f64::from(MAX_DURATION_MS)).contains(&duration_ms),
            "Invalid duration for frame {number}"
        );
        ensure!(
            frame.cels.len() == layers.len(),
            "Frame {number} needs one cel per layer"
        );
        let mut cels = Vec::with_capacity(layers.len());
        for (layer, data) in frame.cels.into_iter().enumerate() {
            let path = format!("image_data/frames/{number}/layer_{}", layer + 1);
            let canvas = (pxo.size_x, pxo.size_y);
            cels.push(data.load(&mut archive, &path, canvas, &mut remaining)?);
        }
        frames.push(Frame {
            duration_ms: duration_ms as u32,
            cels,
        });
    }
    let editor = Editor::from_project(Project {
        width: pxo.size_x,
        height: pxo.size_y,
        active_frame: pxo.current_frame,
        active_layer: pxo.current_layer,
        layers,
        frames,
        tags,
    })?;
    Ok(Import { editor, warnings })
}

impl PxoLayer {
    fn into_info(self, number: usize) -> Result<LayerInfo> {
        if self.kind != 0 {
            let label = match self.kind {
                1 => "group",
                2 => "3D",
                3 => "tilemap",
                4 => "audio",
                _ => "unknown",
            };
            bail!("Unsupported Pixelorama {label} layer {number}. Only pixel layers are supported");
        }
        ensure!(
            self.parent.unwrap_or(-1) == -1,
            "Unsupported group on layer {number}"
        );
        ensure!(
            self.blend_mode == 0,
            "Unsupported blend mode on layer {number}"
        );
        ensure!(
            !self.clipping_mask,
            "Unsupported clipping mask on layer {number}"
        );
        ensure!(
            self.effects.is_empty(),
            "Unsupported layer effects on layer {number}"
        );
        // The default Godot dictionary contains an empty opacity map. Each
        // actual keyframe includes an ID, easing, transition and value.
        ensure!(
            !self.animated_params.contains(r#""value""#),
            "Unsupported animated opacity on layer {number}"
        );
        Ok(LayerInfo {
            name: if self.name.trim().is_empty() {
                format!("Layer {number}")
            } else {
                self.name
            },
            visible: self.visible.unwrap_or(true),
            locked: self.locked,
            opacity: opacity(self.opacity)?,
            blend_mode: BlendMode::default(),
            clipped: false,
        })
    }
}

impl PxoCel {
    fn load(
        self,
        archive: &mut ZipArchive<impl Read + Seek>,
        path: &str,
        canvas: (u32, u32),
        remaining: &mut usize,
    ) -> Result<FrameCel> {
        ensure!(self.z_index == 0, "Unsupported cel z-index in {path}");
        let (width, height) = match self.image_size {
            Some(size) => {
                let point = vector(&size).context("Invalid cel image_size")?;
                (u32::try_from(point.x)?, u32::try_from(point.y)?)
            }
            None => canvas,
        };
        let offset = self
            .offset
            .as_deref()
            .map(vector)
            .transpose()
            .context("Invalid cel offset")?
            .unwrap_or_default();
        let count = pixel_count(width, height)?;
        *remaining = remaining
            .checked_sub(count)
            .context("PXO exceeds document pixel limit")?;
        let bytes = read_entry(archive, path, count * 4)?;
        ensure!(bytes.len() == count * 4, "Wrong RGBA byte count for {path}");
        let pixels = bytes.as_chunks::<4>().0.to_vec();
        let cel = Cel::from_pixels(width, height, offset, pixels)?;
        Ok(FrameCel {
            cel: cel.into(),
            opacity: opacity(self.opacity)?,
        })
    }
}

fn pixel_count(width: u32, height: u32) -> Result<usize> {
    let count = u64::from(width) * u64::from(height);
    ensure!(
        (1..=MAX_CEL_PIXELS as u64).contains(&count),
        "Invalid PXO dimensions {width}×{height}"
    );
    Ok(count as usize)
}

fn opacity(value: Option<f64>) -> Result<u8> {
    let value = value.unwrap_or(1.0);
    ensure!((0.0..=1.0).contains(&value), "Invalid PXO opacity");
    Ok((value * 255.0).round() as u8)
}

// PixelCel uses var_to_str for image_size ("Vector2i(w, h)"), while BaseCel
// writes offset via JSON.stringify ("(x, y)"). Parse only integer pairs.
fn vector(value: &str) -> Result<Point> {
    let body = value.strip_prefix("Vector2i").unwrap_or(value);
    let (x, y) = body
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.split_once(','))
        .context("Expected an integer pair")?;
    Ok(Point::new(x.trim().parse()?, y.trim().parse()?))
}
