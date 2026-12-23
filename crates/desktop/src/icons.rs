use crate::Tool;
use crate::theme::palette;
use eframe::egui::{
    self, Align2, Color32, Pos2, Rect, Response, Shape, Stroke, StrokeKind, Ui, Vec2, vec2,
};

pub fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/pixelforge.png"))
        .expect("packaged PixelForge icon")
}

pub fn logo(ui: &mut Ui, side: f32) {
    let id = egui::Id::new("pixelforge-logo");
    let texture = ui
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let icon = app_icon();
            let pixels = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            let texture = ui
                .ctx()
                .load_texture("app-logo", pixels, egui::TextureOptions::NEAREST);
            ui.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    ui.image((texture.id(), Vec2::splat(side)));
}

#[derive(Clone, Copy)]
pub enum Icon {
    Tool(Tool),
    Save,
    Undo,
    Redo,
    Grid,
    MirrorX,
    MirrorY,
    Fit,
    Layers,
    Stack,
    Trash,
    Down,
    Up,
    Left,
    Right,
    Play,
    Pause,
    Onion,
    Tag,
    Spark,
    ZoomIn,
    ZoomOut,
    Eye,
    Hidden,
    Lock,
    Unlock,
    Merge,
    FlipX,
    FlipY,
    RotateLeft,
    RotateRight,
    Tile,
    Sun,
    Moon,
}

