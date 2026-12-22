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
