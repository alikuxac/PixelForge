use crate::Document;
use eframe::egui::{Key, PointerButton};
use pixelforge_engine::{
    Combine, Command, Edit, MAX_COMMANDS_PER_BATCH, Point, Rgba, Selection, Transform, line_points,
};

mod isometric;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
    Pick,
    Line,
    Rect,
    Ellipse,
    Gradient,
    Text,
    Select,
    EllipseSelect,
    Lasso,
    Wand,
    ColorSelect,
    Move,
    Crop,
    Curve,
    PolygonSelect,
    PaintSelect,
    Shade,
    IsometricBox,
    Zoom,
    Pan,
    Shape3d,
    TileProperties,
}

pub const TOOLS: [(Tool, &str, Key); 25] = [
    (Tool::Pencil, "Pencil", Key::P),
    (Tool::Eraser, "Eraser", Key::E),
    (Tool::Fill, "Bucket", Key::B),
    (Tool::Pick, "Picker", Key::I),
    (Tool::Line, "Line", Key::L),
    (Tool::Rect, "Rectangle", Key::R),
    (Tool::Ellipse, "Ellipse", Key::O),
    (Tool::Gradient, "Gradient", Key::N),
    (Tool::Text, "Text", Key::U),
    (Tool::Select, "Select", Key::M),
    (Tool::EllipseSelect, "Ellipse select", Key::Q),
    (Tool::Lasso, "Lasso", Key::S),
    (Tool::Wand, "Wand", Key::W),
    (Tool::ColorSelect, "Color select", Key::K),
    (Tool::Move, "Move", Key::V),
    (Tool::Crop, "Crop", Key::C),
    (Tool::Curve, "Curve", Key::D),
    (Tool::PolygonSelect, "Polygon select", Key::H),
    (Tool::PaintSelect, "Paint select", Key::J),
    (Tool::Shade, "Shading", Key::Y),
    (Tool::IsometricBox, "Iso box", Key::A),
    (Tool::Zoom, "Zoom", Key::Z),
    (Tool::Pan, "Pan", Key::F2),
    (Tool::Shape3d, "3D shape edit", Key::F5),
    (Tool::TileProperties, "Tile properties", Key::F6),
];

const MAX_LASSO_POINTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurveDraft {
    pub from: Point,
    pub to: Point,
    pub color: Rgba,
}

impl CurveDraft {
    pub fn edit(&self, control: Point) -> Edit {
        Edit::Draw(vec![Command::Curve {
            from: self.from,
            to: self.to,
            control,
            color: self.color,
        }])
    }
}

pub struct PolygonDraft {
    pub points: Vec<Point>,
    pub preview: Option<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRegion {
    pub origin: Point,
    pub width: u32,
    pub height: u32,
}

impl CropRegion {
    pub fn from_corners(from: Point, to: Point) -> Self {
        let origin = Point::new(from.x.min(to.x), from.y.min(to.y));
        Self {
            origin,
            width: from.x.abs_diff(to.x) + 1,
            height: from.y.abs_diff(to.y) + 1,
        }
    }

    pub fn end(&self) -> Point {
        Point::new(
            self.origin.x + self.width as i32 - 1,
            self.origin.y + self.height as i32 - 1,
        )
    }
}

impl Tool {
    pub fn continuous_tiles(self) -> bool {
        matches!(
            self,
            Self::Pencil
                | Self::Eraser
                | Self::Shade
                | Self::Line
                | Self::Rect
                | Self::Ellipse
                | Self::Gradient
                | Self::IsometricBox
        )
    }

    pub fn name(self) -> &'static str {
        TOOLS.iter().find(|row| row.0 == self).unwrap().1
    }
}

pub struct Gesture {
    pub button: PointerButton,
    pub tool: Tool,
    mirror: [bool; 2],
    anchor: Point,
    current: Point,
    color: Rgba,
    color2: Rgba,
    last: Option<Point>,
    stroke: Vec<Command>,
    path: Vec<Point>,
    brush_size: u32,
    tolerance: u8,
    shade_amount: i16,
    tile: bool,
    tile_origin: Point,
    paint: Option<Selection>,
    structured: Option<crate::structured::Stroke>,
}

impl Gesture {
    pub fn update(&mut self, point: Option<Point>) {
        let point = point
            .map(|point| Point::new(point.x - self.tile_origin.x, point.y - self.tile_origin.y));
        if let Some(point) = point {
            self.current = point;
            if let Some(stroke) = &mut self.structured {
                stroke.update(self.last.unwrap_or(point), point);
                self.last = Some(point);
                return;
            }
            if matches!(self.tool, Tool::Pencil | Tool::Eraser | Tool::Shade)
                && self.last != Some(point)
                && self.stroke.len() <= MAX_COMMANDS_PER_BATCH
            {
                let (from, to) = (self.last.unwrap_or(point), point);
                self.stroke.push(if self.tool == Tool::Shade {
                    Command::Shade {
                        from,
                        to,
                        size: self.brush_size,
                        amount: self.shade_amount,
                    }
                } else if self.brush_size <= 1 {
                    Command::Line {
                        from,
                        to,
                        color: self.color,
                    }
                } else {
                    Command::Brush {
                        from,
                        to,
                        color: self.color,
                        size: self.brush_size,
                    }
                });
            }
            if self.tool == Tool::Lasso
                && self.path.last() != Some(&point)
                && self.path.len() < MAX_LASSO_POINTS
            {
                self.path.push(point);
            }
            if self.tool == Tool::PaintSelect && self.last != Some(point) {
                let (from, to) = (self.last.unwrap_or(point), point);
                if let Ok(stamp) = Selection::brush(from, to, self.brush_size) {
                    self.paint = Some(match self.paint.take() {
                        Some(mask) => mask.combine(&stamp, Combine::Add).unwrap_or(stamp),
                        None => stamp,
                    });
                }
            }
        }
        self.last = point;
    }

