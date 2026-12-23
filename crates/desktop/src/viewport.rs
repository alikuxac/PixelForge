use crate::{PixelForgeApp, Tool, tools::CropRegion};
use eframe::egui::{self, Color32, Event, PointerButton, Pos2, Rect, Vec2};
use pixelforge_engine::{Cel, Edit, Editor, Point, Rgba, Selection, source_over};
use pixelforge_renderer::{
    CanvasTransform, MAX_ZOOM, paint_canvas_at, paint_selection, paint_tile_repeats,
    upload_cel_with_options,
};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq)]
struct CanvasKey {
    revision: u64,
    frame: usize,
    onion: bool,
}

fn onion_backdrop(editor: &Editor) -> Vec<Rgba> {
    let [width, height] = editor.canvas_size();
    let mut pixels = vec![[0; 4]; width as usize * height as usize];
    let mut add = |index, tint: [u8; 3]| {
        let frame = editor.composite_frame(index).expect("adjacent frame");
        for (dst, &src) in pixels.iter_mut().zip(frame.pixels()) {
            if src[3] == 0 {
                continue;
            }
            let mut ghost = src;
            for i in 0..3 {
                ghost[i] = ((3 * u16::from(tint[i]) + u16::from(src[i])) / 4) as u8;
            }
            *dst = source_over(*dst, ghost, 96);
        }
    };
    let frame = editor.active_frame();
    if frame > 0 {
        add(frame - 1, [255, 72, 54]);
    }
    if frame + 1 < editor.frame_count() {
        add(frame + 1, [28, 220, 255]);
    }
    pixels
}

pub struct Reference {
    pub cel: Cel,
    pub name: String,
    pub opacity: f32,
    pub visible: bool,
    pub texture: Option<egui::TextureHandle>,
}

pub struct Viewport {
    pub zoom: u32,
    pub fit: bool,
    pub grid: bool,
    pub tile: bool,
    pub guides_x: Vec<i32>,
    pub guides_y: Vec<i32>,
    pub hover: Option<Point>,
    pan: Vec2,
    panning: Option<(PointerButton, Pos2)>,
    rendered: Option<(Cel, egui::TextureHandle)>,
    key: Option<CanvasKey>,
    previewing: bool,
    backdrop: Option<Vec<Rgba>>,
    pub reference: Option<Reference>,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            zoom: 1,
            fit: true,
            grid: true,
            tile: false,
            guides_x: Vec::new(),
            guides_y: Vec::new(),
            hover: None,
            pan: Vec2::ZERO,
            panning: None,
            rendered: None,
            key: None,
            previewing: false,
            backdrop: None,
            reference: None,
        }
    }
}

impl Viewport {
    fn refresh(&mut self, ui: &mut egui::Ui, editor: &Editor, preview: Option<&Cel>, onion: bool) {
        let key = CanvasKey {
            revision: editor.revision(),
            frame: editor.active_frame(),
            onion: onion && editor.frame_count() > 1,
        };
        if self.key != Some(key) {
            self.backdrop = key.onion.then(|| onion_backdrop(editor));
            self.key = Some(key);
        } else if !self.previewing && preview.is_none() {
            return;
        }
        self.previewing = preview.is_some();
        let active = preview
            .map(Cow::Borrowed)
            .unwrap_or_else(|| Cow::Owned(editor.composite()));
        let cel = if let Some(backdrop) = &self.backdrop {
            let pixels = backdrop
                .iter()
                .zip(active.pixels())
                .map(|(&behind, &front)| source_over(behind, front, 255))
                .collect();
            Cel::from_pixels(active.width(), active.height(), Point::default(), pixels)
                .expect("backdrop and active composite have canvas dimensions")
        } else {
            active.into_owned()
        };
        if self.rendered.as_ref().is_none_or(|(prev, _)| prev != &cel) {
            let old = self.rendered.take().map(|(_, texture)| texture);
            let texture = upload_cel_with_options(
                ui,
                old,
                &cel,
                egui::TextureOptions {
                    wrap_mode: egui::TextureWrapMode::Repeat,
                    ..egui::TextureOptions::NEAREST
                },
            );
            self.rendered = Some((cel, texture));
        }
    }

