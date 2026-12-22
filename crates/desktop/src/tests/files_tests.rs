use super::*;

#[test]
fn project_files_track_save_points_preserve_sources_and_recover_from_bad_inputs()
-> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("glider.pxo");
    let native = dir.path().join("new project.PXF");
    let fixture = include_bytes!("../../../formats/tests/fixtures/glider.pxo");
    fs::write(&source, fixture)?;
    let mut app = PixelForgeApp::new([8, 8]);
    assert!(!app.dirty());
    app.open_path(&source)?;
    assert!(app.dirty());
    assert_eq!(app.name, "Glider");
    assert!(app.write_path(Output::Project, &source).is_err());
    assert!(app.write_path(Output::Gif, &source).is_err());
    app.colors.custom.push([3, 5, 7, 11]);
    app.apply(Edit::SetDuration(320));
    let expected = app.editor.project();
    app.write_path(Output::Project, &native)?;
    assert!(!app.dirty());
    app.apply(Edit::DuplicateFrame);
    assert!(app.dirty());
    app.write_path(Output::Sheet(2), &dir.path().join("sheet.png"))?;
    app.write_path(Output::Gif, &dir.path().join("loop.gif"))?;
    assert!(app.dirty());
    app.history(false);
    assert!(!app.dirty());
    app.history(true);
    app.replace(files::Replace::New([16, 16]));
    assert!(matches!(app.dialog, Some(Dialog::Confirm(_))));
    app.dialog = None;
    let invalid = dir.path().join("bad.pxf");
    fs::write(&invalid, b"invalid")?;
    assert!(app.open_path(&invalid).is_err());
    assert!(app.dirty());
    assert_eq!(app.editor.frame_count(), 3);
    app.open_path(&native)?;
    assert_eq!(app.editor.project(), expected);
    assert_eq!(app.colors.custom, [[3, 5, 7, 11]]);
    assert!(!app.dirty());
    app.step_frame(true);
    assert!(!app.dirty());
    app.colors.custom.push([9; 4]);
    assert!(app.dirty());
    assert!(app.save(false));
    assert_eq!(fs::read(source)?, fixture);
    app.open_path(&native)?;
    assert_eq!(app.colors.custom.len(), 2);
    app.replace(files::Replace::New([16, 16]));
    assert!(app.colors.custom.is_empty());
    Ok(())
}

#[test]
fn dirty_window_close_is_cancellable_and_leaves_the_editor_intact() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([16, 16]);
    app.apply(Edit::AddFrame);
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let out = ctx.run(input, |ctx| app.show(ctx));
    assert!(
        out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::CancelClose))
    );
    assert!(matches!(
        app.dialog,
        Some(Dialog::Confirm(files::Replace::CloseWindow))
    ));
    frame(
        &mut app,
        &ctx,
        [1160., 780.],
        vec![key(Key::Escape, Modifiers::NONE)],
    );
    assert!(app.dialog.is_none());
    assert!(app.dirty());
    assert_eq!(app.editor.frame_count(), 2);
}

#[test]
fn recent_projects_keep_newest_first_drop_missing_and_persist() -> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let list = dir.path().join("recent-projects");
    let mut recent = welcome::Recent::at(list.clone());
    assert!(recent.entries().is_empty());
    let mut paths = Vec::new();
    for index in 0..(welcome::MAX_RECENT + 2) {
        let path = dir.path().join(format!("p{index}.pxf"));
        fs::write(&path, b"x")?;
        paths.push(path);
    }
    for path in &paths {
        recent.record(path);
    }
    assert_eq!(recent.entries().len(), welcome::MAX_RECENT);
    assert_eq!(recent.entries()[0], paths[paths.len() - 1]);
    recent.record(&paths[3]);
    assert_eq!(recent.entries()[0], paths[3]);
    assert_eq!(
        recent.entries().iter().filter(|p| *p == &paths[3]).count(),
        1
    );
    fs::remove_file(&paths[3])?;
    let reloaded = welcome::Recent::at(list);
    assert!(!reloaded.entries().contains(&paths[3]));
    assert!(reloaded.entries().len() <= welcome::MAX_RECENT);
    Ok(())
}

