use super::*;

fn open_menu_path(
    app: &mut PixelForgeApp,
    ctx: &egui::Context,
    size: [f32; 2],
    path: &[&str],
) -> egui::FullOutput {
    for label in path {
        let output = frame(app, ctx, size, vec![]);
        click(app, ctx, size, bounds(&output, label).center());
    }
    frame(app, ctx, size, vec![])
}

#[test]
fn navigation_and_workspace_actions_stay_separate_in_every_language_and_theme() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        for language in i18n::Language::ALL {
            i18n::init_global(language);
            let ctx = egui::Context::default();
            panels::theme(&ctx);
            ctx.set_theme(theme);
            fonts::apply(&ctx, language);
            let mut app = PixelForgeApp::new([32, 32]);
            for size in [[820., 560.], [1100., 780.], [1280., 840.]] {
                for _ in 0..3 {
                    frame(&mut app, &ctx, size, vec![]);
                }
                let output = frame(&mut app, &ctx, size, vec![]);
                let screen = Rect::from_min_size(Pos2::ZERO, size.into());
                let mut previous = Rect::NOTHING;
                for key in [
                    "menu.file",
                    "menu.edit",
                    "menu.image",
                    "menu.view",
                    "menu.help",
                ] {
                    let rect = bounds(&output, i18n::tr(key));
                    assert!(screen.contains_rect(rect), "{language:?} {key} {rect:?}");
                    assert!(
                        !previous.intersects(rect),
                        "overlapping menus: {language:?}"
                    );
                    previous = rect;
                }
                let save = bounds(&output, i18n::tr("menu.save"));
                let fit = bounds(&output, i18n::tr("label.fit"));
                let mcp = bounds(&output, "MCP");
                for rect in [save, fit, mcp] {
                    assert!(screen.contains_rect(rect), "{language:?} {size:?} {rect:?}");
                    assert!(rect.top() > previous.bottom());
                    assert!(
                        output.shapes.iter().any(|shape| {
                            matches!(&shape.shape, Shape::Text(text)
                            if text.visual_bounding_rect() == rect
                                && shape.clip_rect.contains_rect(rect))
                        }),
                        "clipped action: {language:?} {size:?} {rect:?}"
                    );
                }
                assert!(save.right() < fit.left() && fit.right() < mcp.left());
                assert!(canvas_rect(&output).top() > fit.bottom());
                assert_eq!(app.editor.revision(), 0);
            }
        }
    }
    i18n::init_global(i18n::Language::English);
}

#[test]
fn reorganized_menus_open_image_export_and_panel_actions() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([32, 32]);
    let size = [820., 560.];
    frame(&mut app, &ctx, size, vec![]);
    let output = open_menu_path(&mut app, &ctx, size, &["Image"]);
    for key in [
        "menu.resize_canvas",
        "menu.scale_canvas",
        "menu.adjust_color",
        "menu.replace_color",
        "menu.effects",
    ] {
        bounds(&output, i18n::tr(key));
    }
    click(
        &mut app,
        &ctx,
        size,
        bounds(&output, i18n::tr("menu.adjust_color")).center(),
    );
    assert!(matches!(app.dialog, Some(Dialog::AdjustColor(_))));
    app.dialog = None;
    let output = open_menu_path(&mut app, &ctx, size, &["File", "Export"]);
    for key in [
        "menu.export_png",
        "menu.export_sheet",
        "menu.export_gif",
        "menu.export_apng",
        "menu.custom_export",
    ] {
        bounds(&output, i18n::tr(key));
    }
    click(
        &mut app,
        &ctx,
        size,
        bounds(&output, i18n::tr("menu.export_sheet")).center(),
    );
    assert!(matches!(app.dialog, Some(Dialog::Sheet(_))));
    app.dialog = None;
    let output = open_menu_path(&mut app, &ctx, size, &["View", "Panels"]);
    click(&mut app, &ctx, size, bounds(&output, "Colors").center());
    assert!(!app.show_colors);
    assert!(app.show_layers);
    assert_eq!(app.editor.revision(), 0);
}

#[test]
fn light_and_dark_themes_render_the_editor_at_compact_and_desktop_sizes() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let ctx = egui::Context::default();
        panels::theme(&ctx);
        ctx.set_theme(theme);
        let mut app = PixelForgeApp::new([32, 32]);
        for size in [[820., 560.], [1280., 840.]] {
            let output = frame(&mut app, &ctx, size, vec![]);
            for label in ["Pencil", "COLORS", "LAYERS", "Play"] {
                let rect = bounds(&output, label);
                assert!(
                    Rect::from_min_size(Pos2::ZERO, size.into()).contains_rect(rect),
                    "{theme:?} {label} at {rect:?} for {size:?}"
                );
            }
            assert_eq!(ctx.style().visuals.dark_mode, theme == egui::Theme::Dark);
        }
    }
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
    i18n::init_global(i18n::Language::English);
    let mut app = PixelForgeApp::new([8, 8]);
    app.colors.set(0, [100, 100, 100, 255]);
    app.begin(Primary, Point::new(0, 0));
    app.finish();
    app.dialog = Some(Dialog::AdjustColor(files::ColorAdjust {
        brightness: 50,
        ..Default::default()
    }));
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
