use super::*;
use egui::{
    Event, Modifiers,
    PointerButton::{self, Primary, Secondary},
    Pos2, Rect, Shape, vec2,
};
use pixelforge_engine::BlendMode;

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

#[test]
fn crop_tool_drag_then_enter_applies_and_escape_cancels() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools[0] = Tool::Crop;
    app.begin(Primary, Point::new(2, 2));
    app.gesture.as_mut().unwrap().update(Some(Point::new(5, 4)));
    assert_eq!(
        app.gesture.as_ref().unwrap().crop_region(),
        Some(CropRegion {
            origin: Point::new(2, 2),
            width: 4,
            height: 3
        })
    );
    app.finish();
    assert_eq!(app.crop.unwrap().width, 4);
    assert_eq!(app.editor.canvas_size(), [8, 8]);
    assert_eq!(app.editor.revision(), 0);

    // Escape cancels without touching the document.
    let ctx = egui::Context::default();
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert!(app.crop.is_none());
    assert_eq!(app.editor.canvas_size(), [8, 8]);
    assert_eq!(app.editor.revision(), 0);

    // Enter applies the pending region once and refits the view.
    app.begin(Primary, Point::new(2, 2));
    app.gesture.as_mut().unwrap().update(Some(Point::new(5, 4)));
    app.finish();
    app.shortcut(Key::Enter, Modifiers::NONE, &ctx);
    assert_eq!(app.editor.canvas_size(), [4, 3]);
    assert_eq!(app.size, [4, 3]);
    assert!(app.crop.is_none());
    assert!(app.view.fit);
    assert_eq!(app.editor.revision(), 1);

    // Undo restores the canvas and the status bar size.
    app.history(false);
    assert_eq!(app.editor.canvas_size(), [8, 8]);
    assert_eq!(app.size, [8, 8]);
}

#[test]
fn crop_applies_across_locked_and_hidden_layers() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.apply(Edit::SetLocked(true));
    app.apply(Edit::SetVisible(false));
    app.tools[0] = Tool::Crop;
    app.begin(Primary, Point::new(1, 1));
    app.gesture.as_mut().unwrap().update(Some(Point::new(3, 3)));
    app.finish();
    assert!(app.crop.is_some());
    app.apply_crop();
    assert_eq!(app.editor.canvas_size(), [3, 3]);
    assert_eq!(app.editor.revision(), 3);
}

#[test]
fn copy_cut_paste_shortcuts_move_selected_pixels_and_undo_as_one_step() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools[0] = Tool::Pencil;
    app.colors.set(0, [255, 0, 0, 255]);
    app.begin(Primary, Point::new(1, 1));
    app.finish();
    app.select(Some(
        Selection::rectangle(Point::new(1, 1), Point::new(1, 1)).unwrap(),
    ));
    let revision = app.editor.revision();

    // Ctrl+C copies without touching the document.
    app.shortcut(Key::C, Modifiers::COMMAND, &ctx);
    assert!(app.clipboard.is_some());
    assert_eq!(app.editor.revision(), revision);

    // Ctrl+X clears the pixel but keeps the selection for the paste.
    app.shortcut(Key::X, Modifiers::COMMAND, &ctx);
    assert_eq!(app.editor.cel().get(Point::new(1, 1)), Some([0; 4]));
    assert!(app.editor.selection().is_some());
    assert_eq!(app.editor.revision(), revision + 1);

    // Ctrl+V puts it back in place and selects what it wrote.
    app.shortcut(Key::V, Modifiers::COMMAND, &ctx);
    assert_eq!(
        app.editor.cel().get(Point::new(1, 1)),
        Some([255, 0, 0, 255])
    );
    assert_eq!(app.editor.revision(), revision + 2);
    assert_eq!(app.editor.selection().unwrap().bounds().0, Point::new(1, 1));

    // Undo removes the paste, then restores the cut pixel.
    app.history(false);
    assert_eq!(app.editor.cel().get(Point::new(1, 1)), Some([0; 4]));
    app.history(false);
    assert_eq!(
        app.editor.cel().get(Point::new(1, 1)),
        Some([255, 0, 0, 255])
    );
}