    pub fn step(&mut self, direction: i32) {
        let old = self.zoom;
        let step = (old as i32 / 5).max(1);
        self.zoom = (old as i32 + direction * step).clamp(1, MAX_ZOOM as i32) as u32;
        self.pan *= self.zoom as f32 / old as f32;
        self.fit = false;
    }

    fn step_at(&mut self, direction: i32, pos: Pos2, viewport: Rect) {
        let old = self.zoom;
        self.step(direction);
        self.pan += (pos - viewport.center()) * (1.0 - self.zoom as f32 / old as f32);
    }

    pub fn cancel_pan(&mut self) -> bool {
        self.panning.take().is_some()
    }

    fn transform(&mut self, viewport: Rect, size: [u32; 2], dpi: f32) -> CanvasTransform {
        let pixels = egui::vec2(size[0] as f32, size[1] as f32);
        if self.fit {
            let padding = if viewport.height() < 400. { 28. } else { 56. };
            self.zoom = (((viewport.size() - Vec2::splat(padding)) * dpi / pixels)
                .min_elem()
                .floor() as u32)
                .clamp(1, MAX_ZOOM);
            self.pan = Vec2::ZERO;
            self.fit = false;
        }
        let extent = pixels * self.zoom as f32 / dpi;
        let min = viewport.center() + self.pan - extent * 0.5;
        let snapped = egui::pos2((min.x * dpi).round() / dpi, (min.y * dpi).round() / dpi);
        CanvasTransform {
            rect: Rect::from_min_size(snapped, extent),
            physical_zoom: self.zoom,
            pixels_per_point: dpi,
            clip_rect: viewport,
        }
    }
}

fn paint_reference(ui: &egui::Ui, reference: &mut Option<Reference>, transform: CanvasTransform) {
    let Some(reference) = reference.as_mut() else {
        return;
    };
    if !reference.visible || reference.opacity <= 0.0 {
        return;
    }
    if reference.texture.is_none() {
        let pixels: Vec<u8> = reference
            .cel
            .pixels()
            .iter()
            .flat_map(|px| px.iter().copied())
            .collect();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [
                reference.cel.width() as usize,
                reference.cel.height() as usize,
            ],
            &pixels,
        );
        reference.texture = Some(ui.ctx().load_texture(
            "pixelforge-reference",
            image,
            egui::TextureOptions::NEAREST,
        ));
    }
    let texture = reference
        .texture
        .as_ref()
        .expect("reference texture loaded");
    let canvas = transform.rect;
    let clip = canvas
        .intersect(transform.clip_rect)
        .intersect(ui.clip_rect());
    if !clip.is_positive() {
        return;
    }
    let image_size = Vec2::new(reference.cel.width() as f32, reference.cel.height() as f32);
    let scale = (canvas.width() / image_size.x)
        .min(canvas.height() / image_size.y)
        .max(f32::EPSILON);
    let dest = Rect::from_center_size(canvas.center(), image_size * scale);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let tint = Color32::from_white_alpha((reference.opacity.clamp(0.0, 1.0) * 255.0) as u8);
    ui.painter()
        .with_clip_rect(clip)
        .image(texture.id(), dest, uv, tint);
}

fn paint_guides(ui: &egui::Ui, transform: CanvasTransform, xs: &[i32], ys: &[i32]) {
    let canvas = transform.rect;
    let clip = canvas
        .intersect(transform.clip_rect)
        .intersect(ui.clip_rect());
    if !clip.is_positive() {
        return;
    }
    let painter = ui.painter().with_clip_rect(clip);
    let stroke = egui::Stroke::new(1.0, Color32::from_rgb(120, 200, 255));
    for &x in xs {
        let pos = transform.document_pixel_rect(Point::new(x, 0)).min.x;
        painter.line_segment(
            [egui::pos2(pos, canvas.min.y), egui::pos2(pos, canvas.max.y)],
            stroke,
        );
    }
    for &y in ys {
        let pos = transform.document_pixel_rect(Point::new(0, y)).min.y;
        painter.line_segment(
            [egui::pos2(canvas.min.x, pos), egui::pos2(canvas.max.x, pos)],
            stroke,
        );
    }
}

