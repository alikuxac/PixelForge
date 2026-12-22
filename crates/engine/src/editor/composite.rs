use super::Layer;
use crate::{BlendMode, Cel, EngineError, Point, Rgba};

pub(super) fn composite_layers(layers: &[Layer], width: u32, height: u32) -> Cel {
    let mut output =
        Cel::new(width, height, Point::default()).expect("validated canvas dimensions");
    let mut clip: Option<Vec<u8>> = None;
    for layer in layers {
        if layer.clipped() {
            if let Some(mask) = &clip {
                blend_layer_clipped(&mut output, layer, mask);
            }
            continue;
        }
        blend_layer(&mut output, layer);
        clip = Some(layer_alpha(layer, width, height));
    }
    output
}

fn layer_alpha(layer: &Layer, width: u32, height: u32) -> Vec<u8> {
    if !layer.visible() {
        return vec![0u8; width as usize * height as usize];
    }
    cel_alpha_at(layer.cel(), Point::default(), width, height)
}

fn cel_alpha_at(cel: &Cel, origin: Point, width: u32, height: u32) -> Vec<u8> {
    let mut alpha = vec![0u8; width as usize * height as usize];
    let dx = i64::from(cel.offset.x) - i64::from(origin.x);
    let dy = i64::from(cel.offset.y) - i64::from(origin.y);
    let x0 = dx.max(0);
    let x1 = (dx + i64::from(cel.width)).min(i64::from(width));
    let y0 = dy.max(0);
    let y1 = (dy + i64::from(cel.height)).min(i64::from(height));
    if x1 <= x0 || y1 <= y0 {
        return alpha;
    }
    for y in y0..y1 {
        let src = (y - dy) as usize * cel.width as usize + (x0 - dx) as usize;
        let dst = y as usize * width as usize + x0 as usize;
        for (out, pixel) in alpha[dst..dst + (x1 - x0) as usize]
            .iter_mut()
            .zip(&cel.pixels[src..src + (x1 - x0) as usize])
        {
            *out = pixel[3];
        }
    }
    alpha
}

fn blend_layer_clipped(output: &mut Cel, layer: &Layer, mask: &[u8]) {
    let opacity = layer.combined_opacity();
    if !layer.visible() || opacity == 0 {
        return;
    }
    let mode = layer.blend_mode();
    let input = layer.cel();
    let dx = i64::from(input.offset.x) - i64::from(output.offset.x);
    let dy = i64::from(input.offset.y) - i64::from(output.offset.y);
    let x0 = dx.max(0);
    let x1 = (dx + i64::from(input.width)).min(i64::from(output.width));
    let y0 = dy.max(0);
    let y1 = (dy + i64::from(input.height)).min(i64::from(output.height));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let len = (x1 - x0) as usize;
    for y in y0..y1 {
        let start = (y - dy) as usize * input.width as usize + (x0 - dx) as usize;
        let dest = y as usize * output.width as usize + x0 as usize;
        let mask_start = y as usize * output.width as usize + x0 as usize;
        let row = &mut output.pixels[dest..dest + len];
        let mask_row = &mask[mask_start..mask_start + len];
        for ((dst, src), &clip) in row
            .iter_mut()
            .zip(&input.pixels[start..start + len])
            .zip(mask_row)
        {
            if clip == 0 {
                continue;
            }
            let mut pixel = *src;
            pixel[3] = ((u16::from(pixel[3]) * u16::from(clip) + 127) / 255) as u8;
            *dst = blend_pixel(*dst, pixel, opacity, mode);
        }
    }
}

fn blend_layer(output: &mut Cel, layer: &Layer) {
    let opacity = layer.combined_opacity();
    if !layer.visible() || opacity == 0 {
        return;
    }
    let mode = layer.blend_mode();
    let input = layer.cel();
    let dx = i64::from(input.offset.x) - i64::from(output.offset.x);
    let dy = i64::from(input.offset.y) - i64::from(output.offset.y);
    let x0 = dx.max(0);
    let x1 = (dx + i64::from(input.width)).min(i64::from(output.width));
    let y0 = dy.max(0);
    let y1 = (dy + i64::from(input.height)).min(i64::from(output.height));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let len = (x1 - x0) as usize;
    for y in y0..y1 {
        let start = (y - dy) as usize * input.width as usize + (x0 - dx) as usize;
        let dest = y as usize * output.width as usize + x0 as usize;
        let row = &mut output.pixels[dest..dest + len];
        for (dst, src) in row.iter_mut().zip(&input.pixels[start..start + len]) {
            *dst = blend_pixel(*dst, *src, opacity, mode);
        }
    }
}

