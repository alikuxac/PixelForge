//! Both providers use this deliberately small vocabulary. A model can draw,
//! insert frames/layers, and transform pixels, but cannot unlock layers or
//! invoke arbitrary editor actions.
use anyhow::{Result, ensure};
use pixelforge_engine::{Command, Edit, Point, Rgba};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_COMMANDS: usize = 2048;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    summary: String,
    commands: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Pixel {
        x: i32,
        y: i32,
        color: String,
    },
    Fill {
        x: i32,
        y: i32,
        color: String,
    },
    Line {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
    },
    Rectangle {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
    Ellipse {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
    Outline {
        color: String,
    },
    ReplaceColor {
        from: String,
        to: String,
    },
    Move {
        dx: i32,
        dy: i32,
    },
    AddLayer {
        name: String,
    },
    AddFrame {},
    DuplicateFrame {},
    Duration {
        ms: u32,
    },
}

/// Strict Structured Outputs requires a closed object with every field required
/// at each level. Group operations with the same fields into one alternative.
pub fn edit_schema() -> Value {
    fn closed(properties: Value) -> Value {
        let required: Vec<_> = properties.as_object().unwrap().keys().collect();
        json!({"type":"object", "properties":properties, "required":required, "additionalProperties":false})
    }
    fn variant(ops: &[&str], fields: &[&str]) -> Value {
        let mut properties = json!({"op":{"type":"string","enum":ops}});
        for &field in fields {
            let kind = match field {
                "color" | "from" | "to" | "name" => "string",
                "filled" => "boolean",
                _ => "integer",
            };
            properties[field] = json!({"type":kind});
        }
        closed(properties)
    }
    let items = [
        variant(&["pixel", "fill"], &["x", "y", "color"]),
        variant(&["line"], &["x", "y", "x2", "y2", "color"]),
        variant(
            &["rectangle", "ellipse"],
            &["x", "y", "x2", "y2", "color", "filled"],
        ),
        variant(&["outline"], &["color"]),
        variant(&["replace_color"], &["from", "to"]),
        variant(&["move"], &["dx", "dy"]),
        variant(&["add_layer"], &["name"]),
        variant(&["add_frame", "duplicate_frame"], &[]),
        variant(&["duration"], &["ms"]),
    ];
    closed(
        json!({"summary":{"type":"string"}, "commands":{"type":"array","items":{"anyOf":items}}}),
    )
}

fn color(text: &str) -> Result<Rgba> {
    let hex = text.strip_prefix('#').unwrap_or_default();
    ensure!(
        matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid color. Use #RRGGBB or #RRGGBBAA."
    );
    let mut rgba = [255; 4];
    for (i, channel) in rgba.iter_mut().take(hex.len() / 2).enumerate() {
        *channel = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)?;
    }
    Ok(rgba)
}

pub(crate) struct Edits {
    pub summary: String,
    pub commands: Vec<Edit>,
    pub count: usize,
}

pub(crate) fn parse(text: &str, [width, height]: [u32; 2]) -> Result<Edits> {
    ensure!(text.len() <= 512 * 1024, "The edit response is too large.");
    // Serde also supports positional struct arrays. The wire schema only allows objects.
    ensure!(
        text.trim_start().starts_with('{'),
        "Expected an edit object."
    );
    let response: Response = serde_json::from_str(text).map_err(|err| {
        anyhow::anyhow!(
            "Invalid edit JSON at line {}, column {}.",
            err.line(),
            err.column()
        )
    })?;
    let summary = response.summary.trim();
    ensure!(
        !summary.is_empty() && summary.chars().count() <= 512,
        "Expected a short description of the edits."
    );
    let count = response.commands.len();
    ensure!(
        (1..=MAX_COMMANDS).contains(&count),
        "Expected 1 to {MAX_COMMANDS} commands."
    );
    let point = |x: i32, y: i32| -> Result<Point> {
        ensure!(
            (x as u32) < width && (y as u32) < height,
            "A drawing coordinate is outside the canvas."
        );
        Ok(Point::new(x, y))
    };
    // Group consecutive strokes so even detailed sprites only copy their cel once.
    let mut edits = Vec::new();
    let mut draws = Vec::new();
    for op in response.commands {
        use Operation::*;
        let edit = match op {
            Pixel { x, y, color: c } => {
                let p = point(x, y)?;
                draws.push(Command::Line {
                    from: p,
                    to: p,
                    color: color(&c)?,
                });
                continue;
            }
            Fill { x, y, color: c } => {
                draws.push(Command::Fill {
                    at: point(x, y)?,
                    color: color(&c)?,
                });
                continue;
            }
            Line {
                x,
                y,
                x2,
                y2,
                color: c,
            } => {
                draws.push(Command::Line {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    color: color(&c)?,
                });
                continue;
            }
            Rectangle {
                x,
                y,
                x2,
                y2,
                color: c,
                filled,
            } => {
                draws.push(Command::Rectangle {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    color: color(&c)?,
                    filled,
                });
                continue;
            }
            Ellipse {
                x,
                y,
                x2,
                y2,
                color: c,
                filled,
            } => {
                draws.push(Command::Ellipse {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    color: color(&c)?,
                    filled,
                });
                continue;
            }
            Outline { color: c } => Edit::Outline(color(&c)?),
            ReplaceColor { from, to } => Edit::ReplaceColor {
                from: color(&from)?,
                to: color(&to)?,
            },
            Move { dx, dy } => {
                ensure!(
                    dx.unsigned_abs() <= width && dy.unsigned_abs() <= height,
                    "Move exceeds canvas dimensions."
                );
                Edit::MovePixels(Point::new(dx, dy))
            }
            AddLayer { name } => {
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::AddLayer);
                Edit::RenameLayer(name)
            }
            AddFrame {} => Edit::AddFrame,
            DuplicateFrame {} => Edit::DuplicateFrame,
            Duration { ms } => Edit::SetDuration(ms),
        };
        if !draws.is_empty() {
            edits.push(Edit::Draw(std::mem::take(&mut draws)));
        }
        edits.push(edit);
    }
    if !draws.is_empty() {
        edits.push(Edit::Draw(draws));
    }
    Ok(Edits {
        summary: summary.into(),
        commands: edits,
        count,
    })
}
