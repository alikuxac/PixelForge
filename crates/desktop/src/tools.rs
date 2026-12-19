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
    Wand,
    Move,
}

pub const TOOLS: [(Tool, &str, Key); 10] = [
    (Tool::Pencil, "Pencil", Key::P),
    (Tool::Eraser, "Eraser", Key::E),
    (Tool::Fill, "Bucket", Key::B),
    (Tool::Pick, "Picker", Key::I),
    (Tool::Line, "Line", Key::L),
    (Tool::Rect, "Rectangle", Key::R),
    (Tool::Ellipse, "Ellipse", Key::O),
    (Tool::Select, "Select", Key::M),
    (Tool::Wand, "Wand", Key::W),
    (Tool::Move, "Move", Key::V),
];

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
        }
        // Leaving the canvas ends just this freehand segment.
        self.last = point;
    }

    pub fn marquee(&self) -> Option<Selection> {
        (self.tool == Tool::Select)
            .then(|| Selection::rectangle(self.anchor, self.current).expect("canvas bounds"))
    }

    pub fn edit(&self, document: &Document) -> Option<Edit> {
        let (from, to, color, filled) = (self.anchor, self.current, self.color, document.filled);
        let commands = match self.tool {
            Tool::Select | Tool::Wand | Tool::Pick => return None,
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
        Some(Edit::Draw(mirror(commands, document.size, self.mirror)))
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
            Tool::Select => (),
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
        if let Some(mask) = gesture.marquee() {
            self.select(Some(mask));
        } else if let Some(edit) = gesture.edit(self) {
            self.apply(edit);
        }
    }
}