#[test]
fn paste_without_a_selection_or_clipboard_reports_status_and_changes_nothing() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    let revision = app.editor.revision();
    app.shortcut(Key::C, Modifiers::COMMAND, &ctx);
    assert!(app.clipboard.is_none());
    assert_eq!(app.status, "Select pixels to copy");
    app.shortcut(Key::V, Modifiers::COMMAND, &ctx);
    assert_eq!(app.status, "Clipboard is empty");
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn paste_pulls_an_out_of_bounds_clipboard_back_onto_the_canvas() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.colors.set(0, [0, 255, 0, 255]);
    app.begin(Primary, Point::new(6, 6));
    app.finish();
    app.select(Some(
        Selection::rectangle(Point::new(6, 6), Point::new(6, 6)).unwrap(),
    ));
    app.shortcut(Key::C, Modifiers::COMMAND, &ctx);

    // Shrink the canvas so the copied origin lies outside it.
    app.apply(Edit::Crop {
        origin: Point::new(0, 0),
        width: 4,
        height: 4,
    });
    app.shortcut(Key::V, Modifiers::COMMAND, &ctx);
    assert_eq!(
        app.editor.cel().get(Point::new(3, 3)),
        Some([0, 255, 0, 255])
    );
    assert_eq!(app.editor.selection().unwrap().bounds().0, Point::new(3, 3));
}

#[test]
fn ellipse_select_and_lasso_tools_set_masks_from_a_drag() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools[0] = Tool::EllipseSelect;
    app.begin(Primary, Point::new(1, 1));
    app.gesture.as_mut().unwrap().update(Some(Point::new(5, 5)));
    let preview = app.gesture.as_ref().unwrap().marquee().unwrap();
    assert_eq!(preview.bounds(), (Point::new(1, 1), Point::new(5, 5)));
    assert!(!preview.contains(Point::new(1, 1)));
    assert!(preview.contains(Point::new(3, 3)));
    app.finish();
    assert_eq!(
        app.editor.selection().unwrap().bounds(),
        (Point::new(1, 1), Point::new(5, 5))
    );
    assert_eq!(app.status, "Selection active");

    // Lasso: a three-point loop selects a triangle.
    app.tools[0] = Tool::Lasso;
    app.begin(Primary, Point::new(0, 0));
    {
        let gesture = app.gesture.as_mut().unwrap();
        gesture.update(Some(Point::new(4, 0)));
        gesture.update(Some(Point::new(0, 4)));
    }
    app.finish();
    let mask = app.editor.selection().unwrap();
    assert_eq!(mask.bounds(), (Point::new(0, 0), Point::new(4, 4)));
    assert!(mask.contains(Point::new(1, 1)));
    assert!(!mask.contains(Point::new(4, 4)));
}

#[test]
fn lasso_click_without_area_keeps_the_previous_selection() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.select(Some(
        Selection::rectangle(Point::new(2, 2), Point::new(3, 3)).unwrap(),
    ));
    app.tools[0] = Tool::Lasso;
    app.begin(Primary, Point::new(0, 0));
    app.finish();
    assert_eq!(app.status, "Drag a larger area to select");
    assert_eq!(
        app.editor.selection().unwrap().bounds(),
        (Point::new(2, 2), Point::new(3, 3))
    );
}

#[test]
fn ellipse_and_lasso_are_reachable_by_their_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.shortcut(Key::Q, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::EllipseSelect);
    app.shortcut(Key::S, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::Lasso);
    // Shift assigns the right button instead.
    app.shortcut(Key::Q, Modifiers::SHIFT, &ctx);
    assert_eq!(app.tools[1], Tool::EllipseSelect);
}

#[test]
fn adjust_color_dialog_applies_every_section_as_one_undo_step() {
    let mut app = PixelForgeApp::new([4, 4]);
    app.colors.set(0, [100, 100, 100, 255]);
    app.begin(Primary, Point::new(0, 0));
    app.finish();
    let revision = app.editor.revision();
    app.apply_color_adjust(files::ColorAdjust {
        brightness: 50,
        red: 100,
        blue: -100,
        ..Default::default()
    });
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(
        app.editor.cel().get(Point::new(0, 0)),
        Some([255, 228, 0, 255])
    );
    // One undo reverts both the brightness and the balance change.
    app.history(false);
    assert_eq!(
        app.editor.cel().get(Point::new(0, 0)),
        Some([100, 100, 100, 255])
    );
}

#[test]
fn adjust_color_dialog_with_defaults_reports_no_changes() {
    let mut app = PixelForgeApp::new([4, 4]);
    let revision = app.editor.revision();
    app.apply_color_adjust(files::ColorAdjust::default());
    assert_eq!(app.status, "No changes");
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn adjust_color_dialog_shows_every_section_and_applies_on_click() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    // Dialog labels go through tr(), which falls back to the key until the
    // global translator is set.
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    app.colors.set(0, [100, 100, 100, 255]);
    app.begin(Primary, Point::new(0, 0));
    app.finish();
    app.dialog = Some(Dialog::AdjustColor(files::ColorAdjust {
        brightness: 50,
        ..Default::default()
    }));
    // The modal lays out on the frame after it opens.
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in [
        "Hue / Saturation",
        "Brightness / Contrast",
        "Color Balance",
        "Brightness",
        "Contrast",
        "Red",
        "Green",
        "Blue",
        "Apply",
    ] {
        bounds(&output, label);
    }
    let apply = bounds(&output, "Apply").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(
        app.editor.cel().get(Point::new(0, 0)),
        Some([228, 228, 228, 255])
    );
}

