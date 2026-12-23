use crate::{Result, read_entry};
use anyhow::{Context, ensure};
use pixelforge_engine::{
    BlendMode, Cel, Editor, Frame, FrameCel, LayerContent, LayerInfo, MAX_CEL_PIXELS,
    MAX_DOCUMENT_PIXELS, MAX_FRAMES, MAX_HISTORY_BYTES, MAX_LAYERS, MAX_TAGS, Point, Project, Rgba,
    Tag,
};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, Write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const RASTER_VERSION: u32 = 1;
const STRUCTURED_VERSION: u32 = 2;
const MAX_MANIFEST: usize = 32 * 1024 * 1024;
const MANIFEST: &str = "project.json";
const PIXELS: &str = "pixels.rgba";
const TILE_PIXELS: &str = "tiles.rgba";

#[derive(Debug)]
pub struct NativeProject {
    pub editor: Editor,
    pub palette: Vec<Rgba>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
struct LayerMeta {
    name: String,
    #[serde(default)]
    blend_mode: BlendMode,
    visible: bool,
    locked: bool,
    opacity: u8,
    #[serde(default)]
    clipped: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameMeta {
    duration_ms: u32,
    cels: Vec<CelMeta>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CelMeta {
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    opacity: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<LayerContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tile_pixels_offset: Option<u64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TagMeta {
    name: String,
    from: usize,
    to: usize,
}

pub fn save_pxf(editor: &Editor, palette: &[Rgba], writer: impl Write + Seek) -> Result<()> {
    let project = editor.project();
    project.validate()?;
    let structured = project.frames.iter().any(|frame| {
        frame
            .cels
            .iter()
            .any(|item| !matches!(&*item.content, LayerContent::Raster))
    });
    let mut tile_pixels = 0;
    let manifest = Manifest {
        version: if structured {
            STRUCTURED_VERSION
        } else {
            RASTER_VERSION
        },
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
                    .map(|item| {
                        let (content, tile_pixels_offset) =
                            content_meta(&item.content, &mut tile_pixels);
                        CelMeta {
                            width: item.cel.width(),
                            height: item.cel.height(),
                            x: item.cel.offset().x,
                            y: item.cel.offset().y,
                            opacity: item.opacity,
                            content,
                            tile_pixels_offset,
                        }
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
    for frame in &project.frames {
        for item in &frame.cels {
            archive.write_all(item.cel.pixels().as_flattened())?;
        }
    }
    if structured {
        archive.start_file(TILE_PIXELS, options)?;
        for frame in &project.frames {
            for item in &frame.cels {
                if let LayerContent::Tilemap(map) = &*item.content {
                    for tile in &map.tiles {
                        archive.write_all(tile.pixels.as_flattened())?;
                    }
                }
            }
        }
    }
    archive.finish()?.flush()?;
    Ok(())
}

fn content_meta(
    content: &LayerContent,
    tile_pixels: &mut u64,
) -> (Option<LayerContent>, Option<u64>) {
    match content {
        LayerContent::Raster => (None, None),
        LayerContent::Scene3d(_) => (Some(content.clone()), None),
        LayerContent::Tilemap(map) => {
            let offset = *tile_pixels;
            let mut map = map.clone();
            for tile in &mut map.tiles {
                *tile_pixels += tile.pixels.len() as u64;
                tile.pixels = Vec::new();
            }
            (Some(LayerContent::Tilemap(map)), Some(offset))
        }
    }
}

pub fn load_pxf(reader: impl Read + Seek) -> Result<NativeProject> {
    let mut archive = ZipArchive::new(reader).context("Invalid PixelForge archive")?;
    let mut meta: Manifest =
        serde_json::from_slice(&read_entry(&mut archive, MANIFEST, MAX_MANIFEST)?)
            .context("Invalid project metadata")?;
    ensure!(
        matches!(meta.version, RASTER_VERSION | STRUCTURED_VERSION),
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
    let mut tile_pixels = 0;
    for frame in &meta.frames {
        ensure!(
            frame.cels.len() == meta.layers.len(),
            "Each layer needs a cel in every frame"
        );
        for item in &frame.cels {
            ensure!(
                meta.version >= STRUCTURED_VERSION
                    || (item.content.is_none() && item.tile_pixels_offset.is_none()),
                "Structured layer data requires PXF version 2"
            );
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
            if let Some(LayerContent::Tilemap(map)) = &item.content {
                ensure!(
                    item.tile_pixels_offset == Some(tile_pixels),
                    "Incorrect tile pixel stream offset"
                );
                let area = u64::from(map.tile_size[0]) * u64::from(map.tile_size[1]);
                ensure!(
                    (1..=MAX_CEL_PIXELS as u64).contains(&area)
                        && map.tiles.iter().all(|tile| tile.pixels.is_empty()),
                    "Invalid tile pixel metadata"
                );
                tile_pixels = area
                    .checked_mul(map.tiles.len() as u64)
                    .and_then(|pixels| tile_pixels.checked_add(pixels))
                    .context("Tile pixel count overflow")?;
                ensure!(
                    tile_pixels <= MAX_HISTORY_BYTES as u64 / 4,
                    "Project exceeds the retained pixel budget"
                );
            } else {
                ensure!(
                    item.tile_pixels_offset.is_none(),
                    "Unexpected tile pixel offset"
                );
            }
        }
    }
    if meta.version >= STRUCTURED_VERSION {
        let mut raw = archive
            .by_name(TILE_PIXELS)
            .context("Missing tile pixels")?;
        ensure!(
            raw.size() == tile_pixels * 4,
            "Incorrect tile pixel stream size"
        );
        for frame in &mut meta.frames {
            for item in &mut frame.cels {
                if let Some(LayerContent::Tilemap(map)) = &mut item.content {
                    let area = (u64::from(map.tile_size[0]) * u64::from(map.tile_size[1])) as usize;
                    for tile in &mut map.tiles {
                        tile.pixels.resize(area, [0; 4]);
                        raw.read_exact(tile.pixels.as_flattened_mut())?;
                    }
                }
            }
        }
        ensure!(raw.read(&mut [0])? == 0, "Unexpected trailing tile pixels");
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
                content: item.content.unwrap_or_default().into(),
            });
        }
        frames.push(Frame {
            duration_ms: frame.duration_ms,
            cels,
        });
    }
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
