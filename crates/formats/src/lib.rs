//! Portable, lossless projects and interchange formats. No editor UI or history is serialized.

use anyhow::{Context, ensure};
use pixelforge_engine::Editor;
use std::fs::File;
use std::io::{BufWriter, Read, Seek, Write};
use std::path::Path;
use zip::ZipArchive;

mod images;
mod native;
mod palette;
mod pxo;

pub use anyhow::Result;
pub use images::{
    ExportConfig, FrameRange, ScaleMode, export_apng, export_gif, export_gif_custom, export_png,
    export_png_custom, export_sheet, export_sheet_custom, import_png, write_png,
};
pub use native::{NativeProject, load_pxf, save_pxf};
pub use palette::{MAX_PALETTE_COLORS, export_palette, import_palette};
pub use pxo::import_pxo;

#[derive(Debug)]
pub struct Import {
    pub editor: Editor,
    pub warnings: Vec<String>,
}

/// Only replace an existing destination after all encoding, flushing and syncing succeeds.
pub fn write_atomic(
    path: &Path,
    encode: impl FnOnce(&mut BufWriter<&mut File>) -> Result<()>,
) -> Result<()> {
    let directory = path.parent().context("Missing destination directory")?;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    {
        let mut writer = BufWriter::new(temporary.as_file_mut());
        encode(&mut writer)?;
        writer.flush()?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist(path)?;
    Ok(())
}

// Enforce the limit on the actual decompressed bytes as well as the ZIP directory.
fn read_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    max: usize,
) -> Result<Vec<u8>> {
    let file = archive
        .by_name(name)
        .with_context(|| format!("Missing {name}"))?;
    let size = file.size();
    ensure!(size <= max as u64, "{name} is too large");
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == size, "Incorrect size for {name}");
    Ok(bytes)
}
