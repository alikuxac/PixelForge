use egui::{CentralPanel, Context, FullOutput, Rect, Shape, TextureId, TextureOptions, pos2, vec2};
use pixelforge_engine::{Cel, Point, Selection};
use pixelforge_renderer::{
    CanvasTransform, paint_canvas, paint_canvas_at, paint_selection, paint_tile_repeats,
    upload_cel, upload_cel_with_options,
};

fn frame(offset: Point, zoom: u32) -> (FullOutput, TextureId, Rect) {
    let ctx = Context::default();
    let cel = Cel::new(4, 4, offset).unwrap();
    ctx.begin_pass(Default::default());
    let (texture, rect) = CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&ctx, |ui| {
            let texture = upload_cel(ui, None, &cel);
            let (_, transform) = paint_canvas(ui, &cel, &texture, [3, 3], zoom);
            (texture, transform.rect)
        })
        .inner;
    (ctx.end_pass(), texture.id(), rect)
}

#[test]
fn signed_offset_crops_screen_positions_and_uvs_without_cropping_upload() {
    let (output, id, rect) = frame(Point::new(-2, 1), 8);
    let (_, delta) = output
        .textures_delta
        .set
        .iter()
        .find(|(key, _)| *key == id)
        .unwrap();
    assert_eq!(delta.options, TextureOptions::NEAREST);
    assert_eq!(delta.image.size(), [4, 4]);
    let mesh = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Mesh(mesh) if mesh.texture_id == id => Some(mesh),
            _ => None,
        })
        .unwrap();
    for (x, u) in [(0.0, 0.5), (16.0, 1.0)] {
        for (y, v) in [(8.0, 0.0), (24.0, 0.5)] {
            assert!(
                mesh.vertices.iter().any(|vertex| {
                    vertex.pos == rect.min + vec2(x, y) && vertex.uv == pos2(u, v)
                })
            );
        }
    }
}

#[test]
fn fully_off_canvas_cel_has_no_image_mesh() {
    let (output, id, _) = frame(Point::new(-4, 0), 8);
    assert!(
        !output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Mesh(mesh) if mesh.texture_id == id))
    );
}

#[test]
fn zoomed_grid_tracks_pixel_edges_and_checkerboard_clips_the_last_tile() {
    let (output, _, rect) = frame(Point::default(), 8);
    let mut lines = Vec::new();
    let mut fills = Vec::new();
    for clipped in output.shapes {
        match clipped.shape {
            Shape::LineSegment { points, stroke } => {
                assert_eq!(stroke.width, 1.0);
                lines.push(points.map(|p| p - rect.min));
            }
            Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT => fills.push(r.rect),
            _ => {}
        }
    }
    assert_eq!(lines.len(), 4);
    for edge in [8.0, 16.0] {
        assert!(lines.contains(&[vec2(edge, 0.0), vec2(edge, 24.0)]));
        assert!(lines.contains(&[vec2(0.0, edge), vec2(24.0, edge)]));
    }
    assert!(fills.contains(&Rect::from_min_size(rect.min, vec2(16.0, 16.0))));
    assert!(fills.contains(&Rect::from_min_max(rect.min + vec2(16.0, 16.0), rect.max)));
}

fn overlay(selection: &Selection, clip_rect: Rect) -> Vec<egui::epaint::ClippedShape> {
    let ctx = Context::default();
    ctx.begin_pass(Default::default());
    CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(&ctx, |ui| {
            paint_selection(
                ui,
                CanvasTransform {
                    rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(24.0, 24.0)),
                    physical_zoom: 10,
                    pixels_per_point: 1.25,
                    clip_rect,
                },
                selection,
            );
        });
    ctx.end_pass()
        .shapes
        .into_iter()
        .filter(|s| matches!(s.shape, Shape::Mesh(_)))
        .collect()
}

