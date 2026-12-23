use super::line_points;
use crate::{Cel, Command, Point, Selection};

#[derive(Default)]
pub(super) struct ShadingPass {
    visited: Vec<u64>,
    dirty_words: Vec<usize>,
    options: Option<(u32, i16)>,
}

impl ShadingPass {
    pub(super) fn reset(&mut self) {
        self.options = None;
    }

    pub(super) fn draw(
        &mut self,
        cel: &mut Cel,
        command: Command,
        selection: Option<&Selection>,
        tiled: bool,
        canvas: [u32; 2],
    ) {
        let Command::Shade {
            from,
            to,
            size,
            amount,
        } = command
        else {
            return;
        };
        if amount == 0 {
            self.reset();
            return;
        }
        if self.options != Some((size, amount)) {
            self.visited.resize(cel.pixels.len().div_ceil(64), 0);
            for word in self.dirty_words.drain(..) {
                self.visited[word] = 0;
            }
            self.options = Some((size, amount));
        }
        let (width, height) = (i64::from(cel.width), i64::from(cel.height));
        let start = -(i64::from(size) / 2);
        let end = start + i64::from(size) - 1;
        let strength = u32::from(amount.unsigned_abs());
        line_points(from, to, |point| {
            let px = i64::from(point.x) - i64::from(cel.offset.x);
            let py = i64::from(point.y) - i64::from(cel.offset.y);
            for dy in start..=end {
                for dx in start..=end {
                    let (mut x, mut y) = (px + dx, py + dy);
                    if tiled {
                        x = x.rem_euclid(width);
                        y = y.rem_euclid(height);
                    } else if x < 0 || y < 0 || x >= width || y >= height {
                        continue;
                    }
                    let point = Point::new(
                        (i64::from(cel.offset.x) + x) as i32,
                        (i64::from(cel.offset.y) + y) as i32,
                    );
                    if !tiled && (point.x as u32 >= canvas[0] || point.y as u32 >= canvas[1]) {
                        continue;
                    }
                    if selection.is_some_and(|mask| !mask.contains(point)) {
                        continue;
                    }
                    let index = (y * width + x) as usize;
                    let bit = 1_u64 << (index % 64);
                    if self.visited[index / 64] & bit != 0 {
                        continue;
                    }
                    if self.visited[index / 64] == 0 {
                        self.dirty_words.push(index / 64);
                    }
                    self.visited[index / 64] |= bit;
                    let pixel = &mut cel.pixels[index];
                    if pixel[3] == 0 {
                        continue;
                    }
                    for channel in &mut pixel[..3] {
                        let value = u32::from(*channel);
                        *channel = if amount > 0 {
                            (value + ((255 - value) * strength + 50) / 100) as u8
                        } else {
                            ((value * (100 - strength) + 50) / 100) as u8
                        };
                    }
                }
            }
        });
    }
}
