//! Raster interchange uses the engine's canvas composites, excluding editor overlays.

use crate::Result;
use anyhow::{Context, ensure};
use pixelforge_engine::{
    Cel, Editor, EngineError, MAX_CEL_PIXELS, MAX_DOCUMENT_PIXELS, Point, Rgba,
};
use std::io::{BufRead, Seek, Write};

/// Output scale mode for custom export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleMode {
    /// Percentage scale (100 = original size, 200 = double, 50 = half …).
    Percent(u32),
    /// Exact output dimensions, scaled with nearest-neighbor sampling.
    Custom { width: u32, height: u32 },
}

impl Default for ScaleMode {
    fn default() -> Self {
        Self::Percent(100)
    }
}

/// Which frames to include in a custom export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameRange {
    /// Every frame in the timeline.
    #[default]
    All,
    /// Inclusive range of frame indices.
    Range { from: usize, to: usize },
}

/// Full configuration for a custom export.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportConfig {
    pub scale: ScaleMode,
    /// Background colour used to fill transparent pixels.
    pub background: Rgba,
    pub frame_range: FrameRange,
    /// File name pattern where `{n}` is replaced by the zero-padded frame index.
    pub naming: String,
}

impl ExportConfig {
    pub fn frame_indices(&self, frame_count: usize) -> Vec<usize> {
        match self.frame_range {
            FrameRange::All => (0..frame_count).collect(),
            FrameRange::Range { from, to } => {
                let from = from.min(frame_count.saturating_sub(1));
                let to = to.min(frame_count.saturating_sub(1));
                if from > to {
                    Vec::new()
                } else {
                    (from..=to).collect()
                }
            }
        }
    }
}

/// Resize a cel with nearest-neighbor sampling.
fn scale_cel(cel: &Cel, scale: &ScaleMode) -> Result<Cel, EngineError> {
    let src_w = cel.width();
    let src_h = cel.height();
    let (dst_w, dst_h) = match scale {
        ScaleMode::Percent(percent) => {
            let factor = (*percent).max(1);
            (
                (u64::from(src_w) * u64::from(factor) / 100).max(1) as u32,
                (u64::from(src_h) * u64::from(factor) / 100).max(1) as u32,
            )
        }
        ScaleMode::Custom { width, height } => (*width, *height),
    };
    let mut pixels = Vec::with_capacity(dst_w as usize * dst_h as usize);
    for y in 0..dst_h {
        let src_y = match scale {
            ScaleMode::Percent(percent) => {
                let factor = (*percent).max(1);
                ((u64::from(y) * 100 / u64::from(factor)) as u32).min(src_h - 1)
            }
            ScaleMode::Custom { width, height: _ } => {
                ((u64::from(y) * u64::from(src_h) / u64::from(*width)) as u32).min(src_h - 1)
            }
        };
        for x in 0..dst_w {
            let src_x = match scale {
                ScaleMode::Percent(percent) => {
                    let factor = (*percent).max(1);
                    ((u64::from(x) * 100 / u64::from(factor)) as u32).min(src_w - 1)
                }
                ScaleMode::Custom { width: _, height } => {
                    ((u64::from(x) * u64::from(src_w) / u64::from(*height)) as u32).min(src_w - 1)
                }
            };
            pixels.push(cel.pixels()[src_y as usize * src_w as usize + src_x as usize]);
        }
    }
    Cel::from_pixels(dst_w, dst_h, Point::default(), pixels)
}

/// Fill fully transparent pixels with the background colour.
fn apply_background(cel: &Cel, background: Rgba) -> Cel {
    let mut pixels = cel.pixels().to_vec();
    for pixel in &mut pixels {
        if pixel[3] == 0 {
            *pixel = background;
        }
    }
    Cel::from_pixels(cel.width(), cel.height(), cel.offset(), pixels)
        .expect("background fill keeps dimensions valid")
}

/// Export a single frame as PNG with custom scale, background and frame index.
pub fn export_png_custom(
    editor: &Editor,
    config: &ExportConfig,
    frame: usize,
    writer: impl Write,
) -> Result<()> {
    let composite = editor.composite_frame(frame)?;
    let scaled = scale_cel(&composite, &config.scale)?;
    let with_bg = apply_background(&scaled, config.background);
    write_png(&with_bg, writer)
}

