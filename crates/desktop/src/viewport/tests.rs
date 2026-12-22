use super::*;
use pixelforge_engine::Command;

fn animation() -> PixelForgeApp {
    let mut app = PixelForgeApp::new([3, 1]);
    for x in 0..3 {
        if x > 0 {
            app.editor.edit(&Edit::AddFrame).unwrap();
        }
        let p = Point::new(x, 0);
        app.editor
            .apply(&[Command::Line {
                from: p,
                to: p,
                color: [255; 4],
            }])
            .unwrap();
    }
    app.editor.select_frame(1).unwrap();
    app.timeline.onion = true;
    app
}

fn display(app: &mut PixelForgeApp, ctx: &egui::Context) -> Vec<Rgba> {
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.canvas(ctx, false));
    app.view.rendered.as_ref().unwrap().0.pixels().to_vec()
}

#[test]
fn adjacent_frames_are_tinted_behind_the_preview_and_never_wrap() {
    let ctx = egui::Context::default();
    let mut app = animation();
    let project = app.editor.project();
    let revision = app.editor.revision();
    let middle = display(&mut app, &ctx);
    assert!(middle[0][0] > middle[0][1] && middle[0][3] == 96);
    assert!(middle[2][1] > middle[2][0] && middle[2][3] == 96);
    assert_eq!(middle[1], [255; 4]);

    app.colors.set(0, [13, 28, 178, 128]);
    app.begin(PointerButton::Primary, Point::default());
    let preview = display(&mut app, &ctx);
    assert_eq!(preview[0], source_over(middle[0], app.colors.get(0), 255));
    assert_eq!(preview[2], middle[2]);
    app.gesture = None;
    assert_eq!(display(&mut app, &ctx), middle);
    assert_eq!(app.editor.project(), project);

    app.editor.select_frame(0).unwrap();
    let first = display(&mut app, &ctx);
    assert_eq!(first, [[255; 4], middle[2], [0; 4]]);
    app.editor.select_frame(2).unwrap();
    let last = display(&mut app, &ctx);
    assert_eq!(last, [[0; 4], middle[0], [255; 4]]);
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn playback_and_edits_refresh_cached_onion_skins() {
    let ctx = egui::Context::default();
    let mut app = animation();
    let middle = display(&mut app, &ctx);
    app.timeline.onion = false;
    assert_eq!(display(&mut app, &ctx), app.editor.composite().pixels());
    app.timeline.onion = true;
    assert_eq!(display(&mut app, &ctx), middle);
    app.toggle_playback();
    assert!(app.timeline.playing());
    assert_eq!(display(&mut app, &ctx), app.editor.composite().pixels());
    app.timeline.stop();
    app.editor.select_frame(1).unwrap();
    assert_eq!(display(&mut app, &ctx), middle);
    app.editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(display(&mut app, &ctx), [[0; 4]; 3]);
    assert!(app.editor.undo());
    assert_eq!(display(&mut app, &ctx), middle);
}