impl Icon {
    pub fn paint(self, ui: &Ui, center: Pos2, side: f32, ink: Color32, accent: Color32) {
        let painter = ui.painter();
        let scale = side / 20.;
        let point = |x: i32, y: i32| center + vec2((x - 10) as f32, (y - 10) as f32) * scale;
        let stroke = Stroke::new((1.7 * scale).max(1.2), ink);
        let line = |pts: &[(i32, i32)]| {
            painter.add(Shape::line(
                pts.iter().map(|&(x, y)| point(x, y)).collect(),
                stroke,
            ));
        };
        let fill = |pts: &[(i32, i32)]| {
            painter.add(Shape::convex_polygon(
                pts.iter().map(|&(x, y)| point(x, y)).collect(),
                accent,
                Stroke::NONE,
            ));
        };
        let dot = |x, y, r| {
            painter.circle_filled(point(x, y), r * scale, accent);
        };
        let block = |x, y, w, h| {
            painter.rect_filled(
                Rect::from_min_max(point(x, y), point(x + w, y + h)),
                0,
                accent,
            );
        };
        let outline = |x, y, w, h| {
            painter.rect_stroke(
                Rect::from_min_max(point(x, y), point(x + w, y + h)),
                1,
                stroke,
                StrokeKind::Middle,
            );
        };
        use crate::Tool as T;
        use Icon::*;
        match self {
            Self::Sun => {
                painter.circle_stroke(center, 3.5 * scale, stroke);
                for (a, b) in [
                    ((10, 1), (10, 3)),
                    ((10, 17), (10, 19)),
                    ((1, 10), (3, 10)),
                    ((17, 10), (19, 10)),
                    ((4, 4), (5, 5)),
                    ((15, 15), (16, 16)),
                    ((4, 16), (5, 15)),
                    ((15, 5), (16, 4)),
                ] {
                    line(&[a, b]);
                }
            }
            Self::Moon => {
                line(&[
                    (13, 2),
                    (8, 3),
                    (4, 6),
                    (3, 11),
                    (5, 16),
                    (10, 18),
                    (15, 16),
                    (18, 12),
                    (13, 13),
                    (9, 10),
                    (9, 6),
                    (13, 2),
                ]);
            }
            Tool(T::Pencil) => {
                fill(&[(5, 12), (13, 4), (16, 7), (8, 15)]);
                line(&[(2, 18), (4, 12), (14, 2), (18, 6), (8, 16), (2, 18)]);
                line(&[(11, 5), (15, 9)]);
                line(&[(4, 12), (8, 16)]);
            }
            Tool(T::Shade) => {
                painter.circle_stroke(center, 7.5 * scale, stroke);
                for x in [4, 7, 10] {
                    line(&[(x, 5), (x, 15)]);
                }
                line(&[(10, 2), (10, 18)]);
            }
            Tool(T::IsometricBox) => {
                fill(&[(10, 2), (18, 6), (10, 10), (2, 6)]);
                line(&[
                    (10, 2),
                    (18, 6),
                    (18, 14),
                    (10, 18),
                    (2, 14),
                    (2, 6),
                    (10, 2),
                ]);
                line(&[(2, 6), (10, 10), (18, 6)]);
                line(&[(10, 10), (10, 18)]);
            }
            Tool(T::Shape3d) => {
                line(&[
                    (3, 6),
                    (10, 2),
                    (17, 6),
                    (17, 14),
                    (10, 18),
                    (3, 14),
                    (3, 6),
                    (10, 10),
                    (17, 6),
                ]);
                line(&[(10, 10), (10, 18)]);
                line(&[(10, 10), (10, 2)]);
            }
            Tool(T::TileProperties) => {
                outline(2, 2, 16, 16);
                for n in [7, 13] {
                    line(&[(n, 2), (n, 18)]);
                    line(&[(2, n), (18, n)]);
                }
                dot(10, 10, 2.);
                block(14, 3, 3, 3);
            }
            Tool(T::Zoom) => {
                painter.circle_stroke(point(8, 8), 6. * scale, stroke);
                line(&[(12, 12), (18, 18)]);
                line(&[(5, 8), (11, 8)]);
                line(&[(8, 5), (8, 11)]);
            }
            Tool(T::Pan) => {
                line(&[
                    (5, 10),
                    (5, 5),
                    (7, 4),
                    (8, 9),
                    (8, 3),
                    (10, 2),
                    (11, 9),
                    (11, 3),
                    (13, 3),
                    (14, 10),
                    (14, 6),
                    (16, 6),
                    (17, 14),
                    (14, 18),
                    (7, 18),
                    (2, 12),
                    (3, 10),
                    (5, 12),
                ]);
            }
            Tool(T::Eraser) => {
                fill(&[(6, 9), (12, 3), (18, 9), (12, 15)]);
                line(&[(2, 13), (12, 3), (18, 9), (10, 17), (6, 17), (2, 13)]);
                line(&[(6, 9), (14, 17), (18, 17)]);
            }
            Tool(T::Fill) => {
                fill(&[(2, 10), (15, 10), (9, 16)]);
                line(&[(2, 10), (9, 3), (16, 10), (9, 17), (2, 10)]);
                line(&[(4, 1), (10, 8)]);
                fill(&[(17, 12), (19, 16), (17, 18), (15, 16)]);
            }
            Tool(T::Pick) => {
                fill(&[(11, 6), (16, 1), (19, 4), (14, 9)]);
                line(&[(10, 6), (3, 13), (2, 18), (7, 17), (14, 10)]);
                line(&[(8, 4), (16, 12)]);
                dot(6, 14, 1.5);
            }
            Tool(T::Line) => {
                line(&[(4, 16), (16, 4)]);
                block(2, 14, 5, 5);
                block(14, 2, 5, 5);
            }
            Tool(T::Rect) => {
                outline(3, 4, 14, 12);
                block(1, 2, 5, 5);
                block(15, 14, 4, 4);
            }
            Tool(T::Ellipse) => {
                painter.add(Shape::ellipse_stroke(center, vec2(8., 6.) * scale, stroke));
                block(8, 2, 4, 4);
                block(8, 14, 4, 4);
            }
            Tool(T::Select) => {
                for n in [3, 9, 15] {
                    line(&[(n, 3), (n + 3, 3)]);
                    line(&[(3, n), (3, n + 3)]);
                    line(&[(n, 17), (n + 3, 17)]);
                    line(&[(17, n), (17, n + 3)]);
                }
                block(14, 14, 5, 5);
            }
            Tool(T::EllipseSelect) => {
                painter.add(Shape::ellipse_stroke(center, vec2(8., 6.) * scale, stroke));
                for n in [2, 8, 14] {
                    line(&[(n, 2), (n + 3, 2)]);
                    line(&[(n, 18), (n + 3, 18)]);
                }
            }
            Tool(T::Lasso) => {
                line(&[
                    (4, 16),
                    (3, 9),
                    (6, 4),
                    (12, 3),
                    (17, 7),
                    (16, 13),
                    (10, 16),
                    (6, 15),
                ]);
                line(&[(6, 15), (7, 18)]);
                block(6, 16, 3, 3);
            }
            Tool(T::Wand) => {
                line(&[(2, 16), (10, 8), (12, 10), (4, 18), (2, 16)]);
                block(13, 1, 2, 8);
                block(10, 4, 8, 2);
                block(5, 4, 2, 2);
                block(15, 12, 3, 3);
            }
            Tool(T::Crop) => {
                line(&[(3, 3), (3, 17), (17, 17)]);
                line(&[(7, 7), (7, 13), (13, 13)]);
                line(&[(17, 3), (17, 7)]);
                line(&[(13, 3), (17, 3)]);
                block(7, 7, 6, 6);
            }
            Tool(T::Move) => {
                line(&[(2, 10), (18, 10)]);
                line(&[(10, 2), (10, 18)]);
                for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    line(&[
                        (10 + 5 * x + 3 * y, 10 + 5 * y + 3 * x),
                        (10 + 8 * x, 10 + 8 * y),
                        (10 + 5 * x - 3 * y, 10 + 5 * y - 3 * x),
                    ]);
                }
                block(8, 8, 4, 4);
            }
            Tool(T::Gradient) => {
                for (i, y) in [4, 8, 12, 16].into_iter().enumerate() {
                    let shade = i as i32;
                    line(&[(3, y), (3 + 14 - shade * 3, y)]);
                }
                line(&[(3, 17), (17, 3)]);
                block(14, 2, 4, 4);
            }
            Tool(T::Text) => {
                line(&[(4, 4), (16, 4)]);
                line(&[(10, 4), (10, 16)]);
                line(&[(7, 16), (13, 16)]);
                block(9, 3, 3, 3);
            }
            Tool(T::Curve) => {
                line(&[(2, 16), (5, 9), (9, 6), (13, 7), (16, 11), (18, 17)]);
                block(1, 15, 4, 4);
                block(16, 15, 4, 4);
                block(9, 4, 4, 4);
            }
            Tool(T::PolygonSelect) => {
                line(&[(3, 16), (5, 5), (12, 3), (17, 9), (13, 17), (3, 16)]);
                for (x, y) in [(3, 16), (5, 5), (12, 3), (17, 9), (13, 17)] {
                    block(x - 1, y - 1, 4, 4);
                }
            }
            Tool(T::PaintSelect) => {
                line(&[(3, 15), (11, 7), (14, 10), (6, 18), (3, 15)]);
                line(&[(9, 5), (15, 11)]);
                line(&[(13, 3), (17, 7)]);
                block(14, 14, 5, 5);
            }
            Tool(T::ColorSelect) => {
                for n in [3, 9, 15] {
                    line(&[(n, 3), (n + 3, 3)]);
                    line(&[(3, n), (3, n + 3)]);
                    line(&[(n, 17), (n + 3, 17)]);
                    line(&[(17, n), (17, n + 3)]);
                }
                fill(&[(7, 7), (13, 7), (13, 13), (7, 13)]);
            }
            Save => {
                line(&[(3, 3), (14, 3), (17, 6), (17, 17), (3, 17), (3, 3)]);
                block(6, 3, 6, 5);
                outline(6, 11, 8, 6);
            }
            Undo | Redo | RotateLeft | RotateRight => {
                let x = |v| {
                    if matches!(self, Redo | RotateRight) {
                        20 - v
                    } else {
                        v
                    }
                };
                line(&[(x(7), 3), (x(2), 8), (x(7), 13)]);
                line(&[
                    (x(2), 8),
                    (x(13), 8),
                    (x(17), 11),
                    (x(17), 15),
                    (x(14), 17),
                    (x(9), 17),
                ]);
                if matches!(self, RotateLeft | RotateRight) {
                    block(9, 1, 5, 5);
                }
            }
            Tile => {
                outline(2, 2, 7, 7);
                outline(11, 2, 7, 7);
                outline(2, 11, 7, 7);
                outline(11, 11, 7, 7);
            }
            Grid => {
                outline(2, 2, 16, 16);
                for i in [7, 13] {
                    line(&[(i, 2), (i, 18)]);
                    line(&[(2, i), (18, i)]);
                }
                block(8, 8, 4, 4);
            }
            MirrorX | FlipX => {
                line(&[(10, 1), (10, 19)]);
                line(&[(7, 4), (2, 15), (7, 15), (7, 4)]);
                fill(&[(13, 4), (18, 15), (13, 15)]);
            }
            MirrorY | FlipY => {
                line(&[(1, 10), (19, 10)]);
                line(&[(4, 7), (15, 2), (15, 7), (4, 7)]);
                fill(&[(4, 13), (15, 18), (15, 13)]);
            }
            Fit => {
                for (x, y) in [(2, 2), (18, 2), (2, 18), (18, 18)] {
                    line(&[((x + 10) / 2, y), (x, y), (x, (y + 10) / 2)]);
                }
                block(7, 7, 6, 6);
            }
            Layers => {
                fill(&[(1, 6), (10, 2), (19, 6), (10, 10)]);
                for y in [10, 14] {
                    line(&[(2, y), (10, y + 4), (18, y)]);
                }
            }
            Stack => {
                outline(3, 3, 11, 11);
                line(&[(8, 17), (17, 17), (17, 8)]);
                block(6, 6, 5, 5);
            }
            Trash => {
                line(&[(2, 5), (18, 5)]);
                line(&[(4, 5), (5, 17), (15, 17), (16, 5)]);
                block(7, 1, 6, 2);
                block(9, 8, 2, 6);
            }
            Down => line(&[(3, 7), (10, 14), (17, 7)]),
            Up => line(&[(3, 13), (10, 6), (17, 13)]),
            Left => line(&[(13, 3), (6, 10), (13, 17)]),
            Right => line(&[(7, 3), (14, 10), (7, 17)]),
            Play => fill(&[(4, 2), (18, 10), (4, 18)]),
            Pause => {
                block(4, 3, 4, 14);
                block(12, 3, 4, 14);
            }
            Onion => {
                dot(7, 10, 6.);
                painter.circle_stroke(point(13, 10), 6. * scale, stroke);
            }
            Tag => {
                line(&[(2, 2), (10, 2), (18, 10), (10, 18), (2, 10), (2, 2)]);
                dot(7, 7, 2.);
            }
            Spark => {
                fill(&[(8, 2), (11, 11), (8, 19), (5, 11)]);
                fill(&[(1, 11), (8, 8), (16, 11), (8, 14)]);
                line(&[(16, 1), (16, 7)]);
                line(&[(13, 4), (19, 4)]);
            }
            ZoomIn | ZoomOut => {
                line(&[(3, 10), (17, 10)]);
                if matches!(self, ZoomIn) {
                    line(&[(10, 3), (10, 17)]);
                }
            }
            Eye | Hidden => {
                line(&[
                    (1, 10),
                    (5, 5),
                    (10, 4),
                    (15, 5),
                    (19, 10),
                    (15, 15),
                    (10, 16),
                    (5, 15),
                    (1, 10),
                ]);
                if matches!(self, Eye) {
                    dot(10, 10, 3.5);
                } else {
                    line(&[(2, 2), (18, 18)]);
                }
            }
            Lock | Unlock => {
                outline(4, 9, 12, 9);
                line(&[
                    (6, 9),
                    (6, 5),
                    (8, 2),
                    (12, 2),
                    (14, 5),
                    (14, if matches!(self, Lock) { 9 } else { 6 }),
                ]);
                block(9, 12, 2, 3);
            }
            Merge => {
                line(&[(4, 3), (4, 8), (10, 13), (16, 8), (16, 3)]);
                block(3, 16, 14, 2);
            }
        }
    }
}

pub fn action(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    tip: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let width = if label.is_empty() {
        26.
    } else {
        ui.painter()
            .layout_no_wrap(label.into(), font.clone(), Color32::WHITE)
            .size()
            .x
            + 30.
    };
    let height = ui.spacing().interact_size.y.max(22.);
    let response = ui.add_enabled(
        enabled,
        egui::Button::new("")
            .min_size(vec2(width, height))
            .selected(selected),
    );
    let fg = if !response.enabled() {
        palette(ui).muted.gamma_multiply(0.65)
    } else if selected {
        palette(ui).accent
    } else {
        ui.style().interact(&response).fg_stroke.color
    };
    let rect = response.rect;
    let center = if label.is_empty() {
        rect.center()
    } else {
        rect.left_center() + vec2(13., 0.)
    };
    icon.paint(
        ui,
        center,
        16.,
        fg,
        if selected { palette(ui).accent } else { fg },
    );
    if !label.is_empty() {
        ui.painter().text(
            rect.left_center() + vec2(24., 0.),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, response.enabled(), selected, tip)
    });
    response.on_hover_text(tip).on_disabled_hover_text(tip)
}