#[test]
fn tile_mode_wraps_pointer_input_and_draws_across_edges() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.view.tile = true;
    app.tools[0] = Tool::Pencil;
    app.colors.set(0, [255, 0, 0, 255]);
    // Drag from x=6 to x=10: the last two samples wrap to x=0 and x=1.
    app.begin(Primary, Point::new(6, 2));
    {
        let gesture = app.gesture.as_mut().unwrap();
        gesture.update(Some(Point::new(7, 2)));
        gesture.update(Some(Point::new(8, 2)));
    }
    app.finish();
    // Tiled gesture produces a DrawTiled edit, so x=0 is painted via wrap.
    assert_eq!(
        app.editor.cel().get(Point::new(6, 2)),
        Some([255, 0, 0, 255])
    );
    assert_eq!(
        app.editor.cel().get(Point::new(0, 2)),
        Some([255, 0, 0, 255])
    );
}

#[test]
fn tile_mode_toggles_with_t_and_does_not_touch_the_document() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    let revision = app.editor.revision();
    assert!(!app.view.tile);
    app.shortcut(Key::T, Modifiers::NONE, &ctx);
    assert!(app.view.tile);
    app.shortcut(Key::T, Modifiers::NONE, &ctx);
    assert!(!app.view.tile);
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn reference_image_is_display_only_and_never_dirties_the_document() {
    let mut app = PixelForgeApp::new([8, 8]);
    let revision = app.editor.revision();
    let save_point = app.save_point();
    app.view.reference = Some(viewport::Reference {
        cel: Cel::new(4, 4, Point::default()).unwrap(),
        name: "ref.png".into(),
        opacity: 0.5,
        visible: true,
        texture: None,
    });
    assert!(!app.dirty());
    assert_eq!(app.editor.revision(), revision);
    assert_eq!(app.save_point(), save_point);
    app.view.reference = None;
    assert!(!app.dirty());
}

fn blend_button_rect(output: &egui::FullOutput) -> Rect {
    let labels = [
        "Normal",
        "blend.normal",
        "Multiply",
        "blend.multiply",
        "Screen",
        "blend.screen",
    ];
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if labels.contains(&t.galley.text()) => Some(t.visual_bounding_rect()),
            _ => None,
        })
        .expect("blend mode button")
}

#[test]
fn blend_mode_button_is_fully_visible_at_every_window_size() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([32, 32]);
    for size in [[1160., 780.], [900., 620.], [820., 560.], [1920., 1080.]] {
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let output = frame(&mut app, &ctx, size, vec![]);
        let screen = Rect::from_min_size(Pos2::ZERO, size.into());
        let blend = blend_button_rect(&output);
        assert!(
            screen.contains_rect(blend),
            "blend button at {blend:?} is clipped by the window at {size:?}"
        );
        // The inspector is the rightmost 252 px; the button must sit inside it.
        assert!(
            blend.left() >= size[0] - 252.0 && blend.right() <= size[0],
            "blend button at {blend:?} leaves the inspector at {size:?}"
        );
    }
}

#[test]
fn blend_mode_button_click_cycles_the_active_layer() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([16, 16]);
    for _ in 0..3 {
        frame(&mut app, &ctx, [1160., 780.], vec![]);
    }
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    let blend = blend_button_rect(&output).center();
    assert_eq!(app.editor.layers()[0].blend_mode(), BlendMode::Normal);
    click(&mut app, &ctx, [1160., 780.], blend);
    assert_eq!(app.editor.layers()[0].blend_mode(), BlendMode::Multiply);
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
    // Re-recording an older entry moves it to the front without duplicating.
    recent.record(&paths[3]);
    assert_eq!(recent.entries()[0], paths[3]);
    assert_eq!(
        recent.entries().iter().filter(|p| *p == &paths[3]).count(),
        1
    );
    // A deleted file is forgotten on the next load.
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
    let fixture = include_bytes!("../../formats/tests/fixtures/glider.pxo");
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
    let fixture = include_bytes!("../../formats/tests/fixtures/glider.pxo");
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
    let fixture = include_bytes!("../../formats/tests/fixtures/glider.pxo");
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
    // A second project opens as a new tab, as before.
    app.open_path(&source)?;
    assert_eq!(app.documents.len(), 2);
    Ok(())
}

