use super::*;
use egui::{
    Event, Modifiers,
    PointerButton::{self, Primary, Secondary},
    Pos2, Rect, Shape, vec2,
};

pub(super) fn frame(
    app: &mut PixelForgeApp,
    ctx: &egui::Context,
    size: [f32; 2],
    events: Vec<Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
            events,
            ..Default::default()
        },
        |ctx| app.show(ctx),
    )
}

fn pointer(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(super) fn click(app: &mut PixelForgeApp, ctx: &egui::Context, size: [f32; 2], pos: Pos2) {
    frame(
        app,
        ctx,
        size,
        vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
    );
    frame(app, ctx, size, vec![pointer(pos, Primary, false)]);
}

pub(super) fn bounds(output: &egui::FullOutput, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"))
}

// Timeline and modal controls are painted after the desktop menu bar.
fn last_bounds(output: &egui::FullOutput, label: &str) -> Rect {
    output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"))
}

fn canvas_rect(output: &egui::FullOutput) -> Rect {
    // The central canvas is drawn after the small frame thumbnails.
    output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.calc_bounds()),
            _ => None,
        })
        .expect("canvas image")
}

#[test]
fn quick_right_click_uses_assigned_tool_and_undo_redo_restore_exact_pixels() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    run(&mut app, vec![]);
    let output = run(&mut app, vec![]);
    let point = bounds(&output, "Pencil").center();
    run(
        &mut app,
        vec![Event::PointerMoved(point), pointer(point, Secondary, true)],
    );
    run(&mut app, vec![pointer(point, Secondary, false)]);
    assert_eq!(app.tools, [Tool::Pencil, Tool::Pencil]);
    let pos = canvas_rect(&output).min + vec2(0.5, 0.5) * app.view.zoom as f32;
    run(
        &mut app,
        vec![
            Event::PointerMoved(pos),
            pointer(pos, Secondary, true),
            pointer(pos, Secondary, false),
        ],
    );
    assert_eq!(
        app.editor.cel().get(Point::default()),
        Some(app.colors.get(1))
    );
    run(&mut app, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(app.editor.cel().get(Point::default()), Some([0; 4]));
    run(&mut app, vec![key(Key::Y, Modifiers::COMMAND)]);
    assert_eq!(
        app.editor.cel().get(Point::default()),
        Some(app.colors.get(1))
    );
}

#[test]
fn small_window_keeps_toolbars_and_inspector_controls_visible() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    app.select_all();
    app.apply(Edit::Transform(Transform::Move(Point::new(-1, 0))));
    let size = [820., 560.];
    for _ in 0..3 {
        frame(&mut app, &ctx, size, vec![]);
    }
    let output = frame(&mut app, &ctx, size, vec![]);
    let canvas = canvas_rect(&output);
    assert!(canvas.width() >= 300.0, "{canvas:?}");
    let screen = Rect::from_min_size(Pos2::ZERO, size.into());
    for label in [
        "Fit",
        "Pencil",
        "Move",
        "Select cel",
        "Flip H",
        "+90°",
        "Resize",
        "Clear",
        "Opacity",
        "Rename",
        "+ Layer",
        "Merge",
        "Play",
        "+ Frame",
        "Onion",
        "Tags",
        "#01",
        "Unsaved",
    ] {
        let r = bounds(&output, label);
        assert!(
            screen.contains_rect(r) && !r.intersects(canvas),
            "{label} at {r:?} overlaps canvas {canvas:?} or screen edge"
        );
        if label != "Unsaved" {
            assert!(
                r.bottom() < screen.bottom() - 31.,
                "{label} overlaps status bar"
            );
        }
    }
}

#[test]
fn layer_rows_target_the_clicked_layer_and_undo_restores_the_stack() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([12, 12]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    run(&mut app, vec![]);
    let add = bounds(&run(&mut app, vec![]), "+ Layer").center();
    let click = |app: &mut PixelForgeApp, pos| {
        run(
            app,
            vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
        );
        run(app, vec![pointer(pos, Primary, false)]);
        run(app, vec![])
    };
    let output = click(&mut app, add);
    assert_eq!(app.editor.active_layer(), 1);
    let bottom = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "Hide" => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    click(&mut app, bottom);
    assert!(!app.editor.layers()[0].visible());
    assert!(app.editor.layers()[1].visible());
    app.history(false);
    assert!(app.editor.layers()[0].visible());
}

