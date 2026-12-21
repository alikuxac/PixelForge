//! Whole-cel image effects. Every effect reads the original pixels and writes
//! a new buffer, so neighbours never see a half-applied result.

use super::{Cel, EngineError, Point, Rgba, Selection};

/// A whole-cel image effect applied to the active cel, clipped to any selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Effect {
    /// Swap red and blue channels, keeping alpha.
    Invert,
    /// Drop color to luminance, keeping alpha.
    Desaturate,
    /// Reduce each channel to `levels` evenly spaced steps (2..=8).
    Posterize { levels: u8 },
    /// Turn every pixel black or white around `level` (0..=255) by luminance.
    Threshold { level: u8 },
    /// Box blur with the given radius in pixels (1..=32).
    Blur { radius: u32 },
    /// 3x3 unsharp kernel: centre 5, four neighbours -1.
    Sharpen,
    /// Add deterministic monochrome noise of `amount` (1..=128) to RGB.
    Noise { amount: u8, seed: u64 },
}

impl Effect {
    /// True when the effect only looks at each pixel on its own.
    fn is_pointwise(self) -> bool {
        !matches!(self, Self::Blur { .. } | Self::Sharpen)
    }

    /// Reject out-of-range parameters before any pixel work.
    pub fn validate(self) -> Result<(), EngineError> {
        match self {
            Self::Posterize { levels } if !(2..=8).contains(&levels) => {
                Err(EngineError::InvalidEffect)
            }
            Self::Blur { radius } if !(1..=32).contains(&radius) => Err(EngineError::InvalidEffect),
            Self::Noise { amount, .. } if !(1..=128).contains(&amount) => {
                Err(EngineError::InvalidEffect)
            }
            _ => Ok(()),
        }
    }
}

/// Apply `effect` to `cel`, clipped to `selection` when present.
pub(super) fn apply(
    cel: &Cel,
    effect: Effect,
    selection: Option<&Selection>,
) -> Result<Cel, EngineError> {
    effect.validate()?;
    let width = cel.width as usize;
    let height = cel.height as usize;
    let pixels = cel.pixels();
    let mut out = pixels.to_vec();
    let selected = |index: usize| -> bool {
        selection.is_none_or(|mask| {
            let point = Point::new(
                cel.offset.x + (index % width) as i32,
                cel.offset.y + (index / width) as i32,
            );
            mask.contains(point)
        })
    };
    if effect.is_pointwise() {
        for (i, pixel) in pixels.iter().enumerate() {
            if selected(i) {
                out[i] = pointwise(*pixel, effect, i);
            }
        }
        return Cel::from_pixels(cel.width, cel.height, cel.offset, out);
    }
    // Neighbourhood effects read the original buffer, never the output.
    let source = premultiplied(pixels);
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if !selected(i) {
                continue;
            }
            out[i] = match effect {
                Effect::Blur { radius } => {
                    blur_pixel(&source, width, height, x, y, radius as usize)
                }
                Effect::Sharpen => sharpen_pixel(&source, width, height, x, y),
                _ => unreachable!("pointwise effects returned above"),
            };
        }
    }
    Cel::from_pixels(cel.width, cel.height, cel.offset, out)
}

fn pointwise(pixel: Rgba, effect: Effect, index: usize) -> Rgba {
    if pixel[3] == 0 {
        return pixel;
    }
    let [r, g, b, a] = pixel;
    match effect {
        Effect::Invert => [255 - r, 255 - g, 255 - b, a],
        Effect::Desaturate => {
            let l = luminance(r, g, b);
            [l, l, l, a]
        }
        Effect::Posterize { levels } => {
            let steps = u32::from(levels.max(2)) - 1;
            let quantize = |v: u8| ((u32::from(v) * steps + 127) / 255 * 255 / steps) as u8;
            [quantize(r), quantize(g), quantize(b), a]
        }
        Effect::Threshold { level } => {
            let l = luminance(r, g, b);
            let v = if l >= level { 255 } else { 0 };
            [v, v, v, a]
        }
        Effect::Noise { amount, seed } => {
            // A small xorshift keeps noise deterministic for a given seed.
            let mut state = seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let delta = (state % (u64::from(amount) * 2 + 1)) as i32 - i32::from(amount);
            let add = |v: u8| (i32::from(v) + delta).clamp(0, 255) as u8;
            [add(r), add(g), add(b), a]
        }
        Effect::Blur { .. } | Effect::Sharpen => pixel,
    }
}

fn luminance(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000) as u8
}

/// Premultiply RGB by alpha so averaging does not drag hidden color into view.
/// Channels hold `value * alpha`; alpha holds the plain alpha.
fn premultiplied(pixels: &[Rgba]) -> Vec<[u32; 4]> {
    pixels
        .iter()
        .map(|p| {
            let a = u32::from(p[3]);
            [
                u32::from(p[0]) * a,
                u32::from(p[1]) * a,
                u32::from(p[2]) * a,
                a,
            ]
        })
        .collect()
}

fn unpremultiply(sum: [u32; 4], count: u32) -> Rgba {
    // `sum` holds premultiplied channels summed over `count` pixels, so the
    // averaged color is sum[c] / sum[alpha] and the averaged alpha is
    // sum[alpha] / count.
    let alpha_sum = sum[3];
    let alpha = alpha_sum / count;
    if alpha == 0 {
        return [0; 4];
    }
    let channel = |v: u32| (v / alpha_sum).min(255) as u8;
    [
        channel(sum[0]),
        channel(sum[1]),
        channel(sum[2]),
        alpha as u8,
    ]
}

fn blur_pixel(
    source: &[[u32; 4]],
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    radius: usize,
) -> Rgba {
    let mut sum = [0u32; 4];
    let mut count = 0u32;
    let y0 = y.saturating_sub(radius);
    let y1 = (y + radius).min(height - 1);
    let x0 = x.saturating_sub(radius);
    let x1 = (x + radius).min(width - 1);
    for yy in y0..=y1 {
        for xx in x0..=x1 {
            let p = source[yy * width + xx];
            for c in 0..4 {
                sum[c] += p[c];
            }
            count += 1;
        }
    }
    unpremultiply(sum, count)
}

fn sharpen_pixel(source: &[[u32; 4]], width: usize, height: usize, x: usize, y: usize) -> Rgba {
    let at = |xx: usize, yy: usize| source[yy * width + xx];
    let centre = at(x, y);
    let mut sum = [0i64; 4];
    for c in 0..4 {
        sum[c] = 5 * i64::from(centre[c]);
    }
    for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
        let xx = (x as i32 + dx).clamp(0, width as i32 - 1) as usize;
        let yy = (y as i32 + dy).clamp(0, height as i32 - 1) as usize;
        let p = at(xx, yy);
        for c in 0..4 {
            sum[c] -= i64::from(p[c]);
        }
    }
    // The kernel sums to one, so the result stays inside the premultiplied
    // range; clamp only against rounding at the extremes.
    let clamp = |v: i64| v.clamp(0, 255 * 255) as u32;
    unpremultiply(
        [clamp(sum[0]), clamp(sum[1]), clamp(sum[2]), clamp(sum[3])],
        1,
    )
}