fn paint_crop(ui: &egui::Ui, transform: CanvasTransform, region: CropRegion) {
    let canvas = transform.rect;
    let min = transform.document_pixel_rect(region.origin).min;
    let max = transform.document_pixel_rect(region.end()).max;
    let kept = Rect::from_min_max(min, max).intersect(canvas);
    let clip = canvas
        .intersect(transform.clip_rect)
        .intersect(ui.clip_rect());
    if !clip.is_positive() {
        return;
    }
    let shade = Color32::from_black_alpha(150);
    let painter = ui.painter().with_clip_rect(clip);
    for band in [
        Rect::from_min_max(canvas.min, egui::pos2(canvas.max.x, kept.min.y)),
        Rect::from_min_max(egui::pos2(canvas.min.x, kept.max.y), canvas.max),
        Rect::from_min_max(
            egui::pos2(canvas.min.x, kept.min.y),
            egui::pos2(kept.min.x, kept.max.y),
        ),
        Rect::from_min_max(
            egui::pos2(kept.max.x, kept.min.y),
            egui::pos2(canvas.max.x, kept.max.y),
        ),
    ] {
        let band = band.intersect(canvas);
        if band.is_positive() {
            painter.rect_filled(band, 0, shade);
        }
    }
    painter.rect_stroke(
        kept,
        0,
        egui::Stroke::new(1.0, Color32::from_rgb(255, 189, 104)),
        egui::StrokeKind::Inside,
    );
}

impl PixelForgeApp {
    fn polygon_marquee(&self) -> Option<Selection> {
        let draft = self.polygon.as_ref()?;
        let mut points = draft.points.clone();
        if let Some(preview) = draft.preview
            && points.last() != Some(&preview)
        {
            points.push(preview);
        }
        Selection::lasso(&points).ok()
    }

    fn document_point(&self, transform: &CanvasTransform, pos: Pos2) -> Option<Point> {
        if self.view.tile {
            transform.pointer_to_document_wrapped(pos)
        } else {
            transform.pointer_to_document(pos)
        }
    }

    fn tool_point(&self, transform: &CanvasTransform, pos: Pos2, tool: Tool) -> Option<Point> {
        let continuous = if matches!(
            self.layer().content(),
            pixelforge_engine::LayerContent::Tilemap(_)
        ) {
            matches!(tool, Tool::Pencil | Tool::Eraser | Tool::TileProperties)
        } else {
            tool.continuous_tiles()
        };
        if !self.view.tile || !continuous {
            return self.document_point(transform, pos);
        }
        // Keep the drag continuous at tile seams. The gesture normalizes its
        // starting tile once; the engine wraps the completed raster operation.
        if !transform.clip_rect.contains(pos) {
            return None;
        }
        let scale = transform.physical_zoom as f32 / transform.pixels_per_point;
        let position = (pos - transform.rect.min) / scale;
        if !scale.is_finite() || scale <= 0. || !position.is_finite() {
            return None;
        }
        Some(Point::new(
            position.x.floor() as i32,
            position.y.floor() as i32,
        ))
    }

