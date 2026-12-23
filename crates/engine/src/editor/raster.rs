use super::{Layer, RasterWork, validate_command_count};
use crate::render::render_commands;
use crate::{Cel, Command, EngineError, Point, Selection};

pub(super) fn render_batch(
    layer: &Layer,
    commands: &[Command],
    selection: Option<&Selection>,
    canvas: [u32; 2],
    work: &mut RasterWork,
) -> Result<Cel, EngineError> {
    if layer.locked() {
        return Err(EngineError::LockedLayer);
    }
    if !layer.visible() {
        return Err(EngineError::HiddenLayer);
    }
    if !layer.content.is_raster() {
        return Err(EngineError::WrongLayerType);
    }
    validate_command_count(commands.len())?;
    let cel = layer.cel();

    let mut expand = false;
    for command in commands {
        expand |= command.needs_expansion(cel, canvas)?;
    }
    let mut result = if expand {
        cel.expanded_to_canvas(canvas)?
    } else {
        cel.clone()
    };
    let visits = commands.iter().fold(0_u64, |sum, command| {
        sum.saturating_add(command.estimated_work(&result))
    });
    work.charge(visits.max(result.pixels.len() as u64))?;
    render_commands(&mut result, commands, selection, false, canvas);
    if expand
        && result.pixels.iter().enumerate().all(|(i, &pixel)| {
            pixel == [0; 4]
                || cel
                    .index_of(Point::new(
                        result.offset.x + (i % result.width as usize) as i32,
                        result.offset.y + (i / result.width as usize) as i32,
                    ))
                    .is_some()
        })
    {
        let start = result
            .index_of(cel.offset)
            .expect("expanded cel covers original bounds");
        let mut cropped = cel.clone();
        for (y, row) in cropped
            .pixels
            .chunks_exact_mut(cel.width as usize)
            .enumerate()
        {
            let base = start + y * result.width as usize;
            row.copy_from_slice(&result.pixels[base..base + row.len()]);
        }
        return Ok(cropped);
    }
    Ok(result)
}

pub(super) fn render_tiled_batch(
    layer: &Layer,
    commands: &[Command],
    selection: Option<&Selection>,
    canvas: [u32; 2],
    work: &mut RasterWork,
) -> Result<Cel, EngineError> {
    if layer.locked() {
        return Err(EngineError::LockedLayer);
    }
    if !layer.visible() {
        return Err(EngineError::HiddenLayer);
    }
    if !layer.content.is_raster() {
        return Err(EngineError::WrongLayerType);
    }
    validate_command_count(commands.len())?;
    for command in commands {
        command.validate()?;
    }
    let cel = layer.cel();
    let [width, height] = canvas;
    let mut surface = Cel::new(width, height, Point::default())?;
    for y in 0..height {
        for x in 0..width {
            let point = Point::new(x as i32, y as i32);
            if let Some(pixel) = cel.get(point) {
                surface.pixels[(y * width + x) as usize] = pixel;
            }
        }
    }
    let visits = commands.iter().fold(0_u64, |sum, command| {
        sum.saturating_add(command.estimated_work(&surface))
    });
    work.charge(visits.max(surface.pixels.len() as u64))?;
    render_commands(&mut surface, commands, selection, true, canvas);
    let mut result = cel.expanded_to_canvas(canvas)?;
    let start = result
        .index_of(Point::default())
        .expect("expanded cel covers the canvas");
    for y in 0..height as usize {
        let row = start + y * result.width as usize;
        let source = y * width as usize;
        result.pixels[row..row + width as usize]
            .copy_from_slice(&surface.pixels[source..source + width as usize]);
    }
    Ok(result)
}