#[test]
fn wand_outline_traces_a_hole_without_drawing_between_selected_neighbors() {
    let mut pixels = vec![[0; 4]; 9];
    pixels[4] = [255; 4];
    let cel = Cel::from_pixels(3, 3, Point::default(), pixels).unwrap();
    let ring = Selection::wand(&cel, Point::default(), 0).unwrap();
    let shapes = overlay(&ring, Rect::EVERYTHING);
    let Shape::Mesh(mesh) = &shapes[0].shape else {
        unreachable!()
    };
    let mut covered = [[false; 30]; 30];
    for quad in mesh.vertices.chunks_exact(4) {
        let rect = Rect::from_points(&std::array::from_fn::<_, 4, _>(|i| quad[i].pos * 1.25));
        assert_eq!(rect.width().min(rect.height()).round(), 1.0);
        for (y, row) in covered.iter_mut().enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel |= rect.contains(pos2(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }
    for (y, row) in covered.iter().enumerate() {
        for (x, &pixel) in row.iter().enumerate() {
            let outer = x == 0 || y == 0 || x == 29 || y == 29;
            let inner = ((x == 9 || x == 20) && (10..20).contains(&y))
                || ((y == 9 || y == 20) && (10..20).contains(&x));
            assert_eq!(pixel, outer || inner, "outline at ({x}, {y})");
        }
    }
}

#[test]
fn selection_clips_to_viewport_without_inventing_edges_at_the_canvas_boundary() {
    let clip = Rect::from_min_max(pos2(1.0, 1.0), pos2(40.0, 40.0));
    let partial = Selection::rectangle(Point::new(-1, -1), Point::new(1, 1)).unwrap();
    let shapes = overlay(&partial, clip);
    assert_eq!(shapes.len(), 1);
    assert_eq!(
        shapes[0].clip_rect,
        Rect::from_min_max(clip.min, pos2(24.0, 24.0))
    );
    let larger = Selection::rectangle(Point::new(-1, -1), Point::new(3, 3)).unwrap();
    assert!(overlay(&larger, clip).is_empty());
    let outside = Selection::rectangle(Point::new(-8, -8), Point::new(-3, -3)).unwrap();
    assert!(overlay(&outside, clip).is_empty());
}

#[test]
fn positioned_canvas_respects_viewport_and_switches_only_grid_lines() {
    let clip_rect = Rect::from_min_max(pos2(12.0, 10.0), pos2(34.0, 32.0));
    let transform = CanvasTransform {
        rect: Rect::from_min_size(pos2(10.0, 8.0), vec2(24.0, 24.0)),
        physical_zoom: 8,
        pixels_per_point: 1.0,
        clip_rect,
    };
    for grid in [true, false] {
        let ctx = Context::default();
        ctx.begin_pass(Default::default());
        let cel = Cel::new(3, 3, Point::default()).unwrap();
        CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(&ctx, |ui| {
                let texture = upload_cel(ui, None, &cel);
                paint_canvas_at(ui, &cel, &texture, transform, grid);
            });
        let shapes = ctx.end_pass().shapes;
        let mut lines = 0;
        let mut fills = 0;
        let mut image = false;
        for shape in shapes.into_iter().filter(|s| s.clip_rect == clip_rect) {
            match shape.shape {
                Shape::Mesh(mesh) => image = mesh.calc_bounds() == transform.rect,
                Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT => fills += 1,
                Shape::LineSegment { .. } => lines += 1,
                _ => {}
            }
        }
        assert!(image);
        assert_eq!(fills, 3);
        assert_eq!(lines, if grid { 4 } else { 0 });
    }
}

#[test]
fn tile_repeats_cover_the_viewport_even_when_the_main_canvas_is_offscreen() {
    let viewport = Rect::from_min_size(pos2(0.0, 0.0), vec2(96.0, 96.0));
    for (origin, side, expected) in [
        (pos2(32.0, 32.0), 32.0, 4),
        (pos2(128.0, 32.0), 32.0, 1),
        (pos2(32.0, 32.0), 1.0, 4),
    ] {
        let ctx = Context::default();
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        });
        let canvas = Rect::from_min_size(origin, vec2(side, side));
        let texture = CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(&ctx, |ui| {
                let cel = Cel::new(1, 1, Point::default()).unwrap();
                let texture = upload_cel_with_options(
                    ui,
                    None,
                    &cel,
                    egui::TextureOptions {
                        wrap_mode: egui::TextureWrapMode::Repeat,
                        ..TextureOptions::NEAREST
                    },
                );
                paint_tile_repeats(
                    ui,
                    &texture,
                    CanvasTransform {
                        rect: canvas,
                        physical_zoom: side as u32,
                        pixels_per_point: 1.0,
                        clip_rect: viewport,
                    },
                );
                texture
            })
            .inner;
        let output = ctx.end_pass();
        let delta = &output
            .textures_delta
            .set
            .iter()
            .find(|(id, _)| *id == texture.id())
            .unwrap()
            .1;
        assert_eq!(delta.options.wrap_mode, egui::TextureWrapMode::Repeat);
        let images: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Mesh(mesh) if mesh.texture_id == texture.id() => Some(mesh.calc_bounds()),
                _ => None,
            })
            .collect();
        assert_eq!(images.len(), expected, "repeats at {origin:?}");
        assert!(
            images
                .iter()
                .all(|image| !image.intersect(canvas).is_positive())
        );
        assert!(images.iter().any(|image| image.contains(pos2(0.5, 0.5))));
        assert!(images.iter().any(|image| image.contains(pos2(95.5, 95.5))));
        for clipped in &output.shapes {
            if let Shape::Mesh(mesh) = &clipped.shape
                && mesh.texture_id == texture.id()
            {
                for vertex in &mesh.vertices {
                    let expected_uv = (vertex.pos - canvas.min) / canvas.size();
                    assert_eq!(vertex.uv, pos2(expected_uv.x, expected_uv.y));
                }
            }
        }
    }
}