fn blend_channel(backdrop: u8, source: u8, mode: BlendMode) -> u32 {
    let cb = u32::from(backdrop);
    let cs = u32::from(source);
    match mode {
        BlendMode::Normal => cs,
        BlendMode::Multiply => cb * cs / 255,
        BlendMode::Screen => 255 - (255 - cb) * (255 - cs) / 255,
        BlendMode::Overlay => {
            if cb < 128 {
                2 * cb * cs / 255
            } else {
                255 - 2 * (255 - cb) * (255 - cs) / 255
            }
        }
        BlendMode::Darken => cb.min(cs),
        BlendMode::Lighten => cb.max(cs),
        BlendMode::ColorDodge => {
            if cs == 255 {
                255
            } else {
                (cb * 255 / (255 - cs)).min(255)
            }
        }
        BlendMode::ColorBurn => {
            if cs == 0 {
                0
            } else {
                255 - ((255 - cb) * 255 / cs).min(255)
            }
        }
        BlendMode::Difference => cb.abs_diff(cs),
        BlendMode::Exclusion => cb + cs - 2 * cb * cs / 255,
    }
}

pub fn blend_pixel(destination: Rgba, mut source: Rgba, opacity: u8, mode: BlendMode) -> Rgba {
    source[3] = ((u16::from(source[3]) * u16::from(opacity) + 127) / 255) as u8;
    let sa = u32::from(source[3]);
    if sa == 0 {
        return destination;
    }
    if mode == BlendMode::Normal {
        return source_over(destination, source, 255);
    }
    let da = u32::from(destination[3]);
    let inverse = 255 - sa;
    let alpha_numerator = sa * 255 + da * inverse;
    let out_alpha = (alpha_numerator + 127) / 255;
    let mut output = [0; 4];
    for channel in 0..3 {
        let cs = u32::from(source[channel]);
        let cb = u32::from(destination[channel]);
        let blended = blend_channel(destination[channel], source[channel], mode);
        let numerator = sa * (255 - da) * cs + sa * da * blended + inverse * da * cb;
        output[channel] = ((numerator + alpha_numerator / 2) / alpha_numerator).min(255) as u8;
    }
    output[3] = out_alpha as u8;
    output
}

pub fn source_over(destination: Rgba, mut source: Rgba, opacity: u8) -> Rgba {
    source[3] = ((u16::from(source[3]) * u16::from(opacity) + 127) / 255) as u8;
    let sa = u32::from(source[3]);
    let da = u32::from(destination[3]);
    if sa == 0 {
        return destination;
    }
    let inverse = 255 - sa;
    let alpha_numerator = sa * 255 + da * inverse;
    let out_alpha = (alpha_numerator + 127) / 255;
    if sa == 255 || da == 0 {
        return source;
    }
    let mut output = [0; 4];
    for channel in 0..3 {
        let numerator =
            u32::from(source[channel]) * sa * 255 + u32::from(destination[channel]) * da * inverse;
        output[channel] = ((numerator + alpha_numerator / 2) / alpha_numerator).min(255) as u8;
    }
    output[3] = out_alpha as u8;
    output
}

pub(super) fn merge_cels(bottom: &Layer, top: &Layer) -> Result<Cel, EngineError> {
    let end = |cel: &Cel| {
        Point::new(
            cel.offset.x + (cel.width - 1) as i32,
            cel.offset.y + (cel.height - 1) as i32,
        )
    };
    let (a, b) = (bottom.cel(), top.cel());
    let origin = Point::new(a.offset.x.min(b.offset.x), a.offset.y.min(b.offset.y));
    let width = origin
        .x
        .abs_diff(end(a).x.max(end(b).x))
        .checked_add(1)
        .ok_or(EngineError::InvalidTransform)?;
    let height = origin
        .y
        .abs_diff(end(a).y.max(end(b).y))
        .checked_add(1)
        .ok_or(EngineError::InvalidTransform)?;
    let mut merged = Cel::new(width, height, origin)?;
    blend_layer(&mut merged, bottom);
    if top.clipped() {
        let mask = cel_alpha_at(bottom.cel(), origin, width, height);
        blend_layer_clipped(&mut merged, top, &mask);
    } else {
        blend_layer(&mut merged, top);
    }
    Ok(merged)
}
