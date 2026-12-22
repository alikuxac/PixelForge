use super::*;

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

    let ctx = egui::Context::default();
    app.shortcut(Key::Escape, Modifiers::NONE, &ctx);
    assert!(app.crop.is_none());
    assert_eq!(app.editor.canvas_size(), [8, 8]);
    assert_eq!(app.editor.revision(), 0);

    app.begin(Primary, Point::new(2, 2));
    app.gesture.as_mut().unwrap().update(Some(Point::new(5, 4)));
    app.finish();
    app.shortcut(Key::Enter, Modifiers::NONE, &ctx);
    assert_eq!(app.editor.canvas_size(), [4, 3]);
    assert_eq!(app.size, [4, 3]);
    assert!(app.crop.is_none());
    assert!(app.view.fit);
    assert_eq!(app.editor.revision(), 1);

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

    app.shortcut(Key::C, Modifiers::COMMAND, &ctx);
    assert!(app.clipboard.is_some());
    assert_eq!(app.editor.revision(), revision);

    app.shortcut(Key::X, Modifiers::COMMAND, &ctx);
    assert_eq!(app.editor.cel().get(Point::new(1, 1)), Some([0; 4]));
    assert!(app.editor.selection().is_some());
    assert_eq!(app.editor.revision(), revision + 1);

    app.shortcut(Key::V, Modifiers::COMMAND, &ctx);
    assert_eq!(
        app.editor.cel().get(Point::new(1, 1)),
        Some([255, 0, 0, 255])
    );
    assert_eq!(app.editor.revision(), revision + 2);
    assert_eq!(app.editor.selection().unwrap().bounds().0, Point::new(1, 1));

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
    app.shortcut(Key::Q, Modifiers::SHIFT, &ctx);
    assert_eq!(app.tools[1], Tool::EllipseSelect);
}

#[test]
fn tile_mode_wraps_pointer_input_and_draws_across_edges() {
    let mut app = PixelForgeApp::new([8, 8]);
    app.view.tile = true;
    app.tools[0] = Tool::Pencil;
    app.colors.set(0, [255, 0, 0, 255]);
    app.begin(Primary, Point::new(6, 2));
    {
        let gesture = app.gesture.as_mut().unwrap();
        gesture.update(Some(Point::new(7, 2)));
        gesture.update(Some(Point::new(8, 2)));
    }
    app.finish();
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
    }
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
    app.begin(Primary, Point::new(1, 1));
    assert!(app.polygon.is_none());
    let mask = app.editor.selection().unwrap();
    assert_eq!(mask.bounds(), (Point::new(1, 1), Point::new(5, 5)));
    assert!(mask.contains(Point::new(2, 2)));
    assert!(!mask.contains(Point::new(5, 5)));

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
    let grid = app.view.grid;
    app.shortcut(Key::G, Modifiers::NONE, &ctx);
    assert_eq!(app.tools[0], Tool::PaintSelect);
    assert_eq!(app.view.grid, !grid);
}
