use super::{line_points, set_pixel};
use crate::{Cel, Command, Point, Rgba, Selection};

pub(super) fn render(cel: &mut Cel, command: Command, selection: Option<&Selection>) -> bool {
    match command {
        Command::Line { from, to, color } => {
            line(cel, from, to, color, selection);
        }
        Command::Brush {
            from,
            to,
            color,
            size,
        } => {
            let size = i64::from(size.max(1));
            let start = -(size / 2);
            let end = start + size - 1;
            line_points(from, to, |point| {
                for dy in start..=end {
                    for dx in start..=end {
                        pixel(
                            cel,
                            i64::from(point.x) + dx,
                            i64::from(point.y) + dy,
                            color,
                            selection,
                        );
                    }
                }
            });
        }
        Command::Rectangle {
            from,
            to,
            color,
            filled,
        } => {
            if filled {
                let (left, top) = (i64::from(from.x.min(to.x)), i64::from(from.y.min(to.y)));
                let width = (i64::from(from.x.abs_diff(to.x)) + 1).min(i64::from(cel.width));
                let height = (i64::from(from.y.abs_diff(to.y)) + 1).min(i64::from(cel.height));
                for y in top..top + height {
                    for x in left..left + width {
                        pixel(cel, x, y, color, selection);
                    }
                }
            } else {
                let top_right = Point::new(to.x, from.y);
                let bottom_left = Point::new(from.x, to.y);
                for (start, end) in [
                    (from, top_right),
                    (top_right, to),
                    (to, bottom_left),
                    (bottom_left, from),
                ] {
                    line(cel, start, end, color, selection);
                }
            }
        }
        _ => return false,
    }
    true
}

fn pixel(cel: &mut Cel, x: i64, y: i64, color: Rgba, selection: Option<&Selection>) {
    let x = x.rem_euclid(i64::from(cel.width));
    let y = y.rem_euclid(i64::from(cel.height));
    set_pixel(cel, x, y, color, selection);
}

fn line(cel: &mut Cel, from: Point, to: Point, color: Rgba, selection: Option<&Selection>) {
    line_points(from, to, |point| {
        pixel(
            cel,
            i64::from(point.x),
            i64::from(point.y),
            color,
            selection,
        );
    });
}
