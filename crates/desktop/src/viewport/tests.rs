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

fn input_frame(app: &mut PixelForgeApp, ctx: &egui::Context, events: Vec<Event>) {
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 400.))),
            events,
            ..Default::default()
        },
        |ctx| app.canvas(ctx, false),
    );
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn assigned_zoom_uses_each_button_and_keeps_the_pointer_anchor() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([32, 32]);
    app.tools = [Tool::Zoom; 2];
    app.view.fit = false;
    app.view.zoom = 10;
    app.view.pan = egui::vec2(37., -23.);
    input_frame(&mut app, &ctx, vec![]);
    input_frame(&mut app, &ctx, vec![]);
    let viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 400.));
    let pos = Pos2::new(200., 120.);
    let before = app.editor.project();
    let size = app.size;
    let transform = app.view.transform(viewport, size, 1.);
    let relative = (pos - transform.rect.min) / transform.rect.size();
    input_frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(pos),
            button(pos, PointerButton::Primary, true),
        ],
    );
    input_frame(
        &mut app,
        &ctx,
        vec![button(pos, PointerButton::Primary, false)],
    );
    assert!(app.view.zoom > 10);
    let transform = app.view.transform(viewport, size, 1.);
    let anchored = transform.rect.min + relative * transform.rect.size();
    assert!((anchored - pos).length() <= 1.);
    let zoomed = app.view.zoom;
    input_frame(
        &mut app,
        &ctx,
        vec![button(pos, PointerButton::Secondary, true)],
    );
    input_frame(
        &mut app,
        &ctx,
        vec![button(pos, PointerButton::Secondary, false)],
    );
    assert!(app.view.zoom < zoomed);
    assert_eq!(app.editor.project(), before);
    assert!(!app.editor.can_undo());
    assert!(app.gesture.is_none());
}

#[test]
fn assigned_pan_drags_from_outside_the_canvas_and_releases_outside_the_view() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools = [Tool::Pan; 2];
    app.view.fit = false;
    app.view.zoom = 10;
    input_frame(&mut app, &ctx, vec![]);
    input_frame(&mut app, &ctx, vec![]);
    let before = app.editor.project();
    for held in [PointerButton::Primary, PointerButton::Secondary] {
        let start = Pos2::new(20., 20.);
        let end = Pos2::new(650., 450.);
        let pan = app.view.pan;
        input_frame(
            &mut app,
            &ctx,
            vec![Event::PointerMoved(start), button(start, held, true)],
        );
        assert!(app.view.panning.is_some());
        input_frame(&mut app, &ctx, vec![Event::PointerMoved(end)]);
        input_frame(&mut app, &ctx, vec![button(end, held, false)]);
        assert_eq!(app.view.pan, pan + (end - start));
        assert!(app.view.panning.is_none());
    }
    assert_eq!(app.editor.project(), before);
    assert!(!app.editor.can_undo());
    assert!(app.gesture.is_none());
}

fn tiled_app(tool: Tool) -> PixelForgeApp {
    let mut app = PixelForgeApp::new([16, 16]);
    app.tools[0] = tool;
    app.view.tile = true;
    app.view.fit = false;
    app.view.zoom = 10;
    app
}

fn pointer_drag(app: &mut PixelForgeApp, ctx: &egui::Context, from: Point, to: Point) {
    input_frame(app, ctx, vec![]);
    input_frame(app, ctx, vec![]);
    let viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 400.));
    let size = app.size;
    let transform = app.view.transform(viewport, size, 1.);
    let start = transform.document_pixel_rect(from).center();
    let end = transform.document_pixel_rect(to).center();
    input_frame(
        app,
        ctx,
        vec![
            Event::PointerMoved(start),
            button(start, PointerButton::Primary, true),
        ],
    );
    input_frame(app, ctx, vec![Event::PointerMoved(end)]);
    input_frame(app, ctx, vec![button(end, PointerButton::Primary, false)]);
}

#[test]
fn tiled_shading_pointer_crosses_either_seam_without_shading_the_whole_row() {
    for (from, to) in [(15, 16), (0, -1), (31, 32)] {
        let ctx = egui::Context::default();
        let mut app = tiled_app(Tool::Shade);
        app.apply(Edit::Draw(vec![Command::Rectangle {
            from: Point::new(0, 0),
            to: Point::new(15, 15),
            color: [100, 80, 60, 128],
            filled: true,
        }]));
        let before = app.editor.project();
        pointer_drag(&mut app, &ctx, Point::new(from, 4), Point::new(to, 4));
        for y in 0..16 {
            for x in 0..16 {
                let pixel = app.editor.cel().get(Point::new(x, y)).unwrap();
                if y == 4 && (x == 0 || x == 15) {
                    assert!(pixel[0] > 100, "missing seam pixel {x}, {y}");
                    assert_eq!(pixel[3], 128);
                } else {
                    assert_eq!(pixel, [100, 80, 60, 128], "unexpected paint {x}, {y}");
                }
            }
        }
        assert!(app.editor.undo());
        assert_eq!(app.editor.project(), before);
    }
}

#[test]
fn tiled_isometric_pointer_drag_keeps_the_shape_across_the_seam() {
    let mut reference = PixelForgeApp::new([32, 16]);
    reference.tools[0] = Tool::IsometricBox;
    reference.filled = true;
    reference.begin(PointerButton::Primary, Point::new(14, 3));
    reference
        .gesture
        .as_mut()
        .unwrap()
        .update(Some(Point::new(18, 12)));
    reference.finish();
    for offset in [-16, 0, 16] {
        let ctx = egui::Context::default();
        let mut app = tiled_app(Tool::IsometricBox);
        app.filled = true;
        pointer_drag(
            &mut app,
            &ctx,
            Point::new(14 + offset, 3),
            Point::new(18 + offset, 12),
        );
        for y in 0..16 {
            for x in 0..16 {
                let expected_x = if x <= 2 { x + 16 } else { x };
                assert_eq!(
                    app.editor.cel().get(Point::new(x, y)),
                    reference.editor.cel().get(Point::new(expected_x, y)),
                    "tile offset {offset}, pixel {x}, {y}",
                );
            }
        }
        assert_eq!(app.editor.revision(), 1);
        assert!(app.editor.undo());
        assert!(!app.editor.can_undo());
    }
}

#[test]
fn escape_stops_assigned_pan_without_clearing_the_selection() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([16, 16]);
    app.tools[0] = Tool::Pan;
    app.select(Some(
        Selection::rectangle(Point::new(1, 1), Point::new(3, 3)).unwrap(),
    ));
    let selection = app.editor.selection().cloned();
    input_frame(&mut app, &ctx, vec![]);
    input_frame(&mut app, &ctx, vec![]);
    let start = Pos2::new(20., 20.);
    input_frame(
        &mut app,
        &ctx,
        vec![
            Event::PointerMoved(start),
            button(start, PointerButton::Primary, true),
        ],
    );
    assert!(app.view.panning.is_some());
    app.shortcut(egui::Key::Escape, egui::Modifiers::NONE, &ctx);
    let pan = app.view.pan;
    input_frame(
        &mut app,
        &ctx,
        vec![Event::PointerMoved(Pos2::new(80., 80.))],
    );
    assert_eq!(app.editor.selection(), selection.as_ref());
    assert_eq!(app.view.pan, pan);
    assert!(app.view.panning.is_none());
}
