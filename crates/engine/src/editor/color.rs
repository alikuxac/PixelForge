use crate::{Cel, EngineError, Point, Rgba, Selection};

pub fn adjust_hue_saturation(pixel: Rgba, hue_degrees: i32, saturation_multiplier: f32) -> Rgba {
    let r = pixel[0] as f32 / 255.0;
    let g = pixel[1] as f32 / 255.0;
    let b = pixel[2] as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let mut h = 0.0;
    let mut s = 0.0;
    let l = (max + min) / 2.0;

    if max != min {
        let d = max - min;
        s = if l < 0.5 {
            d / (max + min)
        } else {
            d / (2.0 - max - min)
        };
        h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
        if h < 0.0 {
            h += 360.0;
        }
    }

    h = (h + hue_degrees as f32).rem_euclid(360.0);
    s = (s * saturation_multiplier).clamp(0.0, 1.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;

    let (r2, g2, b2) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    let mut out = [0u8; 4];
    out[0] = ((r2 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    out[1] = ((g2 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    out[2] = ((b2 + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    out[3] = pixel[3];
    out
}

pub fn adjust_brightness_contrast(pixel: Rgba, brightness: i32, contrast: i32) -> Rgba {
    if pixel[3] == 0 {
        return pixel;
    }
    let c = (contrast.clamp(-100, 100) as f32 / 100.0).clamp(-1.0, 1.0);
    let factor = if c >= 0.0 {
        1.0 / (1.0 - c).max(1e-6)
    } else {
        1.0 + c
    };
    let shift = brightness.clamp(-100, 100) as f32 / 100.0 * 255.0;
    let mut out = [0u8; 4];
    for channel in 0..3 {
        let value = pixel[channel] as f32 + shift;
        let adjusted = (value - 127.5) * factor + 127.5;
        out[channel] = adjusted.round().clamp(0.0, 255.0) as u8;
    }
    out[3] = pixel[3];
    out
}

pub fn adjust_color_balance(pixel: Rgba, red: i32, green: i32, blue: i32) -> Rgba {
    if pixel[3] == 0 {
        return pixel;
    }
    let shift = |value: i32| (value.clamp(-100, 100) as f32 / 100.0 * 255.0).round() as i32;
    let mut out = [0u8; 4];
    for (channel, delta) in [red, green, blue].into_iter().enumerate() {
        out[channel] = (i32::from(pixel[channel]) + shift(delta)).clamp(0, 255) as u8;
    }
    out[3] = pixel[3];
    out
}

pub(super) fn map_selected(
    cel: &Cel,
    selection: Option<&Selection>,
    mut f: impl FnMut(Rgba) -> Rgba,
) -> Result<Cel, EngineError> {
    let pixels = cel.pixels();
    let width = cel.width() as usize;
    let offset_x = cel.offset().x;
    let offset_y = cel.offset().y;
    let mut new_pixels = Vec::with_capacity(pixels.len());
    for (i, &pixel) in pixels.iter().enumerate() {
        if pixel[3] == 0 {
            new_pixels.push(pixel);
            continue;
        }
        let x = offset_x + (i % width) as i32;
        let y = offset_y + (i / width) as i32;
        if selection
            .as_ref()
            .is_none_or(|mask| mask.contains(Point::new(x, y)))
        {
            new_pixels.push(f(pixel));
        } else {
            new_pixels.push(pixel);
        }
    }
    Cel::from_pixels(cel.width(), cel.height(), cel.offset(), new_pixels)
}
