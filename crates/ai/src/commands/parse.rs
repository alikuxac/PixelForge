use super::operation::{Operation, Response};
use anyhow::{Result, ensure};
use pixelforge_engine::{Command, Edit, Point, Rgba, Selection};

const MAX_COMMANDS: usize = 2048;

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
            Shade {
                x,
                y,
                x2,
                y2,
                size,
                amount,
            } => {
                ensure!(
                    (1..=64).contains(&size),
                    "Brush size must be between 1 and 64."
                );
                ensure!(
                    (-100..=100).contains(&amount),
                    "Shading must be between -100 and 100 percent."
                );
                draws.push(Command::Shade {
                    from: point(x, y)?,
                    to: point(x2, y2)?,
                    size,
                    amount,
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
            AddScene3dLayer { name } => {
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::AddScene3dLayer);
                Edit::RenameLayer(name)
            }
            AddTilemapLayer {
                name,
                tile_width,
                tile_height,
            } => {
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                edits.push(Edit::AddTilemapLayer {
                    tile_size: [tile_width, tile_height],
                });
                Edit::RenameLayer(name)
            }
            ConvertToTilemap {
                tile_width,
                tile_height,
            } => Edit::ConvertToTilemap {
                tile_size: [tile_width, tile_height],
            },
            RasterizeLayer {} => Edit::RasterizeLayer,
            SetScene3d { scene } => Edit::SetScene3d(scene),
            SetTilemap { tilemap } => Edit::SetTilemap(tilemap),
            PaintTileTerrain { samples, terrain } => Edit::PaintTileTerrain { samples, terrain },
            PaintTileCells { cells, tile } => Edit::PaintTileCells { cells, tile },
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
            TiledShade {
                x,
                y,
                x2,
                y2,
                size,
                amount,
            } => {
                ensure!(
                    (1..=64).contains(&size),
                    "Brush size must be between 1 and 64."
                );
                ensure!(
                    (-100..=100).contains(&amount),
                    "Shading must be between -100 and 100 percent."
                );
                let command = Command::Shade {
                    from: tiled_point(x, y)?,
                    to: tiled_point(x2, y2)?,
                    size,
                    amount,
                };
                if !draws.is_empty() {
                    edits.push(Edit::Draw(std::mem::take(&mut draws)));
                }
                if let Some(Edit::DrawTiled(commands)) = edits.last_mut()
                    && commands.last().is_some_and(|last| {
                        matches!(last, Command::Shade { size: previous_size, amount: previous_amount, .. }
                            if *previous_size == size && *previous_amount == amount)
                    })
                {
                    commands.push(command);
                } else {
                    edits.push(Edit::DrawTiled(vec![command]));
                }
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