#[test]
fn opening_and_saving_a_project_records_it_in_recent() -> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let fixture = include_bytes!("../../../formats/tests/fixtures/glider.pxo");
    let source = dir.path().join("glider.pxo");
    fs::write(&source, fixture)?;
    let mut app = PixelForgeApp::new([8, 8]);
    app.recent = welcome::Recent::at(dir.path().join("recent-projects"));
    app.open_path(&source)?;
    assert_eq!(app.recent.entries().first(), Some(&source));
    let saved = dir.path().join("saved.pxf");
    app.write_path(Output::Project, &saved)?;
    assert_eq!(app.recent.entries().first(), Some(&saved));
    assert_eq!(app.recent.entries().len(), 2);
    Ok(())
}

#[test]
fn start_screen_offers_new_open_and_recent_and_opens_the_picked_project()
-> pixelforge_formats::Result<()> {
    use std::fs;
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let dir = tempfile::tempdir()?;
    let fixture = include_bytes!("../../../formats/tests/fixtures/glider.pxo");
    let source = dir.path().join("glider.pxo");
    fs::write(&source, fixture)?;
    let mut app = PixelForgeApp::new([8, 8]);
    app.recent = welcome::Recent::at(dir.path().join("recent-projects"));
    app.recent.record(&source);
    app.dialog = Some(Dialog::Welcome);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in [
        "New project",
        "Open project…",
        "Recent projects",
        "glider.pxo",
    ] {
        bounds(&output, label);
    }
    let entry = bounds(&output, "glider.pxo").center();
    click(&mut app, &ctx, [1160., 780.], entry);
    assert!(app.dialog.is_none());
    assert_eq!(app.name, "Glider");
    assert_eq!(app.files.document_name(), "glider.pxo");
    Ok(())
}

#[test]
fn start_screen_new_button_opens_the_new_canvas_dialog() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    app.dialog = Some(Dialog::Welcome);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    let new = bounds(&output, "New project").center();
    click(&mut app, &ctx, [1160., 780.], new);
    assert!(matches!(app.dialog, Some(Dialog::New(_))));
}

#[test]
fn start_screen_yields_to_a_recovery_prompt_at_launch() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.dialog = Some(Dialog::Notice("Recover".into(), "draft".into()));
    app.open_welcome();
    assert!(matches!(app.dialog, Some(Dialog::Notice(..))));
    app.dialog = None;
    app.open_welcome();
    assert!(matches!(app.dialog, Some(Dialog::Welcome)));
}

#[test]
fn first_project_from_the_start_screen_replaces_the_blank_launch_canvas()
-> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let fixture = include_bytes!("../../../formats/tests/fixtures/glider.pxo");
    let source = dir.path().join("glider.pxo");
    fs::write(&source, fixture)?;
    let mut app = PixelForgeApp::new([32, 32]);
    app.recent = welcome::Recent::at(dir.path().join("recent-projects"));
    assert_eq!(app.documents.len(), 1);
    app.open_path(&source)?;
    assert_eq!(
        app.documents.len(),
        1,
        "blank launch canvas should be replaced"
    );
    assert_eq!(app.files.document_name(), "glider.pxo");
    app.open_path(&source)?;
    assert_eq!(app.documents.len(), 2);
    Ok(())
}

#[test]
fn a_drawn_on_launch_canvas_is_kept_when_opening_a_project() -> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let fixture = include_bytes!("../../../formats/tests/fixtures/glider.pxo");
    let source = dir.path().join("glider.pxo");
    fs::write(&source, fixture)?;
    let mut app = PixelForgeApp::new([32, 32]);
    app.recent = welcome::Recent::at(dir.path().join("recent-projects"));
    app.apply(Edit::AddLayer);
    assert!(app.documents[0].dirty());
    app.open_path(&source)?;
    assert_eq!(
        app.documents.len(),
        2,
        "edited launch canvas must not be dropped"
    );
    Ok(())
}