#[test]
fn a_drawn_on_launch_canvas_is_kept_when_opening_a_project() -> pixelforge_formats::Result<()> {
    use std::fs;
    let dir = tempfile::tempdir()?;
    let fixture = include_bytes!("../../formats/tests/fixtures/glider.pxo");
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

#[test]
fn every_language_has_a_name_code_and_translates_the_menu() {
    let keys = [
        "menu.file",
        "menu.edit",
        "menu.view",
        "menu.help",
        "menu.language",
        "menu.save",
        "menu.cut",
        "menu.copy",
        "menu.paste",
        "view.layers",
        "tool.pencil",
        "blend.multiply",
        "welcome.new",
        "action.cancel",
    ];
    for language in i18n::Language::ALL {
        assert!(!language.name().is_empty());
        let translator = i18n::Translator::new(language);
        for key in keys {
            let text = translator.t(key);
            assert!(!text.is_empty(), "{language:?} {key}");
            assert_ne!(text, key, "{language:?} left {key} untranslated");
        }
    }
    // English and Vietnamese must differ on a shared key.
    assert_ne!(
        i18n::Translator::new(i18n::Language::English).t("menu.file"),
        i18n::Translator::new(i18n::Language::Vietnamese).t("menu.file")
    );
}

#[test]
fn language_menu_switches_the_ui_and_restores_english() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    let language = bounds(&output, "Language").center();
    click(&mut app, &ctx, [1160., 780.], language);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    let vietnamese = bounds(&output, "Tiếng Việt").center();
    click(&mut app, &ctx, [1160., 780.], vietnamese);
    assert_eq!(i18n::language(), i18n::Language::Vietnamese);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    // The File menu label is now translated.
    bounds(&output, "Tệp");
    i18n::init_global(i18n::Language::English);
}

#[test]
fn language_menu_is_reachable_in_the_menu_bar_at_every_window_size() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    for size in [[1160., 780.], [820., 560.]] {
        for _ in 0..3 {
            frame(&mut app, &ctx, size, vec![]);
        }
        let output = frame(&mut app, &ctx, size, vec![]);
        let screen = Rect::from_min_size(Pos2::ZERO, size.into());
        let language = bounds(&output, "Language");
        assert!(
            screen.contains_rect(language),
            "Language menu at {language:?} is clipped at {size:?}"
        );
    }
}

#[test]
fn cjk_font_loads_and_renders_chinese_text() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::SimplifiedChinese);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let galley = ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            "文件 编辑 视图".to_owned(),
            egui::FontId::proportional(14.0),
            egui::Color32::WHITE,
        )
    });
    assert!(
        galley.size().x > 20.0,
        "no glyphs laid out: {:?}",
        galley.size()
    );
    assert!(
        !galley
            .rows
            .iter()
            .flat_map(|r| r.glyphs.iter())
            .any(|g| g.chr == '\u{FFFD}'),
        "replacement glyphs present"
    );
}

#[test]
fn vietnamese_text_has_every_glyph() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::Vietnamese);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    // The whole Vietnamese alphabet, upper and lower case, including the
    // stacked-diacritic forms the bundled Ubuntu-Light and Hack fonts lack.
    let sample = "aăâbcdđeêghiklmnoôơpqrstuưvxy\
                  AĂÂBCDĐEÊGHIKLMNOÔƠPQRSTUƯVXY\
                  áàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ\
                  ÁÀẢÃẠẮẰẲẴẶẤẦẨẪẬÉÈẺẼẸẾỀỂỄỆÍÌỈĨỊÓÒỎÕỌỐỒỔỖỘỚỜỞỠỢÚÙỦŨỤỨỪỬỮỰÝỲỶỸỴ";
    let proportional = egui::FontId::proportional(14.0);
    let monospace = egui::FontId::monospace(12.0);
    let missing: Vec<char> = ctx.fonts_mut(|f| {
        sample
            .chars()
            .filter(|c| !f.has_glyph(&proportional, *c) || !f.has_glyph(&monospace, *c))
            .collect()
    });
    assert!(missing.is_empty(), "missing glyphs: {missing:?}");
}

#[test]
fn vietnamese_uses_one_system_face_as_primary() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    fonts::apply(&ctx, i18n::Language::Vietnamese);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let families = ctx.fonts_mut(|f| f.definitions().families.clone());
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let list = families
            .get(&family)
            .unwrap_or_else(|| panic!("missing family {family:?}"));
        assert!(
            list.first()
                .is_some_and(|name| name.starts_with("vietnamese")),
            "{family:?} does not start with the Vietnamese face: {list:?}"
        );
    }
}

