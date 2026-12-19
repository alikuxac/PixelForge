use pixelforge_engine::{Edit, Point, Selection, Transform};
use pixelforge_formats::{Import, Result, import_pxo, load_pxf, save_pxf};
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

// Original 3×2 test drawing saved by Pixelorama v1.2.4-stable (Orama-Interactive/
// Pixelorama f3cb9ab2065042ba6b31beee4204221ff9006d50) on Godot 4.7 headless
// with include_blended_images enabled. Pixelorama's own
// Frame.get_duration_in_seconds reported 100 and 250 ms (1 and 2.5 at 10 FPS).
const GLIDER: &[u8] = include_bytes!("fixtures/glider.pxo");

#[test]
fn pixelorama_reference_renders_and_timing_match() -> Result<()> {
    let Import { editor, warnings } = import_pxo(Cursor::new(GLIDER))?;
    assert!(warnings.is_empty());
    assert_eq!(editor.canvas_size(), [3, 2]);
    assert_eq!(editor.frame_count(), 2);
    assert_eq!((editor.active_frame(), editor.active_layer()), (1, 1));
    assert_eq!(editor.layers()[0].name(), "Sky");
    assert!(editor.layers()[0].locked());
    assert_eq!(editor.layers()[1].name(), "Glider");
    assert_eq!(editor.layers()[1].cel_opacity(), 102);
    assert_eq!(editor.cel().offset(), Point::new(1, 0));
    assert_eq!(editor.tags().len(), 1);
    let tag = &editor.tags()[0];
    assert_eq!((tag.name.as_str(), tag.from, tag.to), ("Fly", 0, 1));
    assert!(!editor.can_undo());

    let mut archive = ZipArchive::new(Cursor::new(GLIDER))?;
    for (i, duration) in [100, 250].into_iter().enumerate() {
        assert_eq!(editor.frame_duration(i)?, duration);
        let mut reference = Vec::new();
        archive
            .by_name(&format!("image_data/final_images/{}", i + 1))?
            .read_to_end(&mut reference)?;
        assert_eq!(
            editor.composite_frame(i)?.pixels().as_flattened(),
            reference
        );
    }
    Ok(())
}

#[test]
fn off_canvas_pixels_move_back_into_view_and_undo_exactly() -> Result<()> {
    let imported = import_pxo(Cursor::new(GLIDER))?.editor;
    let mut native = Cursor::new(Vec::new());
    save_pxf(&imported, &[], &mut native)?;
    let mut editor = load_pxf(native)?.editor;
    assert_eq!(editor.project(), imported.project());
    editor.select_frame(0)?;
    let original = editor.project();
    let left = Point::new(-1, 0);
    let red = [255, 0, 0, 255];
    assert_eq!(editor.cel().offset(), left);
    assert_eq!((editor.cel().width(), editor.cel().height()), (3, 2));
    assert_eq!(editor.cel().get(left), Some(red));
    assert_ne!(editor.composite().get(Point::default()), Some(red));
    editor.set_selection(Some(Selection::rectangle(left, Point::new(1, 1))?))?;
    editor.edit(&Edit::Transform(Transform::Move(Point::new(1, 0))))?;
    assert_eq!(editor.composite().get(Point::default()), Some(red));
    assert!(editor.undo());
    assert_eq!(editor.project(), original);
    Ok(())
}

fn basic() -> Value {
    json!({
        "pxo_version": 8, "color_mode": 5, "size_x": 1, "size_y": 1, "fps": 6.0,
        "layers": [{"type": 0, "name": "Test", "opacity": 0.5, "visible": false}],
        "frames": [{"duration": 1.0, "cels": [{"image_size": "Vector2i(1, 1)", "offset": "(0, -5)"}]}]
    })
}

#[test]
fn accepts_pixelorama_pxo_version_7() -> Result<()> {
    let mut data = basic();
    data["pxo_version"] = json!(7);
    data["layers"][0]["visible"] = json!(true);
    data["frames"][0]["cels"][0] = json!({
        "metadata": {}, "opacity": 1.0, "ui_color": "(0.0, 0.0, 0.0, 0.0)", "z_index": 0
    });
    let Import { editor, .. } = sample(data, &[1, 2, 3, 255])?;
    assert_eq!(editor.canvas_size(), [1, 1]);
    assert_eq!(editor.cel().offset(), Point::default());
    assert_eq!(editor.cel().pixels(), &[[1, 2, 3, 255]]);
    Ok(())
}
fn sample(metadata: Value, pixels: &[u8]) -> Result<Import> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    archive.start_file("data.json", SimpleFileOptions::default())?;
    serde_json::to_writer(&mut archive, &metadata)?;
    if !pixels.is_empty() {
        archive.start_file("image_data/frames/1/layer_1", SimpleFileOptions::default())?;
        archive.write_all(pixels)?;
    }
    import_pxo(archive.finish()?)
}

#[test]
fn reports_optional_omissions_and_preserves_hidden_rgba() -> Result<()> {
    let mut data = basic();
    data["layers"][0]["new_cels_linked"] = json!(true);
    data["reference_images"] = json!([{}]);
    let Import { editor, warnings } = sample(data, &[1, 2, 3, 0])?;
    assert!(warnings.iter().any(|w| w.contains("Linked cels")));
    assert!(warnings.iter().any(|w| w.contains("reference images")));
    assert_eq!(editor.frame_duration(0)?, 167);
    assert_eq!(editor.layers()[0].opacity(), 128);
    assert!(!editor.layers()[0].visible());
    assert_eq!(editor.cel().offset(), Point::new(0, -5));
    assert_eq!(editor.cel().pixels(), &[[1, 2, 3, 0]]);
    Ok(())
}

#[test]
fn identifies_unsupported_or_invalid_data_before_importing() {
    for (path, replacement, message) in [
        ("/color_mode", json!(-1), "color mode"),
        ("/pxo_version", json!(9), "version"),
        ("/layers/0/type", json!(3), "tilemap"),
        ("/layers/0/opacity", json!(2.0), "opacity"),
        ("/fps", json!(0), "frame rate"),
        ("/frames/0/duration", json!(-1), "duration"),
        ("/frames/0/cels/0/offset", json!("(-1, 2, 3)"), "offset"),
        (
            "/frames/0/cels/0/image_size",
            json!("Vector2i(999999, 999999)"),
            "dimensions",
        ),
        ("/frames/0/cels", json!([]), "one cel"),
    ] {
        let mut metadata = basic();
        *metadata.pointer_mut(path).unwrap() = replacement;
        let error = sample(metadata, &[0; 4]).unwrap_err().to_string();
        assert!(error.contains(message), "{path}: {error}");
    }
    for pixels in [&[][..], &[0; 3], &[0; 5]] {
        assert!(sample(basic(), pixels).is_err());
    }
    let mut data = basic();
    data["layers"][0]["effects"] = json!([{}]);
    assert!(
        sample(data, &[0; 4])
            .unwrap_err()
            .to_string()
            .contains("effects")
    );
}
