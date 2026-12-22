use crate::Result;
use anyhow::{Context, ensure};
use pixelforge_engine::{
    Cel, Editor, EngineError, MAX_CEL_PIXELS, MAX_DOCUMENT_PIXELS, Point, Rgba,
};
use std::io::{BufRead, Seek, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleMode {
    Percent(u32),
    Custom { width: u32, height: u32 },
}

impl Default for ScaleMode {
    fn default() -> Self {
        Self::Percent(100)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameRange {
    #[default]
    All,
    Range {
        from: usize,
        to: usize,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportConfig {
    pub scale: ScaleMode,
    pub background: Rgba,
    pub frame_range: FrameRange,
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

pub fn export_png(editor: &Editor, writer: impl Write) -> Result<()> {
    write_png(&editor.composite(), writer)
}

pub fn write_png(canvas: &Cel, writer: impl Write) -> Result<()> {
    let mut png = png_writer(writer, canvas.width(), canvas.height())?;
    png.write_image_data(canvas.pixels().as_flattened())?;
    png.finish()?;
    Ok(())
}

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

pub fn export_gif(editor: &Editor, writer: impl Write) -> Result<()> {
    let [width, height] = editor.canvas_size();
    let width = u16::try_from(width).context("Canvas is too wide for GIF")?;
    let height = u16::try_from(height).context("Canvas is too tall for GIF")?;
    let mut encoder = gif::Encoder::new(writer, width, height, &[])?;
    encoder.set_repeat(gif::Repeat::Infinite)?;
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
mod tests;