#[test]
fn every_language_name_renders_before_any_cjk_language_is_selected() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    // English is the default: no CJK language has been picked yet.
    fonts::apply(&ctx, i18n::Language::English);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let proportional = egui::FontId::proportional(14.0);
    let monospace = egui::FontId::monospace(12.0);
    for language in i18n::Language::ALL {
        let name = language.name();
        let missing: Vec<char> = ctx.fonts_mut(|f| {
            name.chars()
                .filter(|c| !f.has_glyph(&proportional, *c) || !f.has_glyph(&monospace, *c))
                .collect()
        });
        assert!(
            missing.is_empty(),
            "{language:?} name {name:?} has missing glyphs: {missing:?}"
        );
    }
}

#[test]
fn default_language_is_english_and_switching_does_not_persist() {
    // A fresh thread starts in English; the UI thread is the only one that
    // matters, so this is the same default the app launches with.
    assert_eq!(i18n::Language::default(), i18n::Language::English);
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    assert_eq!(i18n::language(), i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    let language = bounds(&output, "Language").center();
    click(&mut app, &ctx, [1160., 780.], language);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    let vietnamese = bounds(&output, "Tiếng Việt").center();
    click(&mut app, &ctx, [1160., 780.], vietnamese);
    assert_eq!(i18n::language(), i18n::Language::Vietnamese);
    // The choice lasts for this session only: nothing is written to the
    // per-user data folder, so the next launch starts in English again.
    let preference = crate::recovery::directory()
        .expect("app data folder")
        .parent()
        .expect("parent")
        .join("language");
    let on_disk = std::fs::read_to_string(&preference).ok();
    assert!(
        on_disk.as_deref() != Some("vi"),
        "switching must not write the choice to {}",
        preference.display()
    );
    i18n::init_global(i18n::Language::English);
}

#[test]
fn brush_size_widens_a_pencil_stroke_and_undoes_once() {
    let mut app = PixelForgeApp::new([12, 12]);
    app.brush_size = 3;
    app.begin(Primary, Point::new(2, 5));
    app.gesture.as_mut().unwrap().update(Some(Point::new(6, 5)));
    app.finish();
    let color = app.colors.get(0);
    for x in 2..=6 {
        for y in 4..=6 {
            assert_eq!(
                app.editor.cel().get(Point::new(x, y)),
                Some(color),
                "{x},{y}"
            );
        }
    }
    assert_eq!(app.editor.cel().get(Point::new(2, 3)), Some([0; 4]));
    assert!(app.editor.undo());
    assert_eq!(app.editor.cel().get(Point::new(2, 5)), Some([0; 4]));
}

#[test]
fn brush_size_one_keeps_single_pixel_strokes() {
    let mut app = PixelForgeApp::new([12, 12]);
    assert_eq!(app.brush_size, 1);
    app.begin(Primary, Point::new(2, 5));
    app.gesture.as_mut().unwrap().update(Some(Point::new(6, 5)));
    app.finish();
    let color = app.colors.get(0);
    assert_eq!(app.editor.cel().get(Point::new(4, 5)), Some(color));
    assert_eq!(app.editor.cel().get(Point::new(4, 4)), Some([0; 4]));
}

#[test]
fn bucket_tolerance_fills_nearby_colors() {
    let mut app = PixelForgeApp::new([4, 1]);
    let base = [100, 100, 100, 255];
    let near = [108, 100, 100, 255];
    app.apply(Edit::Draw(vec![
        pixelforge_engine::Command::Line {
            from: Point::new(0, 0),
            to: Point::new(0, 0),
            color: base,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(1, 0),
            to: Point::new(1, 0),
            color: near,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(2, 0),
            to: Point::new(2, 0),
            color: base,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(3, 0),
            to: Point::new(3, 0),
            color: base,
        },
    ]));
    app.tools[0] = Tool::Fill;
    app.tolerance = 10;
    app.colors.set(0, [255, 0, 0, 255]);
    app.begin(Primary, Point::new(0, 0));
    assert_eq!(
        app.editor.cel().get(Point::new(1, 0)),
        Some([255, 0, 0, 255])
    );
    assert_eq!(
        app.editor.cel().get(Point::new(3, 0)),
        Some([255, 0, 0, 255])
    );
}

#[test]
fn wand_tolerance_selects_nearby_colors() {
    let mut app = PixelForgeApp::new([4, 1]);
    app.apply(Edit::Draw(vec![
        pixelforge_engine::Command::Line {
            from: Point::new(0, 0),
            to: Point::new(0, 0),
            color: [100, 100, 100, 255],
        },
        pixelforge_engine::Command::Line {
            from: Point::new(1, 0),
            to: Point::new(1, 0),
            color: [108, 100, 100, 255],
        },
        pixelforge_engine::Command::Line {
            from: Point::new(2, 0),
            to: Point::new(2, 0),
            color: [140, 100, 100, 255],
        },
    ]));
    app.tools[0] = Tool::Wand;
    app.tolerance = 10;
    app.begin(Primary, Point::new(0, 0));
    let mask = app.editor.selection().unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(1, 0)));
    assert!(!mask.contains(Point::new(2, 0)));
}