#[test]
fn freehand_reentry_never_connects_across_an_excursion() {
    let mut app = PixelForgeApp::new([24, 24]);
    let start = Point::new(2, 3);
    let end = Point::new(20, 21);
    app.begin(Primary, start);
    let gesture = app.gesture.as_mut().unwrap();
    gesture.update(Some(Point::new(5, 6)));
    gesture.update(None);
    gesture.update(Some(end));
    app.finish();
    assert_eq!(app.editor.cel().get(start), Some(app.colors.get(0)));
    assert_eq!(app.editor.cel().get(end), Some(app.colors.get(0)));
    assert_eq!(app.editor.cel().get(Point::new(12, 12)), Some([0; 4]));
    assert!(app.editor.undo());
    assert!(!app.editor.can_undo());
}

#[test]
fn mirrored_tie_pixels_are_exact_and_both_axes_commit_once() {
    let mut app = PixelForgeApp::new([17, 16]);
    app.mirror = [true, true];
    app.tools[1] = Tool::Line;
    app.begin(Secondary, Point::new(1, 1));
    app.gesture.as_mut().unwrap().update(Some(Point::new(5, 3)));
    let preview = app
        .editor
        .preview_edit(&app.gesture.as_ref().unwrap().edit(&app).unwrap())
        .unwrap();
    assert_eq!(app.editor.revision(), 0);
    app.finish();
    assert_eq!(app.editor.composite(), *preview.composite());
    let cel = app.editor.cel();
    for y in 0..16 {
        for x in 0..17 {
            assert_eq!(cel.get(Point::new(x, y)), cel.get(Point::new(16 - x, y)));
            assert_eq!(cel.get(Point::new(x, y)), cel.get(Point::new(x, 15 - y)));
        }
    }
    assert_eq!(
        cel.pixels()
            .iter()
            .filter(|&&p| p == app.colors.get(1))
            .count(),
        20
    );
    assert!(app.editor.undo());
    assert!(!app.editor.can_undo());
}

#[test]
fn wand_drawing_and_move_preview_share_a_mask_and_history() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools = [Tool::Rect, Tool::Wand];
    let a = Point::new(1, 1);
    app.begin(Primary, a);
    app.gesture.as_mut().unwrap().update(Some(Point::new(3, 3)));
    app.finish();
    app.begin(Secondary, a);
    assert_eq!(app.resize, [3, 3]);
    assert!(!app.editor.selection().unwrap().contains(Point::new(2, 2)));
    app.tools[0] = Tool::Move;
    app.begin(Primary, a);
    app.gesture.as_mut().unwrap().update(Some(Point::new(4, 4)));
    let view = app
        .editor
        .preview_edit(&app.gesture.as_ref().unwrap().edit(&app).unwrap())
        .unwrap();
    assert_eq!(app.editor.selection().unwrap().origin(), a);
    app.finish();
    assert_eq!(app.editor.selection(), view.selection());
    assert_eq!(app.editor.composite(), *view.composite());
    app.history(false);
    assert_eq!(app.editor.selection().unwrap().origin(), a);
    assert_eq!(app.editor.cel().get(a), Some(app.colors.get(0)));
}

#[test]
fn modal_blocks_painting_and_escape_cancels_a_pending_stroke() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    run(&mut app, vec![]);
    let pos = canvas_rect(&run(&mut app, vec![])).center();
    run(
        &mut app,
        vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
    );
    assert!(app.gesture.is_some());
    run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    run(&mut app, vec![pointer(pos, Primary, false)]);
    assert_eq!(app.editor.revision(), 0);
    app.dialog = Some(Dialog::New([8, 8]));
    run(
        &mut app,
        vec![pointer(pos, Primary, true), pointer(pos, Primary, false)],
    );
    assert_eq!(app.editor.revision(), 0);
}