/// Export selected frames as an animated GIF with custom scale and background.
pub fn export_gif_custom(editor: &Editor, config: &ExportConfig, writer: impl Write) -> Result<()> {
    let frames = config.frame_indices(editor.frame_count());
    ensure!(!frames.is_empty(), "Choose at least one frame to export");

    let composite = editor.composite_frame(frames[0])?;
    let scaled = scale_cel(&composite, &config.scale)?;
    let width = u16::try_from(scaled.width()).context("Canvas is too wide for GIF")?;
    let height = u16::try_from(scaled.height()).context("Canvas is too tall for GIF")?;
    let mut encoder = gif::Encoder::new(writer, width, height, &[])?;
    encoder.set_repeat(gif::Repeat::Infinite)?;

    let mut remainder_ms = 5u64;
    for &index in &frames {
        let ms = u64::from(editor.frame_duration(index)?.max(10)) + remainder_ms;
        let composite = editor.composite_frame(index)?;
        let scaled = scale_cel(&composite, &config.scale)?;
        let with_bg = apply_background(&scaled, config.background);
        let mut pixels = with_bg.into_pixels();
        for pixel in &mut pixels {
            if pixel[3] < 128 {
                *pixel = [0; 4];
            }
        }
        let mut frame = gif::Frame::from_rgba_speed(width, height, pixels.as_flattened_mut(), 10);
        if frames.len() > 1 && frame.transparent.is_none() {
            reserve_clear_color(&mut frame);
        }
        frame.delay = u16::try_from(ms / 10).context("Frame duration is too long for GIF")?;
        remainder_ms = ms % 10;
        frame.dispose = gif::DisposalMethod::Background;
        encoder.write_frame(&frame)?;
    }
    encoder.into_inner()?.flush()?;
    Ok(())
}

/// Export selected frames as a PNG sprite sheet with custom scale and background.
pub fn export_sheet_custom(
    editor: &Editor,
    config: &ExportConfig,
    columns: usize,
    writer: impl Write,
) -> Result<()> {
    let frames = config.frame_indices(editor.frame_count());
    ensure!(
        (1..=frames.len()).contains(&columns),
        "Choose between 1 and {} columns",
        frames.len()
    );

    let first = editor.composite_frame(frames[0])?;
    let first_scaled = scale_cel(&first, &config.scale)?;
    let frame_w = first_scaled.width();
    let frame_h = first_scaled.height();
    let rows = frames.len().div_ceil(columns);
    let sheet_width = frame_w
        .checked_mul(u32::try_from(columns)?)
        .context("Sprite sheet is too wide")?;
    let sheet_height = frame_h
        .checked_mul(u32::try_from(rows)?)
        .context("Sprite sheet is too tall")?;
    ensure!(
        u64::from(sheet_width) * u64::from(sheet_height) <= MAX_DOCUMENT_PIXELS as u64,
        "Sprite sheet exceeds the document pixel limit"
    );

    let mut png = png_writer(writer, sheet_width, sheet_height)?;
    let mut stream = png.stream_writer()?;
    let stride = sheet_width as usize;
    let mut row = vec![[0; 4]; stride * frame_h as usize];
    for start in (0..frames.len()).step_by(columns) {
        let end = (start + columns).min(frames.len());
        row.fill([0; 4]);
        for (column, &frame_index) in frames[start..end].iter().enumerate() {
            let composite = editor.composite_frame(frame_index)?;
            let scaled = scale_cel(&composite, &config.scale)?;
            let with_bg = apply_background(&scaled, config.background);
            let x = column * frame_w as usize;
            for (dst, src) in row
                .chunks_exact_mut(stride)
                .zip(with_bg.pixels().chunks_exact(frame_w as usize))
            {
                dst[x..x + src.len()].copy_from_slice(src);
            }
        }
        stream.write_all(row.as_flattened())?;
    }
    stream.finish()?;
    png.finish()?;
    Ok(())
}