#[test]
fn outline_dialog_applies_the_chosen_color_on_click() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([6, 6]);
    app.apply(Edit::Draw(vec![pixelforge_engine::Command::Line {
        from: Point::new(2, 2),
        to: Point::new(2, 2),
        color: [255, 0, 0, 255],
    }]));
    app.dialog = Some(Dialog::Outline([0.0, 0.0, 1.0, 1.0]));
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in ["Outline selection", "Outline color", "Outline"] {
        bounds(&output, label);
    }
    let apply = bounds(&output, "Outline").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(
        app.editor.cel().get(Point::new(1, 2)),
        Some([0, 0, 255, 255])
    );
    assert_eq!(
        app.editor.cel().get(Point::new(2, 2)),
        Some([255, 0, 0, 255])
    );
}

#[test]
fn replace_color_dialog_applies_on_click() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([6, 6]);
    app.apply(Edit::Draw(vec![pixelforge_engine::Command::Line {
        from: Point::new(2, 2),
        to: Point::new(2, 2),
        color: [255, 0, 0, 255],
    }]));
    app.dialog = Some(Dialog::ReplaceColor {
        from: [1.0, 0.0, 0.0, 1.0],
        to: [0.0, 1.0, 0.0, 1.0],
    });
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in [
        "Replace color",
        "Replace this color",
        "With this color",
        "Replace",
    ] {
        bounds(&output, label);
    }
    let apply = bounds(&output, "Replace").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(
        app.editor.cel().get(Point::new(2, 2)),
        Some([0, 255, 0, 255])
    );
}

#[test]
fn gradient_tool_drags_a_ramp_between_the_two_colors() {
    let mut app = PixelForgeApp::new([5, 1]);
    app.tools[0] = Tool::Gradient;
    app.colors.set(0, [255, 0, 0, 255]);
    app.colors.set(1, [0, 0, 255, 255]);
    app.begin(Primary, Point::new(0, 0));
    app.gesture.as_mut().unwrap().update(Some(Point::new(4, 0)));
    app.finish();
    assert_eq!(
        app.editor.cel().get(Point::new(0, 0)),
        Some([255, 0, 0, 255])
    );
    assert_eq!(
        app.editor.cel().get(Point::new(4, 0)),
        Some([0, 0, 255, 255])
    );
    assert!(app.editor.undo());
    assert_eq!(app.editor.cel().get(Point::new(0, 0)), Some([0; 4]));
}

#[test]
fn gradient_dither_flag_reaches_the_engine() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools[0] = Tool::Gradient;
    app.dither = true;
    app.begin(Primary, Point::new(0, 0));
    app.gesture.as_mut().unwrap().update(Some(Point::new(7, 7)));
    app.finish();
    let dithered = app.editor.cel().clone();
    let mut plain = PixelForgeApp::new([8, 8]);
    plain.tools[0] = Tool::Gradient;
    plain.begin(Primary, Point::new(0, 0));
    plain
        .gesture
        .as_mut()
        .unwrap()
        .update(Some(Point::new(7, 7)));
    plain.finish();
    assert_ne!(dithered, plain.editor.cel().clone());
}

#[test]
fn text_tool_opens_a_dialog_and_stamps_on_apply() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([32, 16]);
    app.tools[0] = Tool::Text;
    app.colors.set(0, [255, 0, 0, 255]);
    app.begin(Primary, Point::new(1, 1));
    assert!(matches!(app.dialog, Some(Dialog::Text { .. })));
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in ["Add text", "Text", "Scale"] {
        bounds(&output, label);
    } // Type into the dialog's text field through the app state, then confirm.
    if let Some(Dialog::Text { text, .. }) = app.dialog.as_mut() {
        *text = "A".into();
    }
    let apply = bounds(&output, "Apply text").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(
        app.editor.cel().get(Point::new(2, 1)),
        Some([255, 0, 0, 255])
    );
}