    pub fn marquee(&self) -> Option<Selection> {
        match self.tool {
            Tool::Select => {
                Some(Selection::rectangle(self.anchor, self.current).expect("canvas bounds"))
            }
            Tool::EllipseSelect => Selection::ellipse(self.anchor, self.current).ok(),
            Tool::Lasso => Selection::lasso(&self.path).ok(),
            Tool::PaintSelect => self.paint.clone(),
            _ => None,
        }
    }

    pub fn crop_region(&self) -> Option<CropRegion> {
        (self.tool == Tool::Crop).then(|| CropRegion::from_corners(self.anchor, self.current))
    }

    pub fn edit(&self, document: &Document) -> Option<Edit> {
        if let Some(stroke) = &self.structured {
            return stroke.edit(document, self.anchor, self.current);
        }
        let (from, to, color, filled) = (self.anchor, self.current, self.color, document.filled);
        let commands = match self.tool {
            Tool::Select
            | Tool::EllipseSelect
            | Tool::Lasso
            | Tool::Wand
            | Tool::ColorSelect
            | Tool::PolygonSelect
            | Tool::PaintSelect
            | Tool::Pick
            | Tool::Text
            | Tool::Crop
            | Tool::Zoom
            | Tool::Pan
            | Tool::Shape3d
            | Tool::TileProperties
            | Tool::Curve => {
                return None;
            }
            Tool::Move => {
                if from == to {
                    return None;
                }
                return Some(Edit::Transform(Transform::Move(Point::new(
                    to.x - from.x,
                    to.y - from.y,
                ))));
            }
            Tool::Line => vec![Command::Line { from, to, color }],
            Tool::Rect => vec![Command::Rectangle {
                from,
                to,
                color,
                filled,
            }],
            Tool::Ellipse => vec![Command::Ellipse {
                from,
                to,
                color,
                filled,
            }],
            Tool::Fill => vec![Command::Fill {
                at: from,
                color,
                tolerance: self.tolerance,
            }],
            Tool::Gradient => vec![Command::Gradient {
                from,
                to,
                start: color,
                end: self.color2,
                dither: document.dither,
            }],
            Tool::IsometricBox => isometric::commands(
                from,
                to,
                color,
                filled,
                document.iso_depth,
                document.iso_shading,
            ),
            Tool::Pencil | Tool::Eraser | Tool::Shade => self.stroke.clone(),
        };
        let commands = mirror(commands, document.size, self.mirror);
        Some(if self.tile {
            Edit::DrawTiled(commands)
        } else {
            Edit::Draw(commands)
        })
    }
}

fn mirror(mut commands: Vec<Command>, size: [u32; 2], axes: [bool; 2]) -> Vec<Command> {
    let count = commands.len();
    for [x, y] in [[axes[0], false], [false, axes[1]], [axes[0] && axes[1]; 2]] {
        if !x && !y {
            continue;
        }
        let reflect = |p: Point| {
            Point::new(
                if x { size[0] as i32 - 1 - p.x } else { p.x },
                if y { size[1] as i32 - 1 - p.y } else { p.y },
            )
        };
        for index in 0..count {
            if commands.len() > MAX_COMMANDS_PER_BATCH {
                return commands;
            }
            match commands[index] {
                Command::Line { from, to, color } => line_points(from, to, |p| {
                    let at = reflect(p);
                    commands.push(Command::Line {
                        from: at,
                        to: at,
                        color,
                    });
                }),
                Command::Brush {
                    from,
                    to,
                    color,
                    size,
                } => commands.push(Command::Brush {
                    from: reflect(from),
                    to: reflect(to),
                    color,
                    size,
                }),
                Command::Shade {
                    from,
                    to,
                    size,
                    amount,
                } => {
                    // An even stamp extends one pixel farther toward the negative
                    // axis, so reflect its footprint rather than only its center.
                    let reflect_stamp = |point| {
                        let mut point = reflect(point);
                        if size.is_multiple_of(2) {
                            point.x += i32::from(x);
                            point.y += i32::from(y);
                        }
                        point
                    };
                    commands.push(Command::Shade {
                        from: reflect_stamp(from),
                        to: reflect_stamp(to),
                        size,
                        amount,
                    });
                }
                Command::Rectangle {
                    from,
                    to,
                    color,
                    filled,
                } => commands.push(Command::Rectangle {
                    from: reflect(from),
                    to: reflect(to),
                    color,
                    filled,
                }),
                Command::Ellipse {
                    from,
                    to,
                    color,
                    filled,
                } => commands.push(Command::Ellipse {
                    from: reflect(from),
                    to: reflect(to),
                    color,
                    filled,
                }),
                Command::Fill {
                    at,
                    color,
                    tolerance,
                } => commands.push(Command::Fill {
                    at: reflect(at),
                    color,
                    tolerance,
                }),
                Command::Gradient {
                    from,
                    to,
                    start,
                    end,
                    dither,
                } => commands.push(Command::Gradient {
                    from: reflect(from),
                    to: reflect(to),
                    start,
                    end,
                    dither,
                }),
                Command::Curve {
                    from,
                    to,
                    control,
                    color,
                } => commands.push(Command::Curve {
                    from: reflect(from),
                    to: reflect(to),
                    control: reflect(control),
                    color,
                }),
            }
        }
    }
    commands
}