#[test]
fn shortcuts_dialog_blocks_painting_and_editor_shortcuts_until_dismissed() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [820., 560.], events);
    run(&mut app, vec![]);
    let pos = canvas_rect(&run(&mut app, vec![])).center();
    run(
        &mut app,
        vec![key(Key::F1, Modifiers::NONE), key(Key::F, Modifiers::NONE)],
    );
    assert!(matches!(app.dialog, Some(Dialog::Shortcuts)));
    run(
        &mut app,
        vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
    );
    assert!(app.gesture.is_none());
    let output = run(
        &mut app,
        vec![pointer(pos, Primary, false), key(Key::F4, Modifiers::NONE)],
    );
    assert!(bounds(&output, "Close").bottom() <= 560.);
    assert!(!app.hide_panels);
    assert_eq!(app.editor.revision(), 0);
    run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(app.dialog.is_none());
}

#[test]
fn f4_hides_and_restores_docks_without_changing_the_document() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    run(&mut app, vec![]);
    let mut release = key(Key::F4, Modifiers::NONE);
    if let Event::Key { pressed, .. } = &mut release {
        *pressed = false;
    }
    run(&mut app, vec![key(Key::F4, Modifiers::NONE)]);
    let hidden = run(&mut app, vec![release]);
    assert!(app.hide_panels);
    assert!(!hidden.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if matches!(t.galley.text(), "Pencil" | "COLORS" | "Play"))));
    run(&mut app, vec![key(Key::F4, Modifiers::NONE)]);
    let visible = run(&mut app, vec![]);
    assert!(!app.hide_panels);
    for label in ["Pencil", "COLORS", "Play"] {
        bounds(&visible, label);
    }
    assert!(!app.dirty());
}

#[test]
fn view_panel_toggles_hide_each_dock_independently() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp| frame(app, &ctx, [1160., 780.], vec![]);

    app.show_tools = false;
    let output = run(&mut app);
    assert!(
        !output.shapes.iter().any(
            |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "Pencil")
        )
    );
    bounds(&output, "COLORS");
    bounds(&output, "LAYERS");
    bounds(&output, "Play");

    app.show_tools = true;
    app.show_colors = false;
    let output = run(&mut app);
    assert!(
        !output.shapes.iter().any(
            |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "COLORS")
        )
    );
    bounds(&output, "LAYERS");

    app.show_colors = true;
    app.show_layers = false;
    let output = run(&mut app);
    bounds(&output, "COLORS");
    assert!(
        !output.shapes.iter().any(
            |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "LAYERS")
        )
    );

    app.show_layers = true;
    app.show_frames = false;
    let output = run(&mut app);
    bounds(&output, "LAYERS");
    assert!(
        !output
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == "Play"))
    );

    app.show_frames = true;
    let output = run(&mut app);
    for label in ["Pencil", "COLORS", "LAYERS", "Play"] {
        bounds(&output, label);
    }
    assert!(!app.dirty());
}

#[test]
fn shortcuts_preserve_each_keypress_modifiers_and_order() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    // Ctrl and Shift have both been released by the end of this frame.
    frame(
        &mut app,
        &ctx,
        [1160., 780.],
        vec![
            key(Key::W, Modifiers::SHIFT),
            key(Key::E, Modifiers::NONE),
            key(Key::N, Modifiers::COMMAND | Modifiers::SHIFT),
            key(Key::Z, Modifiers::COMMAND),
        ],
    );
    assert_eq!(app.tools, [Tool::Eraser, Tool::Wand]);
    assert_eq!(app.editor.layers().len(), 1);
    assert!(app.editor.can_redo());
    assert!(app.dialog.is_none());
}

#[test]
fn dismissing_palette_popup_with_a_quick_canvas_click_does_not_paint() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    run(&mut app, vec![]);
    let output = run(&mut app, vec![]);
    let picker = bounds(&output, "Studio").center();
    run(
        &mut app,
        vec![Event::PointerMoved(picker), pointer(picker, Primary, true)],
    );
    run(&mut app, vec![pointer(picker, Primary, false)]);
    run(&mut app, vec![]);
    assert!(egui::Popup::is_any_open(&ctx));
    let pos = canvas_rect(&output).left_center() + vec2(10., 0.);
    let click = vec![
        Event::PointerMoved(pos),
        pointer(pos, Primary, true),
        pointer(pos, Primary, false),
    ];
    run(&mut app, click.clone());
    assert!(!egui::Popup::is_any_open(&ctx));
    assert_eq!(app.editor.revision(), 0);
    run(&mut app, click);
    assert_eq!(app.editor.revision(), 1);
}

