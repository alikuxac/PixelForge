use crate::Document;
use eframe::egui::{Key, PointerButton};
use pixelforge_engine::{
    Command, Edit, MAX_COMMANDS_PER_BATCH, Point, Rgba, Selection, Transform, line_points,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
    Pick,
    Line,
    Rect,
    Ellipse,
    Select,
    EllipseSelect,
    Lasso,
    Wand,
    Move,
    Crop,
}

pub const TOOLS: [(Tool, &str, Key); 13] = [
    (Tool::Pencil, "Pencil", Key::P),
    (Tool::Eraser, "Eraser", Key::E),
    (Tool::Fill, "Bucket", Key::B),
    (Tool::Pick, "Picker", Key::I),
    (Tool::Line, "Line", Key::L),
    (Tool::Rect, "Rectangle", Key::R),
    (Tool::Ellipse, "Ellipse", Key::O),
    (Tool::Select, "Select", Key::M),
    (Tool::EllipseSelect, "Ellipse select", Key::Q),
    (Tool::Lasso, "Lasso", Key::S),
    (Tool::Wand, "Wand", Key::W),
    (Tool::Move, "Move", Key::V),
    (Tool::Crop, "Crop", Key::C),
];

/// Upper bound on lasso path points, so a long drag stays cheap to fill.
const MAX_LASSO_POINTS: usize = 4096;

/// An inclusive document-space rectangle the canvas will shrink to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRegion {
    pub origin: Point,
    pub width: u32,
    pub height: u32,
}

impl CropRegion {
    /// Includes both endpoints in any drag direction.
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
    pub fn name(self) -> &'static str {
        TOOLS.iter().find(|row| row.0 == self).unwrap().1
    }
}

/// Freeze the tool and color until the initiating button is released.
pub struct Gesture {
    pub button: PointerButton,
    pub tool: Tool,
    mirror: [bool; 2],
    anchor: Point,
    current: Point,
    color: Rgba,
    last: Option<Point>,
    stroke: Vec<Command>,
    path: Vec<Point>,
    /// When set, drawing commands wrap across canvas edges.
    tile: bool,
}

impl Gesture {
    pub fn update(&mut self, point: Option<Point>) {
        if let Some(point) = point {
            self.current = point;
            if matches!(self.tool, Tool::Pencil | Tool::Eraser)
                && self.last != Some(point)
                && self.stroke.len() <= MAX_COMMANDS_PER_BATCH
            {
                self.stroke.push(Command::Line {
                    from: self.last.unwrap_or(point),
                    to: point,
                    color: self.color,
                });
            }
            if self.tool == Tool::Lasso
                && self.path.last() != Some(&point)
                && self.path.len() < MAX_LASSO_POINTS
            {
                self.path.push(point);
            }
        }
        // Leaving the canvas ends just this freehand segment.
        self.last = point;
    }

    pub fn marquee(&self) -> Option<Selection> {
        match self.tool {
            Tool::Select => {
                Some(Selection::rectangle(self.anchor, self.current).expect("canvas bounds"))
            }
            Tool::EllipseSelect => Selection::ellipse(self.anchor, self.current).ok(),
            // A click or a two-point drag has no area to fill.
            Tool::Lasso => Selection::lasso(&self.path).ok(),
            _ => None,
        }
    }

    pub fn crop_region(&self) -> Option<CropRegion> {
        (self.tool == Tool::Crop).then(|| CropRegion::from_corners(self.anchor, self.current))
    }

    pub fn edit(&self, document: &Document) -> Option<Edit> {
        let (from, to, color, filled) = (self.anchor, self.current, self.color, document.filled);
        let commands = match self.tool {
            Tool::Select
            | Tool::EllipseSelect
            | Tool::Lasso
            | Tool::Wand
            | Tool::Pick
            | Tool::Crop => {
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
            Tool::Fill => vec![Command::Fill { at: from, color }],
            Tool::Pencil | Tool::Eraser => self.stroke.clone(),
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
                // Reflect the raster itself so Bresenham tie pixels stay symmetric.
                Command::Line { from, to, color } => line_points(from, to, |p| {
                    let at = reflect(p);
                    commands.push(Command::Line {
                        from: at,
                        to: at,
                        color,
                    });
                }),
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
                Command::Fill { at, color } => commands.push(Command::Fill {
                    at: reflect(at),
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
                match self.editor.wand(point) {
                    Ok(mask) => self.select(Some(mask)),
                    Err(error) => self.status = error.to_string(),
                }
                return;
            }
            // Crop resizes the canvas for every layer, so it ignores the active
            // layer's lock or visibility.
            Tool::Select | Tool::EllipseSelect | Tool::Lasso | Tool::Crop => (),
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
        let mut gesture = Gesture {
            tool,
            button,
            mirror,
            anchor: point,
            current: point,
            color,
            last: None,
            stroke: Vec::new(),
            path: Vec::new(),
            tile: self.view.tile,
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
        if let Some(region) = gesture.crop_region() {
            self.crop = Some(region);
            self.status = format!(
                "Crop {}×{} at {}, {} · Enter to apply, Esc to cancel",
                region.width, region.height, region.origin.x, region.origin.y
            );
        } else if let Some(mask) = gesture.marquee() {
            self.select(Some(mask));
        } else if matches!(gesture.tool, Tool::Lasso | Tool::EllipseSelect) {
            self.status = "Drag a larger area to select".into();
        } else if let Some(edit) = gesture.edit(self) {
            self.apply(edit);
        }
    }
}