/// Open a static PNG as one editable straight-alpha RGBA layer.
pub fn import_png(reader: impl BufRead + Seek) -> Result<Editor> {
    let mut decoder = png::Decoder::new(reader);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let (width, height) = decoder.read_header_info()?.size();
    let count = u64::from(width) * u64::from(height);
    ensure!(
        count <= MAX_CEL_PIXELS as u64,
        "PNG exceeds the cel pixel limit"
    );
    let mut reader = decoder.read_info()?;
    ensure!(
        reader.info().animation_control.is_none(),
        "Animated PNG import is unsupported"
    );

    // The decoder expands indexed colors, low bit depths and tRNS into 8-bit
    // samples. Grayscale pixels still need their intensity copied to RGB.
    let pixels = match reader.output_color_type() {
        (png::ColorType::Rgba, png::BitDepth::Eight) => {
            let mut pixels = vec![[0; 4]; count as usize];
            reader.next_frame(pixels.as_flattened_mut())?;
            pixels
        }
        (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
            let mut gray = vec![[0; 2]; count as usize];
            reader.next_frame(gray.as_flattened_mut())?;
            gray.into_iter().map(|[g, a]| [g, g, g, a]).collect()
        }
        _ => anyhow::bail!("Unsupported PNG color type"),
    };
    reader.finish()?;
    Ok(Editor::new(Cel::from_pixels(
        width,
        height,
        Point::default(),
        pixels,
    )?))
}

fn png_writer<W: Write>(writer: W, width: u32, height: u32) -> Result<png::Writer<W>> {
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    Ok(encoder.write_header()?)
}

/// Write only the active frame, clipped to the canvas.
pub fn export_png(editor: &Editor, writer: impl Write) -> Result<()> {
    write_png(&editor.composite(), writer)
}

/// Encode an already rendered RGBA image without creating a temporary document.
pub fn write_png(canvas: &Cel, writer: impl Write) -> Result<()> {
    let mut png = png_writer(writer, canvas.width(), canvas.height())?;
    png.write_image_data(canvas.pixels().as_flattened())?;
    png.finish()?;
    Ok(())
}

/// Write a row-major PNG sprite sheet with transparent padding on the final row.
pub fn export_sheet(editor: &Editor, columns: usize, writer: impl Write) -> Result<()> {
    let frames = editor.frame_count();
    ensure!(
        (1..=frames).contains(&columns),
        "Choose between 1 and {frames} columns"
    );
    let [width, height] = editor.canvas_size();
    let rows = frames.div_ceil(columns);
    let sheet_width = width
        .checked_mul(u32::try_from(columns)?)
        .context("Sprite sheet is too wide")?;
    let sheet_height = height
        .checked_mul(u32::try_from(rows)?)
        .context("Sprite sheet is too tall")?;
    ensure!(
        u64::from(sheet_width) * u64::from(sheet_height) <= MAX_DOCUMENT_PIXELS as u64,
        "Sprite sheet exceeds the document pixel limit"
    );

    // Stream one row of frames at a time to avoid retaining the whole sheet.
    let mut png = png_writer(writer, sheet_width, sheet_height)?;
    let mut stream = png.stream_writer()?;
    let stride = sheet_width as usize;
    let mut row = vec![[0; 4]; stride * height as usize];
    for start in (0..frames).step_by(columns) {
        let end = (start + columns).min(frames);
        if end - start < columns {
            row.fill([0; 4]);
        }
        for (column, frame) in (start..end).enumerate() {
            let image = editor.composite_frame(frame)?;
            let x = column * width as usize;
            for (dst, src) in row
                .chunks_exact_mut(stride)
                .zip(image.pixels().chunks_exact(width as usize))
            {
                dst[x..x + src.len()].copy_from_slice(src);
            }
        }
        stream.write_all(row.as_flattened())?;
    }
    stream.finish()?;
    png.finish()?;
    Ok(())
}

/// Write a looping animation with a local palette per frame. GIF has 1-bit
/// transparency and a clock measured in hundredths of a second.
pub fn export_gif(editor: &Editor, writer: impl Write) -> Result<()> {
    let [width, height] = editor.canvas_size();
    let width = u16::try_from(width).context("Canvas is too wide for GIF")?;
    let height = u16::try_from(height).context("Canvas is too tall for GIF")?;
    let mut encoder = gif::Encoder::new(writer, width, height, &[])?;
    encoder.set_repeat(gif::Repeat::Infinite)?;
    // Round cumulative time, so e.g. 60 frames at 16 ms still take 960 ms.
    let mut remainder_ms = 5;
    for index in 0..editor.frame_count() {
        let ms = u64::from(editor.frame_duration(index)?.max(10)) + remainder_ms;
        let mut pixels = editor.composite_frame(index)?.into_pixels();
        for pixel in &mut pixels {
            if pixel[3] < 128 {
                *pixel = [0; 4];
            }
        }
        let mut frame = gif::Frame::from_rgba_speed(width, height, pixels.as_flattened_mut(), 10);
        if editor.frame_count() > 1 && frame.transparent.is_none() {
            reserve_clear_color(&mut frame);
        }
        frame.delay = u16::try_from(ms / 10).context("Frame duration is too long for GIF")?;
        remainder_ms = ms % 10;
        frame.dispose = gif::DisposalMethod::Background;
        encoder.write_frame(&frame)?;
    }
    encoder.into_inner()?.flush()?;
    Ok(())
}