    fn canvas_input(&mut self, ui: &egui::Ui, viewport: Rect, blocked: bool) -> CanvasTransform {
        let ctx = ui.ctx();
        let dpi = ctx.pixels_per_point();
        let size = self.size;
        let mut transform = self.view.transform(viewport, size, dpi);
        if blocked {
            self.gesture = None;
            self.view.panning = None;
            self.view.hover = None;
            return transform;
        }
        let over_view = |pos| viewport.contains(pos) && ctx.layer_id_at(pos) == Some(ui.layer_id());
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        if let Some(pos) = pointer.filter(|&p| over_view(p))
            && self.gesture.is_none()
            && self.view.panning.is_none()
        {
            let wheel = ctx.input(|i| i.raw_scroll_delta.y);
            if wheel != 0.0 {
                self.view
                    .step_at(if wheel > 0.0 { 1 } else { -1 }, pos, viewport);
                transform = self.view.transform(viewport, size, dpi);
            }
        }
        let space = ctx.input(|i| i.key_down(egui::Key::Space)) && !ctx.wants_keyboard_input();
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            match event {
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } if self.gesture.is_none() && self.view.panning.is_none() && over_view(pos) => {
                    let slot = usize::from(button == PointerButton::Secondary);
                    let assigned =
                        matches!(button, PointerButton::Primary | PointerButton::Secondary)
                            .then_some(self.tools[slot]);
                    if button == PointerButton::Middle
                        || (space && button == PointerButton::Primary)
                        || assigned == Some(Tool::Pan)
                    {
                        self.view.fit = false;
                        self.view.panning = Some((button, pos));
                    } else if assigned == Some(Tool::Zoom) {
                        self.view
                            .step_at(if slot == 0 { 1 } else { -1 }, pos, viewport);
                        transform = self.view.transform(viewport, size, dpi);
                    } else if matches!(button, PointerButton::Primary | PointerButton::Secondary)
                        && let Some(point) = self.tool_point(&transform, pos, self.tools[slot])
                    {
                        self.begin(button, point);
                    }
                }
                Event::PointerMoved(pos) => {
                    if let Some((held, mut last)) = self.view.panning {
                        self.view.pan += pos - last;
                        last = pos;
                        self.view.panning = Some((held, last));
                        transform = self.view.transform(viewport, size, dpi);
                    } else {
                        let tool = self.gesture.as_ref().map_or(self.tools[0], |g| g.tool);
                        let point = self.tool_point(&transform, pos, tool);
                        if let Some(gesture) = &mut self.gesture {
                            gesture.update(point);
                        }
                    }
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    ..
                } => {
                    if let Some((held, last)) = self.view.panning
                        && held == button
                    {
                        self.view.pan += pos - last;
                        self.view.panning = None;
                        transform = self.view.transform(viewport, size, dpi);
                    }
                    let tool = self.gesture.as_ref().map_or(self.tools[0], |g| g.tool);
                    let point = self.tool_point(&transform, pos, tool);
                    if let Some(gesture) = &mut self.gesture
                        && gesture.button == button
                    {
                        gesture.update(point);
                        self.finish();
                    }
                }
                Event::PointerGone => {
                    if let Some(gesture) = &mut self.gesture {
                        gesture.update(None);
                    }
                }
                Event::WindowFocused(false) => {
                    self.gesture = None;
                    self.structured.cancel_draft();
                    self.view.panning = None;
                    self.opacity = None;
                }
                _ => (),
            }
        }
        let hover = pointer
            .filter(|&p| over_view(p))
            .and_then(|pos| self.document_point(&transform, pos));
        self.view.hover = hover;
        if let Some(draft) = &mut self.polygon {
            draft.preview = hover;
        }
        if self.view.panning.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if pointer.is_some_and(over_view) {
            ctx.set_cursor_icon(if space || self.tools[0] == Tool::Pan {
                egui::CursorIcon::Grab
            } else if self.tools[0] == Tool::Zoom {
                egui::CursorIcon::ZoomIn
            } else if self.view.hover.is_none() {
                egui::CursorIcon::Default
            } else if self.tools[0] == Tool::Move {
                egui::CursorIcon::Move
            } else {
                egui::CursorIcon::Crosshair
            });
        }
        transform
    }

    pub fn canvas(&mut self, ctx: &egui::Context, blocked: bool) {
        let colors = crate::theme::Palette::for_theme(ctx.theme());
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(colors.canvas))
            .show(ctx, |ui| {
                let (viewport, _) =
                    ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
                let transform = self.canvas_input(ui, viewport, blocked);
                let mut dots = egui::Mesh::default();
                let step = 20.;
                let dot = Vec2::splat(1.5);
                for y in 0..(viewport.height() / step).ceil() as usize {
                    for x in 0..(viewport.width() / step).ceil() as usize {
                        let pos = viewport.min + egui::vec2(x as f32 + 0.5, y as f32 + 0.5) * step;
                        if !transform.rect.contains(pos) {
                            dots.add_colored_rect(Rect::from_center_size(pos, dot), colors.dots);
                        }
                    }
                }
                if !dots.is_empty() {
                    ui.painter().add(dots);
                }
                ui.painter()
                    .rect_filled(transform.rect.expand(5.), 3, colors.edge);
                let edit = self
                    .gesture
                    .as_ref()
                    .and_then(|gesture| gesture.edit(self))
                    .or_else(|| {
                        self.curve
                            .zip(self.view.hover)
                            .map(|(draft, control)| draft.edit(control))
                    })
                    .or_else(|| self.opacity.map(Edit::SetOpacity))
                    .or_else(|| self.timeline.cel_opacity.map(Edit::SetCelOpacity));
                let edit = edit.as_ref().or_else(|| self.structured_preview_ref());
                let preview = edit.map(|edit| self.editor.preview_edit(edit));
                let preview = match preview {
                    Some(Ok(view)) => Some(view),
                    Some(Err(error)) => {
                        self.status = error.to_string();
                        None
                    }
                    None => None,
                };
                let gesture_marquee = self.gesture.as_ref().and_then(|g| g.marquee());
                let marquee = gesture_marquee.or_else(|| self.polygon_marquee());
                let mask = marquee
                    .as_ref()
                    .or_else(|| preview.as_ref().and_then(|p| p.selection()));
                let onion = self.timeline.onion && !self.timeline.playing();
                let crop = self
                    .gesture
                    .as_ref()
                    .and_then(|gesture| gesture.crop_region())
                    .or(self.crop);
                let cur = &mut self.documents[self.active];
                cur.view.refresh(
                    ui,
                    &cur.editor,
                    preview.as_ref().map(|p| p.composite()),
                    onion,
                );
                let (cel, texture) = cur
                    .view
                    .rendered
                    .as_ref()
                    .expect("first frame initializes the composite");
                if cur.view.tile {
                    paint_tile_repeats(ui, texture, transform);
                }
                paint_reference(ui, &mut cur.view.reference, transform);
                paint_canvas_at(ui, cel, texture, transform, cur.view.grid);
                let rect = transform.rect;
                let guide = egui::Stroke::new(
                    1.0 / transform.pixels_per_point,
                    Color32::from_rgba_unmultiplied(100, 214, 192, 185),
                );
                if self.mirror[0] {
                    ui.painter()
                        .line_segment([rect.center_top(), rect.center_bottom()], guide);
                }
                if self.mirror[1] {
                    ui.painter()
                        .line_segment([rect.left_center(), rect.right_center()], guide);
                }
                if let Some(mask) = mask {
                    paint_selection(ui, transform, mask);
                } else if let Some(selection) = cur.editor.selection() {
                    paint_selection(ui, transform, selection);
                }
                if let Some(region) = crop {
                    paint_crop(ui, transform, region);
                }
                paint_guides(ui, transform, &cur.view.guides_x, &cur.view.guides_y);
                if let Some(point) = cur.view.hover
                    && self.gesture.is_none()
                    && self.view.panning.is_none()
                {
                    let pixel = transform.document_pixel_rect(point);
                    ui.painter().rect_stroke(
                        pixel,
                        0,
                        egui::Stroke::new(1.0, crate::theme::Palette::for_theme(ctx.theme()).text),
                        egui::StrokeKind::Inside,
                    );
                }
                self.paint_structured_overlay(ui, transform);
            });
    }
}

#[cfg(test)]
mod tests;
