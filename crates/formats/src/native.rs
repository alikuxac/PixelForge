//! PXF v1 stores a JSON manifest and straight RGBA8 cels in frame order,
//! bottom layer first. No path names come from the manifest.
use crate::{Result, read_entry};
use anyhow::{Context, ensure};
use pixelforge_engine::{
    BlendMode, Cel, Editor, Frame, FrameCel, LayerInfo, MAX_CEL_PIXELS, MAX_DOCUMENT_PIXELS,
    MAX_FRAMES, MAX_LAYERS, MAX_TAGS, Point, Project, Rgba, Tag,
};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, Write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const VERSION: u32 = 1;
const MAX_MANIFEST: usize = 32 * 1024 * 1024;
const MANIFEST: &str = "project.json";
const PIXELS: &str = "pixels.rgba";

#[derive(Debug)]
pub struct NativeProject {
    pub editor: Editor,
    pub palette: Vec<Rgba>,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    width: u32,
    height: u32,
    active_layer: usize,
    active_frame: usize,
    layers: Vec<LayerMeta>,
    frames: Vec<FrameMeta>,
    tags: Vec<TagMeta>,
    palette: Vec<Rgba>,
}

#[derive(Serialize, Deserialize)]
struct LayerMeta {
    name: String,
    // Files written before blend modes existed have no such field.
    #[serde(default)]
    blend_mode: BlendMode,
    visible: bool,
    locked: bool,
    opacity: u8,
    // Files written before clipping masks existed have no such field.
    #[serde(default)]
    clipped: bool,
}

#[derive(Serialize, Deserialize)]
struct FrameMeta {
    duration_ms: u32,
    cels: Vec<CelMeta>,
}

#[derive(Serialize, Deserialize)]
struct CelMeta {
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    opacity: u8,
}

#[derive(Serialize, Deserialize)]
struct TagMeta {
    name: String,
    from: usize,
    to: usize,
}

pub fn save_pxf(editor: &Editor, palette: &[Rgba], writer: impl Write + Seek) -> Result<()> {
    let project = editor.project();
    let manifest = Manifest {
        version: VERSION,
        width: project.width,
        height: project.height,
        active_layer: project.active_layer,
        active_frame: project.active_frame,
        layers: project
            .layers
            .into_iter()
            .map(|l| LayerMeta {
                name: l.name,
                blend_mode: l.blend_mode,
                visible: l.visible,
                locked: l.locked,
                opacity: l.opacity,
                clipped: l.clipped,
            })
            .collect(),
        frames: project
            .frames
            .iter()
            .map(|frame| FrameMeta {
                duration_ms: frame.duration_ms,
                cels: frame
                    .cels
                    .iter()
                    .map(|item| CelMeta {
                        width: item.cel.width(),
                        height: item.cel.height(),
                        x: item.cel.offset().x,
                        y: item.cel.offset().y,
                        opacity: item.opacity,
                    })
                    .collect(),
            })
            .collect(),
        tags: project
            .tags
            .into_iter()
            .map(|t| TagMeta {
                name: t.name,
                from: t.from,
                to: t.to,
            })
            .collect(),
        palette: palette.to_vec(),
    };
    let json = serde_json::to_vec(&manifest)?;
    ensure!(
        json.len() <= MAX_MANIFEST,
        "Project metadata exceeds 32 MiB"
    );
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut archive = ZipWriter::new(writer);
    archive.start_file(MANIFEST, options)?;
    archive.write_all(&json)?;
    archive.start_file(PIXELS, options)?;
    for frame in project.frames {
        for item in frame.cels {
            archive.write_all(item.cel.pixels().as_flattened())?;
        }
    }
    archive.finish()?.flush()?;
    Ok(())
}

pub fn load_pxf(reader: impl Read + Seek) -> Result<NativeProject> {
    let mut archive = ZipArchive::new(reader).context("Invalid PixelForge archive")?;
    let meta: Manifest = serde_json::from_slice(&read_entry(&mut archive, MANIFEST, MAX_MANIFEST)?)
        .context("Invalid project metadata")?;
    ensure!(
        meta.version == VERSION,
        "Unsupported PXF version {}",
        meta.version
    );
    ensure!(
        (1..=MAX_LAYERS).contains(&meta.layers.len())
            && (1..=MAX_FRAMES).contains(&meta.frames.len())
            && meta.tags.len() <= MAX_TAGS,
        "Invalid layer, frame or tag count"
    );
    let mut count = 0;
    for frame in &meta.frames {
        ensure!(
            frame.cels.len() == meta.layers.len(),
            "Each layer needs a cel in every frame"
        );
        for item in &frame.cels {
            let n = u64::from(item.width) * u64::from(item.height);
            ensure!(
                (1..=MAX_CEL_PIXELS as u64).contains(&n),
                "Invalid cel dimensions"
            );
            count += n;
            ensure!(
                count <= MAX_DOCUMENT_PIXELS as u64,
                "Project exceeds the pixel budget"
            );
        }
    }
    let mut raw = archive.by_name(PIXELS).context("Missing project pixels")?;
    ensure!(raw.size() == count * 4, "Incorrect pixel stream size");
    let mut frames = Vec::with_capacity(meta.frames.len());
    for frame in meta.frames {
        let mut cels = Vec::with_capacity(frame.cels.len());
        for item in frame.cels {
            let mut pixels = vec![[0; 4]; (item.width * item.height) as usize];
            raw.read_exact(pixels.as_flattened_mut())?;
            let cel =
                Cel::from_pixels(item.width, item.height, Point::new(item.x, item.y), pixels)?;
            cels.push(FrameCel {
                cel: cel.into(),
                opacity: item.opacity,
            });
        }
        frames.push(Frame {
            duration_ms: frame.duration_ms,
            cels,
        });
    }
    // Reading to EOF also triggers ZIP CRC validation.
    ensure!(raw.read(&mut [0])? == 0, "Unexpected trailing pixels");
    let project = Project {
        width: meta.width,
        height: meta.height,
        active_layer: meta.active_layer,
        active_frame: meta.active_frame,
        layers: meta
            .layers
            .into_iter()
            .map(|l| LayerInfo {
                name: l.name,
                blend_mode: l.blend_mode,
                visible: l.visible,
                locked: l.locked,
                opacity: l.opacity,
                clipped: l.clipped,
            })
            .collect(),
        frames,
        tags: meta
            .tags
            .into_iter()
            .map(|t| Tag {
                name: t.name,
                from: t.from,
                to: t.to,
            })
            .collect(),
    };
    Ok(NativeProject {
        editor: Editor::from_project(project)?,
        palette: meta.palette,
    })
}
