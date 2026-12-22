use super::*;

#[test]
fn timeline_clicks_shortcuts_and_history_target_the_displayed_frame() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    let click = |app: &mut PixelForgeApp, label| {
        let pos = bounds(&run(app, vec![]), label).center();
        run(
            app,
            vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
        );
        run(app, vec![pointer(pos, Primary, false)]);
    };
    run(&mut app, vec![]);
    app.begin(Primary, Point::default());
    app.finish();
    let dot = app.editor.composite();
    click(&mut app, "+ Frame");
    assert_eq!(app.editor.active_frame(), 1);
    assert_ne!(app.editor.composite(), dot);
    click(&mut app, "#01");
    assert_eq!(app.editor.composite(), dot);
    click(&mut app, "Copy");
    assert_eq!(app.editor.frame_count(), 3);
    assert_eq!(app.editor.active_frame(), 1);
    assert_eq!(app.editor.composite(), dot);
    click(&mut app, "Later");
    assert_eq!(app.editor.active_frame(), 2);
    click(&mut app, "Remove");
    assert_eq!(app.editor.frame_count(), 2);
    run(&mut app, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(app.editor.frame_count(), 3);
    assert_eq!(app.editor.active_frame(), 2);
    let revision = app.editor.revision();
    run(&mut app, vec![key(Key::Period, Modifiers::NONE)]);
    assert_eq!(app.editor.active_frame(), 0);
    run(&mut app, vec![key(Key::Comma, Modifiers::NONE)]);
    assert_eq!(app.editor.active_frame(), 2);
    click(&mut app, "Onion");
    assert!(app.timeline.onion);
    click(&mut app, "Play");
    assert!(app.timeline.playing());
    run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!app.timeline.playing());
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn typed_duration_commits_before_save_and_insertion_and_escape_cancels()
-> pixelforge_formats::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("timing.pxf");
    let mut app = PixelForgeApp::new([8, 8]);
    app.write_path(Output::Project, &path)?;
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let size = [1160., 780.];
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, size, events);
    let type_duration = |app: &mut PixelForgeApp, label, value: &str| {
        let pos = bounds(&run(app, vec![]), label).center();
        click(app, &ctx, size, pos);
        run(app, vec![]);
        run(
            app,
            vec![key(Key::A, Modifiers::COMMAND), Event::Text(value.into())],
        );
        assert!(app.timeline.editing_duration());
    };
    run(&mut app, vec![]);
    type_duration(&mut app, "100 ms", "375");
    run(&mut app, vec![key(Key::S, Modifiers::COMMAND)]);
    assert!(!app.dirty());
    let loaded = pixelforge_formats::load_pxf(std::fs::File::open(&path)?)?;
    assert_eq!(loaded.editor.frame_duration(0)?, 375);
    run(&mut app, vec![key(Key::Enter, Modifiers::NONE)]);
    type_duration(&mut app, "375 ms", "420");
    run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    run(&mut app, vec![]);
    assert_eq!(app.editor.frame_duration(0)?, 375);
    assert!(!app.dirty());
    type_duration(&mut app, "375 ms", "225");
    let insert = bounds(&run(&mut app, vec![]), "+ Frame").center();
    click(&mut app, &ctx, size, insert);
    run(&mut app, vec![]);
    assert_eq!(app.editor.frame_duration(0)?, 225);
    assert_eq!(app.editor.frame_duration(1)?, 225);
    app.history(false);
    assert_eq!(app.editor.frame_count(), 1);
    assert_eq!(app.editor.frame_duration(0)?, 225);
    app.history(false);
    assert!(!app.dirty());
    Ok(())
}

#[test]
fn tag_dialog_creates_edits_and_selects_an_inclusive_loop() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    app.apply(Edit::AddFrame);
    app.apply(Edit::AddFrame);
    app.step_frame(false);
    let size = [1160., 780.];
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, size, events);
    let press = |app: &mut PixelForgeApp, label| {
        run(app, vec![]);
        let pos = last_bounds(&run(app, vec![]), label).center();
        click(app, &ctx, size, pos);
    };
    press(&mut app, "Tags");
    press(&mut app, "Tag name");
    run(&mut app, vec![Event::Text("Walk".into())]);
    press(&mut app, "Add tag");
    let tag = &app.editor.tags()[0];
    assert_eq!((tag.name.as_str(), tag.from, tag.to), ("Walk", 1, 2));
    press(&mut app, "Edit");
    press(&mut app, "Walk");
    run(
        &mut app,
        vec![key(Key::A, Modifiers::COMMAND), Event::Text("Run".into())],
    );
    press(&mut app, "Update");
    assert_eq!(app.editor.tags()[0].name, "Run");
    press(&mut app, "2–3  Run");
    assert!(app.dialog.is_none());
    assert_eq!(app.editor.active_frame(), 1);
    app.step_frame(false);
    app.toggle_playback();
    run(&mut app, vec![]);
    assert_eq!(app.editor.active_frame(), 1);
}

#[test]
fn cel_menu_pauses_playback_and_drag_affects_only_the_chosen_frame() {
    for (size, label) in [([1160., 780.], "Cel"), ([820., 560.], "Edit")] {
        let ctx = egui::Context::default();
        panels::theme(&ctx);
        let mut app = PixelForgeApp::new([8, 8]);
        let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, size, events);
        app.begin(Primary, Point::default());
        app.finish();
        app.apply(Edit::DuplicateFrame);
        app.toggle_playback();
        run(&mut app, vec![]);
        let menu = last_bounds(&run(&mut app, vec![]), label).center();
        click(&mut app, &ctx, size, menu);
        let output = run(&mut app, vec![]);
        assert!(!app.timeline.playing());
        let active = app.editor.active_frame();
        let revision = app.editor.revision();
        let start = bounds(&output, "Active cel opacity").left_center() + vec2(70., 25.);
        let end = start - vec2(32., 0.);
        run(
            &mut app,
            vec![Event::PointerMoved(start), pointer(start, Primary, true)],
        );
        run(&mut app, vec![Event::PointerMoved(end)]);
        let preview = app.timeline.cel_opacity.expect("cel opacity drag");
        assert!((1..255).contains(&preview));
        assert_eq!(app.editor.revision(), revision);
        run(&mut app, vec![pointer(end, Primary, false)]);
        assert_eq!(app.editor.active_frame(), active);
        assert_eq!(app.layer().cel_opacity(), preview);
        assert_eq!(app.editor.revision(), revision + 1);
        app.step_frame(true);
        assert_eq!(app.layer().cel_opacity(), 255);
        assert!(app.timeline.cel_opacity.is_none());
        app.history(false);
        assert_eq!(app.layer().cel_opacity(), 255);
    }
}
