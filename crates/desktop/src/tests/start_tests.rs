use super::*;
use crate::files::Replace;

#[test]
fn new_canvas_custom_dimensions_update_the_preview_and_clamp_to_supported_limits() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    app.dialog = Some(Dialog::New([45, 90]));
    let size = [820., 560.];
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, bounds(&output, "45 px").center());
    frame(&mut app, &ctx, size, vec![Event::Text("73".into())]);
    assert!(matches!(app.dialog, Some(Dialog::New([73, 90]))));
    frame(&mut app, &ctx, size, vec![key(Key::Enter, Modifiers::NONE)]);
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, "73 \u{00d7} 90 px");
    click(&mut app, &ctx, size, bounds(&output, "90 px").center());
    frame(&mut app, &ctx, size, vec![Event::Text("9999".into())]);
    assert!(matches!(app.dialog, Some(Dialog::New([73, 1024]))));
    frame(&mut app, &ctx, size, vec![key(Key::Enter, Modifiers::NONE)]);
    let output = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, bounds(&output, "73 px").center());
    frame(&mut app, &ctx, size, vec![Event::Text("0".into())]);
    assert!(matches!(app.dialog, Some(Dialog::New([1, 1024]))));
    frame(&mut app, &ctx, size, vec![key(Key::Enter, Modifiers::NONE)]);
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, "1 \u{00d7} 1024 px");
}

#[test]
fn new_canvas_preset_swap_and_create_use_the_previewed_dimensions() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    app.dialog = Some(Dialog::New([8, 8]));
    let size = [820., 560.];
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    click(
        &mut app,
        &ctx,
        size,
        bounds(&output, "320 \u{00d7} 180").center(),
    );
    assert!(matches!(app.dialog, Some(Dialog::New([320, 180]))));
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, "320 \u{00d7} 180 px");
    click(
        &mut app,
        &ctx,
        size,
        bounds(&output, "Swap dimensions").center(),
    );
    assert!(matches!(app.dialog, Some(Dialog::New([180, 320]))));
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, "180 \u{00d7} 320 px");
    click(&mut app, &ctx, size, bounds(&output, "Create").center());
    assert!(app.dialog.is_none());
    assert_eq!(app.size, [180, 320]);
    assert_eq!(app.editor.revision(), 0);
}

#[test]
fn new_canvas_cancel_preserves_artwork_and_create_keeps_unsaved_confirmation() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    app.apply(Edit::AddLayer);
    let revision = app.editor.revision();
    let size = [820., 560.];
    app.dialog = Some(Dialog::New([64, 32]));
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, bounds(&output, "Cancel").center());
    assert!(app.dialog.is_none());
    assert_eq!(app.size, [8, 8]);
    assert_eq!(app.editor.revision(), revision);
    app.dialog = Some(Dialog::New([64, 32]));
    let output = frame(&mut app, &ctx, size, vec![]);
    click(&mut app, &ctx, size, bounds(&output, "Create").center());
    assert!(matches!(
        app.dialog,
        Some(Dialog::Confirm(Replace::New([64, 32])))
    ));
    assert_eq!(app.size, [8, 8]);
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn start_dialog_controls_fit_the_minimum_window_in_both_themes_and_languages() {
    let dir = tempfile::tempdir().unwrap();
    let mut recent = welcome::Recent::at(dir.path().join("recent-projects"));
    for index in 0..welcome::MAX_RECENT {
        let path = dir.path().join(format!("artwork-{index}.pxf"));
        std::fs::write(&path, []).unwrap();
        recent.record(&path);
    }
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for language in [i18n::Language::English, i18n::Language::Vietnamese] {
            let ctx = egui::Context::default();
            panels::theme(&ctx);
            ctx.set_theme(theme);
            i18n::init_global(language);
            let mut app = PixelForgeApp::new([8, 8]);
            app.recent = welcome::Recent::at(dir.path().join("recent-projects"));
            for dialog in [Dialog::Welcome, Dialog::New([1, 1024])] {
                let keys: &[&str] = if matches!(dialog, Dialog::Welcome) {
                    &[
                        "welcome.start",
                        "welcome.new",
                        "welcome.open",
                        "welcome.clear",
                        "action.close",
                    ]
                } else {
                    &[
                        "dialog.new.heading",
                        "canvas.width",
                        "canvas.height",
                        "canvas.swap",
                        "action.create",
                        "action.cancel",
                    ]
                };
                app.dialog = Some(dialog);
                for _ in 0..3 {
                    frame(&mut app, &ctx, [820., 560.], vec![]);
                }
                let output = frame(&mut app, &ctx, [820., 560.], vec![]);
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(820., 560.));
                for key in keys {
                    let text = i18n::tr(key);
                    let rect = bounds(&output, text);
                    assert!(
                        screen.contains_rect(rect),
                        "{theme:?} {language:?}: {text} at {rect:?}"
                    );
                }
                assert!(matches!(app.dialog, Some(Dialog::Welcome | Dialog::New(_))));
                frame(
                    &mut app,
                    &ctx,
                    [820., 560.],
                    vec![key(Key::Escape, Modifiers::NONE)],
                );
                assert!(app.dialog.is_none());
            }
        }
    }
    i18n::init_global(i18n::Language::English);
}