#[test]
fn color_select_tool_selects_disconnected_matches() {
    let mut app = PixelForgeApp::new([5, 1]);
    let red = [255, 0, 0, 255];
    let blue = [0, 0, 255, 255];
    app.apply(Edit::Draw(vec![
        pixelforge_engine::Command::Line {
            from: Point::new(0, 0),
            to: Point::new(0, 0),
            color: red,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(1, 0),
            to: Point::new(1, 0),
            color: blue,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(2, 0),
            to: Point::new(2, 0),
            color: red,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(3, 0),
            to: Point::new(3, 0),
            color: blue,
        },
        pixelforge_engine::Command::Line {
            from: Point::new(4, 0),
            to: Point::new(4, 0),
            color: red,
        },
    ]));
    app.tools[0] = Tool::ColorSelect;
    app.begin(Primary, Point::new(0, 0));
    let mask = app.editor.selection().unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(!mask.contains(Point::new(1, 0)));
    assert!(mask.contains(Point::new(2, 0)));
    assert!(mask.contains(Point::new(4, 0)));
}

#[test]
fn combine_modes_merge_a_new_selection_with_the_old_one() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools[0] = Tool::Select;
    app.begin(Primary, Point::new(0, 0));
    app.gesture.as_mut().unwrap().update(Some(Point::new(2, 2)));
    app.finish();
    app.combine = pixelforge_engine::Combine::Add;
    app.begin(Primary, Point::new(5, 5));
    app.gesture.as_mut().unwrap().update(Some(Point::new(7, 7)));
    app.finish();
    let mask = app.editor.selection().unwrap();
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(7, 7)));

    app.combine = pixelforge_engine::Combine::Subtract;
    app.begin(Primary, Point::new(0, 0));
    app.gesture.as_mut().unwrap().update(Some(Point::new(2, 2)));
    app.finish();
    let mask = app.editor.selection().unwrap();
    assert!(!mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(7, 7)));
}

#[test]
fn invert_selection_flips_the_mask_over_the_canvas() {
    let mut app = PixelForgeApp::new([4, 4]);
    app.tools[0] = Tool::Select;
    app.begin(Primary, Point::new(1, 1));
    app.gesture.as_mut().unwrap().update(Some(Point::new(2, 2)));
    app.finish();
    app.invert_selection();
    let mask = app.editor.selection().unwrap();
    assert!(!mask.contains(Point::new(1, 1)));
    assert!(mask.contains(Point::new(0, 0)));
    assert!(mask.contains(Point::new(3, 3)));
}

#[test]
fn effects_dialog_lists_every_effect_and_applies_on_click() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([4, 4]);
    app.apply(Edit::Draw(vec![pixelforge_engine::Command::Line {
        from: Point::new(0, 0),
        to: Point::new(0, 0),
        color: [10, 20, 30, 255],
    }]));
    app.dialog = Some(Dialog::Effects(files::EffectChoice {
        kind: files::EffectKind::Invert,
        amount: 4,
        seed: 1,
    }));
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in [
        "Image effects",
        "Invert colors",
        "Desaturate",
        "Posterize",
        "Threshold",
        "Blur",
        "Sharpen",
        "Noise",
    ] {
        bounds(&output, label);
    }
    let apply = bounds(&output, "Apply effect").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(
        app.editor.cel().get(Point::new(0, 0)),
        Some([245, 235, 225, 255])
    );
}

#[test]
fn resize_canvas_dialog_changes_the_canvas_size() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([4, 4]);
    app.dialog = Some(Dialog::ResizeCanvas {
        width: 6,
        height: 8,
        anchor: 0,
    });
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in [
        "Resize canvas",
        "Anchor",
        "Top left",
        "Center",
        "Bottom right",
    ] {
        bounds(&output, label);
    }
    let apply = bounds(&output, "Resize").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(app.size, [6, 8]);
    assert_eq!(app.editor.canvas_size(), [6, 8]);
}

#[test]
fn scale_canvas_dialog_multiplies_the_canvas() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([3, 2]);
    app.dialog = Some(Dialog::ScaleCanvas { factor: 3 });
    frame(&mut app, &ctx, [1160., 780.], vec![]);
    let output = frame(&mut app, &ctx, [1160., 780.], vec![]);
    for label in ["Scale canvas", "Factor"] {
        bounds(&output, label);
    }
    let apply = bounds(&output, "Scale").center();
    click(&mut app, &ctx, [1160., 780.], apply);
    assert!(app.dialog.is_none());
    assert_eq!(app.size, [9, 6]);
    assert_eq!(app.editor.canvas_size(), [9, 6]);
}

#[test]
fn guides_are_display_only_and_clearable() {
    let mut app = PixelForgeApp::new([8, 8]);
    let revision = app.editor.revision();
    let save_point = app.save_point();
    app.view.guides_x.push(4);
    app.view.guides_y.push(2);
    assert_eq!(app.editor.revision(), revision);
    assert_eq!(app.save_point(), save_point);
    app.view.guides_x.clear();
    app.view.guides_y.clear();
    assert!(app.view.guides_x.is_empty());
}