/// Write a looping animated PNG. Every frame is a full-canvas RGBA image with
/// its own delay, so the animation is lossless and keeps full 8-bit alpha.
pub fn export_apng(editor: &Editor, writer: impl Write) -> Result<()> {
    let [width, height] = editor.canvas_size();
    let frames = editor.frame_count();
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if frames > 1 {
        encoder.set_animated(u32::try_from(frames)?, 0)?;
        encoder.set_sep_def_img(false)?;
    }
    let mut png = encoder.write_header()?;
    for index in 0..frames {
        if frames > 1 {
            // APNG delays are a rational number of seconds. Milliseconds over
            // 1000 keeps every duration exact up to the document limit.
            png.set_frame_delay(u16::try_from(editor.frame_duration(index)?)?, 1000)?;
            png.set_dispose_op(png::DisposeOp::Background)?;
            png.set_blend_op(png::BlendOp::Source)?;
        }
        let composite = editor.composite_frame(index)?;
        png.write_image_data(composite.pixels().as_flattened())?;
    }
    png.finish()?;
    Ok(())
}

// Some decoders clear opaque frames to an opaque background even when the
// next frame is transparent. Give every animated frame a transparent index.
fn reserve_clear_color(frame: &mut gif::Frame<'_>) {
    let palette = frame
        .palette
        .as_mut()
        .expect("from_rgba_speed supplies a palette");
    if let Ok(index) = u8::try_from(palette.len() / 3) {
        palette.extend_from_slice(&[0; 3]);
        frame.transparent = Some(index);
        return;
    }

    // A full palette needs one free slot. Remap the least-used entry to
    // its nearest RGB neighbor while keeping those pixels opaque.
    let mut counts = [0usize; 256];
    for &i in frame.buffer.iter() {
        counts[i as usize] += 1;
    }
    let clear = (0..=255u8).min_by_key(|&i| counts[i as usize]).unwrap();
    let colors = palette.as_chunks::<3>().0;
    let nearest = (0..=255u8)
        .filter(|&i| i != clear)
        .min_by_key(|&i| {
            colors[i as usize]
                .iter()
                .zip(colors[clear as usize])
                .map(|(&a, b)| u32::from(a.abs_diff(b)).pow(2))
                .sum::<u32>()
        })
        .unwrap();
    for i in frame.buffer.to_mut() {
        if *i == clear {
            *i = nearest;
        }
    }
    frame.transparent = Some(clear);
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelforge_engine::{Command, Edit, Rgba};
    use std::io::Cursor;

    const A: Rgba = [248, 64, 112, 255];
    const B: Rgba = [10, 80, 120, 128];
    const C: Rgba = [136, 20, 5, 127];
    const T: Rgba = [0; 4];

    fn animation() -> Result<Editor> {
        let mut editor = Editor::new(Cel::new(2, 2, Point::default())?);
        for (index, (x, y, color, ms)) in [(0, 0, A, 56), (1, 0, B, 56), (0, 1, C, 118)]
            .into_iter()
            .enumerate()
        {
            if index != 0 {
                editor.edit(&Edit::AddFrame)?;
            }
            let point = Point::new(x, y);
            editor.apply(&[Command::Line {
                from: point,
                to: point,
                color,
            }])?;
            editor.edit(&Edit::SetDuration(ms))?;
        }
        editor.select_frame(1)?;
        Ok(editor)
    }

    #[test]
    fn png_exports_the_active_visible_composite() -> Result<()> {
        let mut editor = animation()?;
        editor.edit(&Edit::AddLayer)?;
        editor.apply(&[Command::Fill {
            at: Point::default(),
            color: A,
            tolerance: 0,
        }])?;
        editor.edit(&Edit::SetVisible(false))?;
        let mut bytes = vec![];
        export_png(&editor, &mut bytes)?;
        let loaded = import_png(Cursor::new(&bytes))?;
        assert_eq!(loaded.frame_count(), 1);
        assert_eq!(loaded.layers().len(), 1);
        assert_eq!(loaded.cel().pixels(), &[T, B, T, T]);
        assert!(import_png(Cursor::new(&bytes[..bytes.len() - 12])).is_err());
        Ok(())
    }

    #[test]
    fn png_expands_indexed_transparency_and_grayscale() -> Result<()> {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_palette(&[1, 2, 3, 10, 80, 120]);
        encoder.set_trns(&[0, 128]);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&[0b0100_0000])?;
        writer.finish()?;
        let editor = import_png(Cursor::new(bytes))?;
        assert_eq!(editor.cel().pixels(), &[[1, 2, 3, 0], B]);

        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Sixteen);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&[117, 39])?;
        writer.finish()?;
        let editor = import_png(Cursor::new(bytes))?;
        assert_eq!(editor.cel().pixels(), &[[117, 117, 117, 255]]);
        Ok(())
    }

    #[test]
    fn png_rejects_oversized_and_animated_sources() -> Result<()> {
        let mut bytes = vec![];
        let writer = png::Encoder::new(&mut bytes, 4097, 4096).write_header()?;
        drop(writer);
        assert!(
            import_png(Cursor::new(bytes))
                .unwrap_err()
                .to_string()
                .contains("pixel limit")
        );

        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_animated(1, 0)?;
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&[45])?;
        writer.finish()?;
        assert!(import_png(Cursor::new(bytes)).is_err());
        Ok(())
    }

    #[test]
    fn sheet_wraps_and_pads_the_final_row() -> Result<()> {
        let editor = animation()?;
        let mut bytes = vec![];
        assert!(export_sheet(&editor, 0, &mut bytes).is_err());
        assert!(export_sheet(&editor, usize::MAX, &mut bytes).is_err());
        assert!(bytes.is_empty());
        export_sheet(&editor, 2, &mut bytes)?;
        let sheet = import_png(Cursor::new(bytes))?;
        assert_eq!(sheet.canvas_size(), [4, 4]);
        assert_eq!(
            sheet.cel().pixels(),
            &[A, T, T, B, T, T, T, T, T, T, T, T, C, T, T, T]
        );
        assert_eq!(editor.active_frame(), 1);
        Ok(())
    }

    #[test]
    fn gif_converts_alpha_and_rounds_cumulative_delays() -> Result<()> {
        let editor = animation()?;
        let mut bytes = vec![];
        export_gif(&editor, &mut bytes)?;
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut gif = options.read_info(&bytes[..])?;
        assert_eq!(gif.repeat(), gif::Repeat::Infinite);
        let opaque_b = [10, 80, 120, 255];
        for (delay, pixels) in [
            (6, [A, T, T, T]),
            (5, [T, opaque_b, T, T]),
            (12, [T, T, T, T]),
        ] {
            let frame = gif.read_next_frame()?.unwrap();
            assert_eq!(frame.delay, delay);
            assert_eq!(frame.dispose, gif::DisposalMethod::Background);
            assert_eq!(&*frame.buffer, pixels.as_flattened());
        }
        assert!(gif.read_next_frame()?.is_none());
        assert_eq!(editor.active_frame(), 1);
        Ok(())
    }

    #[test]
    fn gif_clears_fully_opaque_frames_before_transparent_ones() -> Result<()> {
        for width in [2, 256] {
            let pixels = (0..width).map(|i| [i as u8, 30, 50, 255]).collect();
            let mut editor = Editor::new(Cel::from_pixels(width, 1, Point::default(), pixels)?);
            editor.edit(&Edit::AddFrame)?;
            let mut bytes = vec![];
            export_gif(&editor, &mut bytes)?;
            let mut gif = gif::Decoder::new(&bytes[..])?;
            let first = gif.read_next_frame()?.unwrap();
            assert_eq!(first.dispose, gif::DisposalMethod::Background);
            let clear = first.transparent.expect("clear to transparent after frame");
            assert!(!first.buffer.contains(&clear));
            let second = gif.read_next_frame()?.unwrap();
            assert!(second.buffer.iter().all(|&i| Some(i) == second.transparent));
        }
        Ok(())
    }

    #[test]
    fn gif_rejects_unrepresentable_dimensions_before_writing() -> Result<()> {
        let editor = Editor::new(Cel::new(65_536, 1, Point::default())?);
        let mut bytes = vec![];
        assert!(export_gif(&editor, &mut bytes).is_err());
        assert!(bytes.is_empty());
        Ok(())
    }
}
