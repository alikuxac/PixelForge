//! Both providers use this deliberately small vocabulary. A model can draw,
//! insert frames/layers, and transform pixels, but cannot unlock layers or
//! invoke arbitrary editor actions.
use anyhow::{Result, ensure};
use pixelforge_engine::{Command, Edit, Point, Rgba, Selection};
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
    Brush {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        size: u32,
    },
    FillTolerance {
        x: i32,
        y: i32,
        color: String,
        tolerance: u8,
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
    Gradient {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        start: String,
        end: String,
        dither: bool,
    },
    Curve {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        cx: i32,
        cy: i32,
        color: String,
    },
    Text {
        text: String,
        x: i32,
        y: i32,
        color: String,
        scale: u32,
    },
    ColorSelect {
        x: i32,
        y: i32,
        tolerance: u8,
    },
    InvertSelection {},
    Effect {
        kind: String,
        amount: u32,
        seed: u64,
    },
    ResizeCanvas {
        width: u32,
        height: u32,
        anchor: u8,
    },
    ScaleCanvas {
        factor: u32,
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
    Crop {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    CopyRegion {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        dx: i32,
        dy: i32,
    },
    SelectRect {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
    },
    SelectEllipse {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
    },
    SelectLasso {
        points: Vec<i32>,
    },
    Deselect {},
    ClearSelection {},
    BrightnessContrast {
        brightness: i32,
        contrast: i32,
    },
    ColorBalance {
        red: i32,
        green: i32,
        blue: i32,
    },
    HueSaturation {
        hue: i32,
        saturation: i32,
    },
    TiledPixel {
        x: i32,
        y: i32,
        color: String,
    },
    TiledFill {
        x: i32,
        y: i32,
        color: String,
    },
    TiledLine {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
    },
    TiledBrush {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        size: u32,
    },
    TiledRectangle {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
    },
    TiledEllipse {
        x: i32,
        y: i32,
        x2: i32,
        y2: i32,
        color: String,
        filled: bool,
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
            properties[field] = match field {
                "color" | "from" | "to" | "name" => json!({"type":"string"}),
                "start" | "end" | "text" => json!({"type":"string"}),
                "filled" | "dither" => json!({"type":"boolean"}),
                "points" => json!({"type":"array","items":{"type":"integer"}}),
                _ => json!({"type":"integer"}),
            };
        }
        closed(properties)
    }
    let items = [
        variant(&["pixel", "fill"], &["x", "y", "color"]),
        variant(&["line"], &["x", "y", "x2", "y2", "color"]),
        variant(&["brush"], &["x", "y", "x2", "y2", "color", "size"]),
        variant(&["fill_tolerance"], &["x", "y", "color", "tolerance"]),
        variant(
            &["rectangle", "ellipse"],
            &["x", "y", "x2", "y2", "color", "filled"],
        ),
        variant(&["outline"], &["color"]),
        variant(
            &["gradient"],
            &["x", "y", "x2", "y2", "start", "end", "dither"],
        ),
        variant(&["curve"], &["x", "y", "x2", "y2", "cx", "cy", "color"]),
        variant(&["text"], &["text", "x", "y", "color", "scale"]),
        variant(&["color_select"], &["x", "y", "tolerance"]),
        variant(&["invert_selection"], &[]),
        variant(&["effect"], &["kind", "amount", "seed"]),
        variant(&["resize_canvas"], &["width", "height", "anchor"]),
        variant(&["scale_canvas"], &["factor"]),
        variant(&["replace_color"], &["from", "to"]),
        variant(&["move"], &["dx", "dy"]),
        variant(&["add_layer"], &["name"]),
        variant(
            &[
                "add_frame",
                "duplicate_frame",
                "deselect",
                "clear_selection",
            ],
            &[],
        ),
        variant(&["duration"], &["ms"]),
        variant(&["crop"], &["x", "y", "width", "height"]),
        variant(&["copy_region"], &["x", "y", "x2", "y2", "dx", "dy"]),
        variant(&["select_rect", "select_ellipse"], &["x", "y", "x2", "y2"]),
        variant(&["select_lasso"], &["points"]),
        variant(&["brightness_contrast"], &["brightness", "contrast"]),
        variant(&["color_balance"], &["red", "green", "blue"]),
        variant(&["hue_saturation"], &["hue", "saturation"]),
        variant(&["tiled_pixel", "tiled_fill"], &["x", "y", "color"]),
        variant(&["tiled_line"], &["x", "y", "x2", "y2", "color"]),
        variant(&["tiled_brush"], &["x", "y", "x2", "y2", "color", "size"]),
        variant(
            &["tiled_rectangle", "tiled_ellipse"],
            &["x", "y", "x2", "y2", "color", "filled"],
        ),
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

pub(crate) fn parse(text: &str, [width_canvas, height_canvas]: [u32; 2]) -> Result<Edits> {
    let [width, height] = [width_canvas, height_canvas];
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
    // Tiled strokes may cross the canvas edge, so they accept coordinates just
    // outside it and wrap; plain strokes must stay inside the canvas.
    let tiled_point = |x: i32, y: i32| -> Result<Point> {
        let [w, h] = [width_canvas as i64, height_canvas as i64];
        ensure!(
            i64::from(x) >= -w
                && i64::from(x) <= 2 * w
                && i64::from(y) >= -h
                && i64::from(y) <= 2 * h,
            "A tiled coordinate is too far outside the canvas."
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
                    tolerance: 0,
                });
                continue;
            }
            FillTolerance {
                x,
                y,
                color: c,
                tolerance,
            } => {
                draws.push(Command::Fill {
                    at: point(x, y)?,
                    color: color(&c)?,
                    tolerance,
                });
                continue;
            }
            Brush {
                x,
                y,
                x2,
                y2,
                color: c,
                size,
            } => {
                ensure!(
                    (1..=64).contains(&size),
                    "Brush size must be between 1 and 64."
                );
                draws.push(Command::Brush {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    color: color(&c)?,
                    size,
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
            Gradient {
                x,
                y,
                x2,
                y2,
                start,
                end,
                dither,
            } => {
                draws.push(Command::Gradient {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    start: color(&start)?,
                    end: color(&end)?,
                    dither,
                });
                continue;
            }
            Curve {
                x,
                y,
                x2,
                y2,
                cx,
                cy,
                color: c,
            } => {
                draws.push(Command::Curve {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    control: point(cx, cy)?,
                    color: color(&c)?,
                });
                continue;
            }
            Text {
                text,
                x,
                y,
                color: c,
                scale,
            } => {
                ensure!(
                    !text.is_empty() && text.chars().count() <= 512,
                    "Text must be 1 to 512 characters."
                );
                ensure!(
                    (1..=16).contains(&scale),
                    "Text scale must be between 1 and 16."
                );
                Edit::Text {
                    text,
                    at: point(x, y)?,
                    color: color(&c)?,
                    scale,
                }
            }
            ColorSelect { x, y, tolerance } => Edit::ColorSelect {
                at: point(x, y)?,
                tolerance,
            },
            InvertSelection {} => Edit::InvertSelection,
            Effect { kind, amount, seed } => {
                let effect = match kind.as_str() {
                    "invert" => pixelforge_engine::Effect::Invert,
                    "desaturate" => pixelforge_engine::Effect::Desaturate,
                    "posterize" => pixelforge_engine::Effect::Posterize {
                        levels: u8::try_from(amount)
                            .map_err(|_| anyhow::anyhow!("Posterize levels out of range."))?,
                    },
                    "threshold" => pixelforge_engine::Effect::Threshold {
                        level: u8::try_from(amount)
                            .map_err(|_| anyhow::anyhow!("Threshold level out of range."))?,
                    },
                    "blur" => pixelforge_engine::Effect::Blur { radius: amount },
                    "sharpen" => pixelforge_engine::Effect::Sharpen,
                    "noise" => pixelforge_engine::Effect::Noise {
                        amount: u8::try_from(amount)
                            .map_err(|_| anyhow::anyhow!("Noise amount out of range."))?,
                        seed,
                    },
                    other => anyhow::bail!("Unknown effect: {other}"),
                };
                effect
                    .validate()
                    .map_err(|err| anyhow::anyhow!(err.to_string()))?;
                Edit::Effect(effect)
            }
            ResizeCanvas {
                width,
                height,
                anchor,
            } => Edit::ResizeCanvas {
                width,
                height,
                anchor,
            },
            ScaleCanvas { factor } => Edit::ScaleCanvas { factor },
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
            Crop {
                x,
                y,
                width,
                height,
            } => {
                ensure!(
                    x >= 0
                        && y >= 0
                        && width > 0
                        && height > 0
                        && (x as u32).saturating_add(width) <= width_canvas
                        && (y as u32).saturating_add(height) <= height_canvas,
                    "Crop rectangle is outside the canvas."
                );
                Edit::Crop {
                    origin: Point::new(x, y),
                    width,
                    height,
                }
            }
            CopyRegion {
                x,
                y,
                x2,
                y2,
                dx,
                dy,
            } => {
                let (from, to) = (point(x, y)?, point(x2, y2)?);
                let region_width = from.x.abs_diff(to.x) + 1;
                let region_height = from.y.abs_diff(to.y) + 1;
                ensure!(
                    region_width <= width_canvas && region_height <= height_canvas,
                    "Copy region exceeds canvas dimensions."
                );
                ensure!(
                    dx.unsigned_abs() <= width_canvas && dy.unsigned_abs() <= height_canvas,
                    "Copy offset exceeds canvas dimensions."
                );
                Edit::CopyRegion {
                    from: Point::new(from.x.min(to.x), from.y.min(to.y)),
                    to: Point::new(from.x.min(to.x) + dx, from.y.min(to.y) + dy),
                    width: region_width,
                    height: region_height,
                }
            }
            SelectRect { x, y, x2, y2 } => {
                let (a, b) = (point(x, y)?, point(x2, y2)?);
                Edit::SetSelection(Some(
                    Selection::rectangle(a, b).map_err(|err| anyhow::anyhow!(err.to_string()))?,
                ))
            }
            SelectEllipse { x, y, x2, y2 } => {
                let (a, b) = (point(x, y)?, point(x2, y2)?);
                Edit::SetSelection(Some(
                    Selection::ellipse(a, b).map_err(|err| anyhow::anyhow!(err.to_string()))?,
                ))
            }
            SelectLasso { points } => {
                ensure!(
                    points.len() % 2 == 0 && (6..=2048).contains(&points.len()),
                    "select_lasso needs 3 to 1024 x,y pairs."
                );
                let mut path = Vec::with_capacity(points.len() / 2);
                for pair in points.chunks_exact(2) {
                    path.push(point(pair[0], pair[1])?);
                }
                Edit::SetSelection(Some(
                    Selection::lasso(&path).map_err(|err| anyhow::anyhow!(err.to_string()))?,
                ))
            }
            Deselect {} => Edit::SetSelection(None),
            ClearSelection {} => Edit::ClearSelectionPixels,
            BrightnessContrast {
                brightness,
                contrast,
            } => {
                ensure!(
                    (-100..=100).contains(&brightness) && (-100..=100).contains(&contrast),
                    "Brightness and contrast must be between -100 and 100."
                );
                Edit::AdjustBrightnessContrast {
                    brightness,
                    contrast,
                }
            }
            ColorBalance { red, green, blue } => {
                ensure!(
                    (-100..=100).contains(&red)
                        && (-100..=100).contains(&green)
                        && (-100..=100).contains(&blue),
                    "Color balance values must be between -100 and 100."
                );
                Edit::AdjustColorBalance { red, green, blue }
            }
            HueSaturation { hue, saturation } => {
                ensure!(
                    (-180..=180).contains(&hue) && (0..=300).contains(&saturation),
                    "Hue must be -180..180 and saturation 0..300 percent."
                );
                Edit::AdjustColor {
                    hue_degrees: hue,
                    saturation_multiplier: saturation as f32 / 100.0,
                }
            }
            TiledPixel { x, y, color: c } => {
                let p = tiled_point(x, y)?;
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::DrawTiled(vec![Command::Line {
                    from: p,
                    to: p,
                    color: color(&c)?,
                }]));
                continue;
            }
            TiledFill { x, y, color: c } => {
                let at = tiled_point(x, y)?;
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::DrawTiled(vec![Command::Fill {
                    at,
                    color: color(&c)?,
                    tolerance: 0,
                }]));
                continue;
            }
            TiledLine {
                x,
                y,
                x2,
                y2,
                color: c,
            } => {
                let (from, to) = (tiled_point(x, y)?, tiled_point(x2, y2)?);
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::DrawTiled(vec![Command::Line {
                    from,
                    to,
                    color: color(&c)?,
                }]));
                continue;
            }
            TiledBrush {
                x,
                y,
                x2,
                y2,
                color: c,
                size,
            } => {
                ensure!(
                    (1..=64).contains(&size),
                    "Brush size must be between 1 and 64."
                );
                let (from, to) = (tiled_point(x, y)?, tiled_point(x2, y2)?);
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::DrawTiled(vec![Command::Brush {
                    from,
                    to,
                    color: color(&c)?,
                    size,
                }]));
                continue;
            }
            TiledRectangle {
                x,
                y,
                x2,
                y2,
                color: c,
                filled,
            } => {
                let (from, to) = (tiled_point(x, y)?, tiled_point(x2, y2)?);
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::DrawTiled(vec![Command::Rectangle {
                    from,
                    to,
                    color: color(&c)?,
                    filled,
                }]));
                continue;
            }
            TiledEllipse {
                x,
                y,
                x2,
                y2,
                color: c,
                filled,
            } => {
                let (from, to) = (tiled_point(x, y)?, tiled_point(x2, y2)?);
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::DrawTiled(vec![Command::Ellipse {
                    from,
                    to,
                    color: color(&c)?,
                    filled,
                }]));
                continue;
            }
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