#[test]
fn palette_export_and_import_round_trip_through_the_swatches() {
    let mut app = PixelForgeApp::new([4, 4]);
    app.colors.custom = vec![[255, 0, 0, 255], [0, 128, 255, 255]];
    let text = pixelforge_formats::export_palette(&app.colors.custom, "gpl").unwrap();
    let parsed = pixelforge_formats::import_palette(&text, "gpl").unwrap();
    assert_eq!(parsed, app.colors.custom);
    let hex = pixelforge_formats::export_palette(&app.colors.custom, "hex").unwrap();
    assert_eq!(
        pixelforge_formats::import_palette(&hex, "hex").unwrap(),
        app.colors.custom
    );
}

#[test]
fn curve_tool_takes_three_clicks_and_previews_the_bend() {
    let mut app = PixelForgeApp::new([9, 9]);
    app.colors.set(0, [255, 0, 0, 255]);
    app.tools[0] = Tool::Curve;
    app.begin(Primary, Point::new(0, 8));
    assert_eq!(app.status, "Click the curve end");
    app.begin(Primary, Point::new(8, 8));
    assert_eq!(app.status, "Click to bend the curve");
    let draft = app.curve.unwrap();
    assert_eq!(draft.from, Point::new(0, 8));
    assert_eq!(draft.to, Point::new(8, 8));
    // The hover point bends the preview without touching the document.
    let revision = app.editor.revision();
    let preview = app
        .editor
        .preview_edit(&draft.edit(Point::new(4, 0)))
        .unwrap();
    assert_eq!(
        preview.composite().get(Point::new(4, 4)),
        Some([255, 0, 0, 255])
    );
    assert_eq!(app.editor.revision(), revision);
    app.begin(Primary, Point::new(4, 0));
    assert!(app.curve.is_none());
    assert_eq!(app.editor.revision(), revision + 1);
    assert_eq!(
        app.editor.cel().get(Point::new(4, 4)),
        Some([255, 0, 0, 255])
    );
}

#[test]
fn escape_cancels_a_curve_or_polygon_draft() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([9, 9]);
    app.tools[0] = Tool::Curve;
    app.begin(Primary, Point::new(0, 0));
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert_eq!(app.status, "Curve cancelled");
    assert!(app.curve.is_none());

    app.tools[0] = Tool::PolygonSelect;
    app.begin(Primary, Point::new(0, 0));
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert_eq!(app.status, "Polygon cancelled");
    assert!(app.polygon.is_none());
}

#[test]
fn polygon_select_closes_on_the_first_vertex_or_enter() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.tools[0] = Tool::PolygonSelect;
    for point in [Point::new(1, 1), Point::new(5, 1), Point::new(1, 5)] {
        app.begin(Primary, point);
    }
    assert_eq!(app.polygon.as_ref().unwrap().points.len(), 3);
    // Clicking the first vertex again closes the loop.
    app.begin(Primary, Point::new(1, 1));
    assert!(app.polygon.is_none());
    let mask = app.editor.selection().unwrap();
    assert_eq!(mask.bounds(), (Point::new(1, 1), Point::new(5, 5)));
    assert!(mask.contains(Point::new(2, 2)));
    assert!(!mask.contains(Point::new(5, 5)));

    // Enter closes it too.
    app.select(None);
    for point in [Point::new(1, 1), Point::new(5, 1), Point::new(1, 5)] {
        app.begin(Primary, point);
    }
    app.shortcut(Key::Enter, Modifiers::NONE, &ctx);
    assert!(app.polygon.is_none());
    assert!(app.editor.selection().is_some());
}

#[test]
fn paint_select_paints_a_mask_with_the_brush_size() {
    let mut app = PixelForgeApp::new([8, 8]);
    let revision = app.editor.revision();
    app.tools[0] = Tool::PaintSelect;
    app.brush_size = 3;
    app.begin(Primary, Point::new(2, 2));
    app.gesture.as_mut().unwrap().update(Some(Point::new(5, 2)));
    app.finish();
    let mask = app.editor.selection().unwrap();
    assert_eq!(mask.bounds(), (Point::new(1, 1), Point::new(6, 3)));
    assert!(mask.contains(Point::new(3, 2)));
    assert!(!mask.contains(Point::new(3, 4)));
    // Selecting never edits pixels.
    assert_eq!(app.editor.revision(), revision);
}

#[test]
fn the_three_new_tools_are_reachable_by_their_shortcuts() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.shortcut(Key::D, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::Curve);
    app.shortcut(Key::H, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::PolygonSelect);
    app.shortcut(Key::J, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::PaintSelect);
    // G still toggles the pixel grid instead of selecting a tool.
    let grid = app.view.grid;
    app.shortcut(Key::G, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::PaintSelect);
    assert_eq!(app.view.grid, !grid);
}
