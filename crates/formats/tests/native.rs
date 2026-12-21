use pixelforge_engine::{Cel, Command, Edit, Editor, Point, Selection, Tag, Transform};
use pixelforge_formats::{Result, load_pxf, save_pxf, write_atomic};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

#[test]
fn multilayer_animation_round_trip_restores_the_editable_project() -> Result<()> {
    let mut editor = Editor::new(Cel::new(8, 4, Point::default())?);
    let p = Point::new(0, 2);
    let palette = [[1, 2, 3, 0], [99, 23, 41, 192]];
    editor.apply(&[Command::Fill {
        at: p,
        color: palette[0],
        tolerance: 0,
    }])?;
    editor.edit(&Edit::AddLayer)?;
    editor.apply(&[Command::Line {
        from: p,
        to: Point::new(6, 2),
        color: palette[1],
    }])?;
    editor.edit(&Edit::RenameLayer("翼".into()))?;
    editor.edit(&Edit::SetOpacity(120))?;
    editor.edit(&Edit::DuplicateFrame)?;
    editor.edit(&Edit::SetDuration(245))?;
    editor.edit(&Edit::SetCelOpacity(90))?;
    editor.set_selection(Some(Selection::rectangle(p, p)?))?;
    editor.edit(&Edit::Transform(Transform::Move(Point::new(-3, -3))))?;
    editor.edit(&Edit::AddTag(Tag {
        name: "Flight".into(),
        from: 0,
        to: 1,
    }))?;
    editor.select_layer(0)?;
    editor.edit(&Edit::SetVisible(false))?;
    editor.edit(&Edit::SetLocked(true))?;
    editor.select_layer(1)?;
    let mut bytes = Cursor::new(vec![]);
    save_pxf(&editor, &palette, &mut bytes)?;
    let mut loaded = load_pxf(bytes)?;
    assert_eq!(loaded.palette, palette);
    assert_eq!(loaded.editor.project(), editor.project());
    for n in 0..2 {
        assert_eq!(
            loaded.editor.composite_frame(n)?,
            editor.composite_frame(n)?
        );
    }
    assert!(!loaded.editor.can_undo());
    assert!(loaded.editor.selection().is_none());
    let hidden = Point::new(-3, -1);
    assert_eq!(loaded.editor.cel().get(hidden), Some(palette[1]));
    loaded
        .editor
        .set_selection(Some(Selection::rectangle(hidden, hidden)?))?;
    loaded
        .editor
        .edit(&Edit::Transform(Transform::Move(Point::new(3, 3))))?;
    assert_eq!(loaded.editor.cel().get(p), Some(palette[1]));
    assert!(loaded.editor.undo());
    assert_eq!(loaded.editor.project(), editor.project());
    Ok(())
}

#[test]
fn malformed_or_forward_incompatible_archive_never_opens() -> Result<()> {
    let editor = Editor::new(Cel::new(1, 1, Point::default())?);
    let mut bytes = Cursor::new(vec![]);
    save_pxf(&editor, &[], &mut bytes)?;
    let mut archive = ZipArchive::new(bytes)?;
    let mut json = String::new();
    archive.by_name("project.json")?.read_to_string(&mut json)?;
    let meta: serde_json::Value = serde_json::from_str(&json)?;
    for (field, value) in [
        ("/version", 2u32),
        ("/active_frame", 1),
        ("/width", 0),
        ("/frames/0/duration_ms", 0),
        ("/frames/0/cels/0/width", u32::MAX),
        ("/frames/0/cels/0/height", 0),
        ("/frames/0/cels/0/width", 2),
    ] {
        let mut altered = meta.clone();
        *altered.pointer_mut(field).unwrap() = value.into();
        let mut bad = ZipWriter::new(Cursor::new(vec![]));
        bad.start_file("project.json", SimpleFileOptions::default())?;
        serde_json::to_writer(&mut bad, &altered)?;
        bad.start_file("pixels.rgba", SimpleFileOptions::default())?;
        bad.write_all(&[0; 4])?;
        assert!(load_pxf(bad.finish()?).is_err(), "{field}");
    }
    assert!(load_pxf(Cursor::new(b"not an archive")).is_err());
    Ok(())
}

#[test]
fn failed_encode_preserves_existing_destination() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sprite.pxf");
    std::fs::write(&path, b"original")?;
    let result = write_atomic(&path, |writer| {
        writer.write_all(b"partial")?;
        anyhow::bail!("simulated failure")
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path)?, b"original");
    let editor = Editor::new(Cel::new(2, 2, Point::default())?);
    write_atomic(&path, |writer| save_pxf(&editor, &[], writer))?;
    assert_eq!(
        load_pxf(std::fs::File::open(&path)?)?.editor.project(),
        editor.project()
    );
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
    Ok(())
}

#[test]
fn blend_mode_survives_save_and_load() -> Result<()> {
    use pixelforge_engine::BlendMode;
    let mut editor = Editor::new(Cel::new(4, 4, Point::default())?);
    editor.edit(&Edit::AddLayer)?;
    editor.edit(&Edit::SetBlendMode(BlendMode::Multiply))?;
    editor.edit(&Edit::AddLayer)?;
    editor.edit(&Edit::SetBlendMode(BlendMode::Screen))?;
    let mut bytes = Cursor::new(vec![]);
    save_pxf(&editor, &[], &mut bytes)?;
    let loaded = load_pxf(bytes)?;
    let modes: Vec<_> = loaded
        .editor
        .layers()
        .iter()
        .map(|layer| layer.blend_mode())
        .collect();
    assert_eq!(
        modes,
        vec![BlendMode::Normal, BlendMode::Multiply, BlendMode::Screen]
    );
    assert_eq!(loaded.editor.project(), editor.project());
    Ok(())
}

#[test]
fn a_project_saved_before_blend_modes_still_opens_as_normal() -> Result<()> {
    use pixelforge_engine::BlendMode;
    let editor = Editor::new(Cel::new(2, 2, Point::default())?);
    let mut bytes = Cursor::new(vec![]);
    save_pxf(&editor, &[], &mut bytes)?;
    // Strip the blend_mode field from the manifest, as an older file would be.
    let mut archive = ZipArchive::new(bytes)?;
    let mut manifest: serde_json::Value = {
        let mut text = String::new();
        archive.by_name("project.json")?.read_to_string(&mut text)?;
        serde_json::from_str(&text)?
    };
    for layer in manifest["layers"].as_array_mut().unwrap() {
        layer.as_object_mut().unwrap().remove("blend_mode");
    }
    let mut pixels = Vec::new();
    archive.by_name("pixels.rgba")?.read_to_end(&mut pixels)?;
    let mut rebuilt = ZipWriter::new(Cursor::new(vec![]));
    rebuilt.start_file("project.json", SimpleFileOptions::default())?;
    rebuilt.write_all(serde_json::to_string(&manifest)?.as_bytes())?;
    rebuilt.start_file("pixels.rgba", SimpleFileOptions::default())?;
    rebuilt.write_all(&pixels)?;
    let loaded = load_pxf(rebuilt.finish()?)?;
    assert_eq!(loaded.editor.layers()[0].blend_mode(), BlendMode::Normal);
    Ok(())
}