impl Document {
    pub fn begin_gesture(
        &mut self,
        button: PointerButton,
        point: Point,
        tool: Tool,
        mirror: [bool; 2],
    ) {
        self.timeline.stop();
        if tool != Tool::Crop {
            self.crop = None;
        }
        let slot = usize::from(button == PointerButton::Secondary);
        match tool {
            Tool::Pick => {
                let color = self.editor.cel().get(point).unwrap_or_default();
                self.colors.set(slot, color);
                self.status = format!(
                    "Sampled {} on {}",
                    if slot == 0 {
                        "left color"
                    } else {
                        "right color"
                    },
                    self.layer().name()
                );
                return;
            }
            Tool::Wand => {
                match self.editor.wand(point, self.tolerance) {
                    Ok(mask) => self.select(Some(mask)),
                    Err(error) => self.status = error.to_string(),
                }
                return;
            }
            Tool::ColorSelect => {
                match self.editor.color_select(point, self.tolerance) {
                    Ok(mask) => self.select(Some(mask)),
                    Err(error) => self.status = error.to_string(),
                }
                return;
            }
            Tool::Text | Tool::Zoom | Tool::Pan => {
                return;
            }
            Tool::Select
            | Tool::EllipseSelect
            | Tool::Lasso
            | Tool::Crop
            | Tool::PolygonSelect
            | Tool::PaintSelect => (),
            _ if self.layer().locked() || !self.layer().visible() => {
                self.status = "Unlock and show the active layer to edit it".into();
                return;
            }
            Tool::Move if !self.editor.selection().is_some_and(|s| s.contains(point)) => {
                self.status = "Drag inside a selection to move it".into();
                return;
            }
            _ => (),
        }
        let color = if tool == Tool::Eraser {
            [0; 4]
        } else {
            self.colors.get(slot)
        };
        let color2 = self.colors.get(1 - slot);
        let structured = self.structured_stroke(tool, button, point);
        if structured.is_none()
            && (matches!(tool, Tool::Shape3d | Tool::TileProperties)
                || (matches!(tool, Tool::Pencil | Tool::Eraser)
                    && matches!(
                        self.layer().content(),
                        pixelforge_engine::LayerContent::Tilemap(_)
                    )))
        {
            return;
        }
        let tile_origin = if structured.is_none() && self.view.tile && tool.continuous_tiles() {
            Point::new(
                point.x.div_euclid(self.size[0] as i32) * self.size[0] as i32,
                point.y.div_euclid(self.size[1] as i32) * self.size[1] as i32,
            )
        } else {
            Point::default()
        };
        let anchor = Point::new(point.x - tile_origin.x, point.y - tile_origin.y);
        let mut gesture = Gesture {
            tool,
            button,
            mirror,
            anchor,
            current: anchor,
            color,
            color2,
            last: None,
            stroke: Vec::new(),
            path: Vec::new(),
            brush_size: self.brush_size,
            tolerance: self.tolerance,
            shade_amount: i16::from(self.shade_amount) * if slot == 0 { 1 } else { -1 },
            tile: self.view.tile,
            tile_origin,
            paint: None,
            structured,
        };
        gesture.update(Some(point));
        self.gesture = Some(gesture);
        if tool == Tool::Fill {
            self.finish_gesture();
        }
    }

    pub fn finish_gesture(&mut self) {
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        if gesture
            .structured
            .as_ref()
            .is_some_and(|stroke| stroke.exceeded_limit())
        {
            self.status = "Stroke exceeds the edit limit; paint a smaller area".into();
            return;
        }
        if let Some(region) = gesture.crop_region() {
            self.crop = Some(region);
            self.status = format!(
                "Crop {}×{} at {}, {} · Enter to apply, Esc to cancel",
                region.width, region.height, region.origin.x, region.origin.y
            );
        } else if let Some(mask) = gesture.marquee() {
            self.select(Some(mask));
        } else if matches!(
            gesture.tool,
            Tool::Lasso | Tool::EllipseSelect | Tool::PaintSelect
        ) {
            self.status = "Drag a larger area to select".into();
        } else if let Some(edit) = gesture.edit(self) {
            self.apply(edit);
        }
    }
}