#[test]
fn select_cel_recovers_off_canvas_pixels_after_deselecting() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    let edge = Point::new(0, 4);
    app.begin(Primary, edge);
    app.finish();
    app.select(Some(Selection::rectangle(edge, edge).unwrap()));
    run(&mut app, vec![key(Key::ArrowLeft, Modifiers::NONE)]);
    run(&mut app, vec![key(Key::D, Modifiers::COMMAND)]);
    assert!(app.editor.selection().is_none());
    assert_eq!(app.editor.cel().get(edge), Some([0; 4]));
    let pos = bounds(&run(&mut app, vec![]), "Select cel").center();
    run(
        &mut app,
        vec![Event::PointerMoved(pos), pointer(pos, Primary, true)],
    );
    run(&mut app, vec![pointer(pos, Primary, false)]);
    assert!(app.editor.selection().unwrap().contains(Point::new(-1, 4)));
    run(&mut app, vec![key(Key::ArrowRight, Modifiers::NONE)]);
    assert_eq!(app.editor.cel().get(edge), Some(app.colors.get(0)));
}

#[test]
fn wheel_zoom_preserves_the_hovered_pixel_and_pan_never_draws() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    run(&mut app, vec![]);
    let initial = canvas_rect(&run(&mut app, vec![]));
    let pos = initial.min + vec2(6.5, 12.5) * app.view.zoom as f32;
    let zoomed = canvas_rect(&run(
        &mut app,
        vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., 80.),
                modifiers: Modifiers::NONE,
            },
        ],
    ));
    assert_eq!(app.view.hover, Some(Point::new(6, 12)));
    assert!(zoomed.width() > initial.width());
    let shift = vec2(32., -27.);
    let panned = run(
        &mut app,
        vec![
            pointer(pos, PointerButton::Middle, true),
            Event::PointerMoved(pos + shift),
            pointer(pos + shift, PointerButton::Middle, false),
        ],
    );
    assert_eq!(canvas_rect(&panned), zoomed.translate(shift));
    assert_eq!(app.view.hover, Some(Point::new(6, 12)));
    let fitted = run(&mut app, vec![key(Key::Home, Modifiers::NONE)]);
    assert_eq!(canvas_rect(&fitted), initial);
    assert_eq!(app.editor.revision(), 0);
}

#[test]
fn opacity_drag_previews_until_release_and_undo_restores_the_source() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let run = |app: &mut PixelForgeApp, events| frame(app, &ctx, [1160., 780.], events);
    let p = Point::new(1, 1);
    app.begin(Primary, p);
    app.finish();
    let original = app.editor.composite();
    run(&mut app, vec![]);
    let output = run(&mut app, vec![]);
    let start = bounds(&output, "Opacity").right_center() + vec2(70., 0.);
    let end = start - vec2(32., 0.);
    run(
        &mut app,
        vec![Event::PointerMoved(start), pointer(start, Primary, true)],
    );
    run(&mut app, vec![Event::PointerMoved(end)]);
    let preview = app.opacity.expect("slider drag");
    assert!((1..255).contains(&preview));
    assert_eq!(app.layer().opacity(), 255);
    assert_eq!(app.editor.revision(), 1);
    run(&mut app, vec![pointer(end, Primary, false)]);
    assert_eq!(app.layer().opacity(), preview);
    assert_eq!(app.editor.revision(), 2);
    assert_eq!(app.editor.cel(), &original);
    assert_eq!(app.editor.composite().get(p).unwrap()[3], preview);
    app.history(false);
    assert_eq!(app.editor.composite(), original);
}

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
fn project_files_track_save_points_preserve_sources_and_recover_from_bad_inputs()
-> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("glider.pxo");
    let native = dir.path().join("new project.PXF");
    let fixture = include_bytes!("../../formats/tests/fixtures/glider.pxo");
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
    // Blank frames inherit the duration in effect at insertion.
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
