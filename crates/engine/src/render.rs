use crate::command::shift_command;
use crate::{Cel, Command, Point, Rgba, Selection};

mod shading;
mod tiled;

pub(crate) fn render_commands(
    cel: &mut Cel,
    commands: &[Command],
    selection: Option<&Selection>,
    tiled: bool,
    canvas: [u32; 2],
) {
    let mut shading = shading::ShadingPass::default();
    for &command in commands {
        if matches!(command, Command::Shade { .. }) {
            shading.draw(cel, command, selection, tiled, canvas);
        } else {
            shading.reset();
            if tiled {
                render_tiled_command(cel, command, selection);
            } else {
                render_command(cel, command, selection, canvas);
            }
        }
    }
}

pub(crate) fn render_tiled_command(cel: &mut Cel, command: Command, selection: Option<&Selection>) {
    if matches!(command, Command::Shade { .. }) {
        shading::ShadingPass::default().draw(
            cel,
            command,
            selection,
            true,
            [cel.width, cel.height],
        );
        return;
    }
    if tiled::render(cel, command, selection) {
        return;
    }
    let (width, height) = (cel.width as i64, cel.height as i64);
    if let Command::Fill {
        at,
        color,
        tolerance,
    } = command
    {
        flood_fill_tiled(cel, at, color, tolerance, selection);
        return;
    }
    let anchor = match command {
        Command::Ellipse { from, .. }
        | Command::Curve { from, .. }
        | Command::Gradient { from, .. } => from,
        _ => Point::default(),
    };
    let command = shift_command(
        command,
        -i64::from(anchor.x).div_euclid(width) * width,
        -i64::from(anchor.y).div_euclid(height) * height,
    );
    for oy in [-height, 0, height] {
        for ox in [-width, 0, width] {
            render_command(
                cel,
                shift_command(command, ox, oy),
                selection,
                [cel.width, cel.height],
            );
        }
    }
}

pub(crate) fn flood_fill_tiled(
    cel: &mut Cel,
    at: Point,
    color: Rgba,
    tolerance: u8,
    selection: Option<&Selection>,
) {
    let width = cel.width as i64;
    let height = cel.height as i64;
    if width == 0 || height == 0 {
        return;
    }
    let start_x = i64::from(at.x).rem_euclid(width);
    let start_y = i64::from(at.y).rem_euclid(height);
    let start = (start_y * width + start_x) as usize;
    let target = cel.pixels[start];
    if color == target {
        return;
    }
    let close = |pixel: Rgba| within_tolerance(pixel, target, tolerance);
    let selected =
        |x: i64, y: i64| selection.is_none_or(|mask| mask.contains(Point::new(x as i32, y as i32)));
    if !selected(start_x, start_y) {
        return;
    }
    let mut pending = vec![start as u32];
    cel.pixels[start] = color;
    while let Some(index) = pending.pop() {
        let i = index as usize;
        let x = (i as i64) % width;
        let y = (i as i64) / width;
        let mut visit = |nx: i64, ny: i64| {
            let nx = nx.rem_euclid(width);
            let ny = ny.rem_euclid(height);
            let j = (ny * width + nx) as usize;
            if close(cel.pixels[j]) && selected(nx, ny) {
                cel.pixels[j] = color;
                pending.push(j as u32);
            }
        };
        visit(x - 1, y);
        visit(x + 1, y);
        visit(x, y - 1);
        visit(x, y + 1);
    }
}

pub(crate) fn render_command(
    cel: &mut Cel,
    command: Command,
    selection: Option<&Selection>,
    canvas: [u32; 2],
) {
    match command {
        Command::Line { from, to, color } => draw_line(cel, from, to, color, selection),
        Command::Brush {
            from,
            to,
            color,
            size,
        } => draw_brush(cel, from, to, color, size, selection),
        Command::Shade { .. } => {
            shading::ShadingPass::default().draw(cel, command, selection, false, canvas);
        }
        Command::Rectangle {
            from,
            to,
            color,
            filled,
        } => draw_shape(cel, from, to, color, filled, false, selection),
        Command::Ellipse {
            from,
            to,
            color,
            filled,
        } => draw_shape(cel, from, to, color, filled, true, selection),
        Command::Fill {
            at,
            color,
            tolerance,
        } => flood_fill(cel, at, color, tolerance, selection),
        Command::Gradient {
            from,
            to,
            start,
            end,
            dither,
        } => draw_gradient(cel, from, to, start, end, dither, selection),
        Command::Curve {
            from,
            to,
            control,
            color,
        } => draw_curve(cel, from, to, control, color, selection),
    }
}

pub(crate) fn curve_point(from: Point, to: Point, control: Point, t: f64) -> Point {
    let u = 1.0 - t;
    let blend = |a: i32, b: i32, c: i32| {
        let value = u * u * f64::from(a) + 2.0 * u * t * f64::from(b) + t * t * f64::from(c);
        value.round() as i32
    };
    Point::new(
        blend(from.x, control.x, to.x),
        blend(from.y, control.y, to.y),
    )
}

pub(crate) fn curve_steps(from: Point, to: Point, control: Point) -> usize {
    let span = |a: Point, b: Point| {
        (i64::from(b.x) - i64::from(a.x))
            .unsigned_abs()
            .max((i64::from(b.y) - i64::from(a.y)).unsigned_abs())
    };
    let longest = span(from, to)
        .max(span(from, control))
        .max(span(control, to));
    (longest as usize * 2).clamp(2, 4096)
}

pub(crate) fn draw_curve(
    cel: &mut Cel,
    from: Point,
    to: Point,
    control: Point,
    color: Rgba,
    selection: Option<&Selection>,
) {
    let steps = curve_steps(from, to, control);
    let mut previous = from;
    for step in 1..=steps {
        let point = curve_point(from, to, control, step as f64 / steps as f64);
        draw_line(cel, previous, point, color, selection);
        previous = point;
    }
}

pub(crate) fn draw_gradient(
    cel: &mut Cel,
    from: Point,
    to: Point,
    start: Rgba,
    end: Rgba,
    dither: bool,
    selection: Option<&Selection>,
) {
    let (dx, dy) = (f64::from(to.x - from.x), f64::from(to.y - from.y));
    let length_squared = dx * dx + dy * dy;
    if length_squared == 0.0 {
        return;
    }
    const BAYER: [[f64; 4]; 4] = [
        [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
        [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
        [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
        [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
    ];
    let width = cel.width as usize;
    for (i, pixel) in cel.pixels.iter_mut().enumerate() {
        let x = (i % width) as i64;
        let y = (i / width) as i64;
        if let Some(mask) = selection {
            let point = Point::new(
                (i64::from(cel.offset.x) + x) as i32,
                (i64::from(cel.offset.y) + y) as i32,
            );
            if !mask.contains(point) {
                continue;
            }
        }
        let px = i64::from(cel.offset.x) + x - i64::from(from.x);
        let py = i64::from(cel.offset.y) + y - i64::from(from.y);
        let mut t = (px as f64 * dx + py as f64 * dy) / length_squared;
        if dither {
            t += (BAYER[(y as usize) % 4][(x as usize) % 4] - 0.5) / 32.0;
        }
        let t = t.clamp(0.0, 1.0);
        let mut out = [0u8; 4];
        for channel in 0..4 {
            let value = f64::from(start[channel])
                + (f64::from(end[channel]) - f64::from(start[channel])) * t;
            out[channel] = value.round().clamp(0.0, 255.0) as u8;
        }
        *pixel = out;
    }
}

pub(crate) fn within_tolerance(pixel: Rgba, target: Rgba, tolerance: u8) -> bool {
    pixel
        .iter()
        .zip(target.iter())
        .all(|(a, b)| a.abs_diff(*b) <= tolerance)
}

pub(crate) fn set_pixel(cel: &mut Cel, x: i64, y: i64, color: Rgba, selection: Option<&Selection>) {
    if x < 0 || y < 0 || x >= i64::from(cel.width) || y >= i64::from(cel.height) {
        return;
    }
    if let Some(selection) = selection {
        let point = Point::new(
            (i64::from(cel.offset.x) + x) as i32,
            (i64::from(cel.offset.y) + y) as i32,
        );
        if !selection.contains(point) {
            return;
        }
    }
    let index = y as usize * cel.width as usize + x as usize;
    cel.pixels[index] = color;
}

pub fn line_points(from: Point, to: Point, mut visit: impl FnMut(Point)) {
    let (from, to) = if (from.x, from.y) <= (to.x, to.y) {
        (from, to)
    } else {
        (to, from)
    };
    let mut x = i64::from(from.x);
    let mut y = i64::from(from.y);
    let end_x = i64::from(to.x);
    let end_y = i64::from(to.y);
    let dx = (end_x - x).abs();
    let sx = if x < end_x { 1 } else { -1 };
    let dy = -(end_y - y).abs();
    let sy = if y < end_y { 1 } else { -1 };
    let mut error = dx + dy;
    loop {
        visit(Point::new(x as i32, y as i32));
        if x == end_x && y == end_y {
            break;
        }
        let twice_error = 2 * error;
        if twice_error >= dy {
            error += dy;
            x += sx;
        }
        if twice_error <= dx {
            error += dx;
            y += sy;
        }
    }
}

pub(crate) fn draw_line(
    cel: &mut Cel,
    from: Point,
    to: Point,
    color: Rgba,
    selection: Option<&Selection>,
) {
    line_points(from, to, |point| {
        let x = i64::from(point.x) - i64::from(cel.offset.x);
        let y = i64::from(point.y) - i64::from(cel.offset.y);
        set_pixel(cel, x, y, color, selection);
    });
}

pub(crate) fn draw_brush(
    cel: &mut Cel,
    from: Point,
    to: Point,
    color: Rgba,
    size: u32,
    selection: Option<&Selection>,
) {
    let size = i64::from(size.max(1));
    let start = -(size / 2);
    let end = start + size - 1;
    line_points(from, to, |point| {
        let x = i64::from(point.x) - i64::from(cel.offset.x);
        let y = i64::from(point.y) - i64::from(cel.offset.y);
        for dy in start..=end {
            for dx in start..=end {
                set_pixel(cel, x + dx, y + dy, color, selection);
            }
        }
    });
}

pub(crate) fn bounds(cel: &Cel, from: Point, to: Point) -> (i64, i64, i64, i64) {
    let x1 = i64::from(from.x) - i64::from(cel.offset.x);
    let y1 = i64::from(from.y) - i64::from(cel.offset.y);
    let x2 = i64::from(to.x) - i64::from(cel.offset.x);
    let y2 = i64::from(to.y) - i64::from(cel.offset.y);
    (x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2))
}

pub(crate) fn draw_shape(
    cel: &mut Cel,
    from: Point,
    to: Point,
    color: Rgba,
    filled: bool,
    ellipse: bool,
    selection: Option<&Selection>,
) {
    let (left, top, right, bottom) = bounds(cel, from, to);
    if !ellipse {
        let inside =
            left >= 0 && top >= 0 && right < i64::from(cel.width) && bottom < i64::from(cel.height);
        for y in top..=bottom {
            if filled || y == top || y == bottom {
                if selection.is_none() && inside {
                    let row = y as usize * cel.width as usize;
                    cel.pixels[row + left as usize..=row + right as usize].fill(color);
                } else {
                    for x in left..=right {
                        set_pixel(cel, x, y, color, selection);
                    }
                }
            } else {
                set_pixel(cel, left, y, color, selection);
                set_pixel(cel, right, y, color, selection);
            }
        }
        return;
    }

    let width_squared = i128::from(right - left + (right - left) % 2).pow(2);
    let height_squared = i128::from(bottom - top + (bottom - top) % 2).pow(2);
    let boundary = width_squared * height_squared;
    let contains = |x: i64, y: i64| {
        if x < left || x > right || y < top || y > bottom {
            return false;
        }
        let dx = 2 * x - left - right;
        let dy = 2 * y - top - bottom;
        dx.abs() <= 1
            || dy.abs() <= 1
            || i128::from(dx).pow(2) * height_squared + i128::from(dy).pow(2) * width_squared
                <= boundary
    };
    for y in top..=bottom {
        for x in left..=right {
            if contains(x, y)
                && (filled
                    || !contains(x - 1, y)
                    || !contains(x + 1, y)
                    || !contains(x, y - 1)
                    || !contains(x, y + 1))
            {
                set_pixel(cel, x, y, color, selection);
            }
        }
    }
}

pub(crate) fn flood_fill(
    cel: &mut Cel,
    at: Point,
    color: Rgba,
    tolerance: u8,
    selection: Option<&Selection>,
) {
    let start = cel
        .index_of(at)
        .expect("batch validation checked fill coordinate");
    let target = cel.pixels[start];
    if color == target || selection.is_some_and(|mask| !mask.contains(at)) {
        return;
    }
    let close = |pixel: Rgba| within_tolerance(pixel, target, tolerance);
    let width = cel.width as usize;
    let len = cel.pixels.len();
    let mut pending = vec![start as u32];
    cel.pixels[start] = color;
    while let Some(index) = pending.pop() {
        let i = index as usize;
        let mut visit = |j: usize| {
            if !close(cel.pixels[j]) {
                return;
            }
            if let Some(mask) = selection {
                let point = Point::new(
                    cel.offset.x + (j % width) as i32,
                    cel.offset.y + (j / width) as i32,
                );
                if !mask.contains(point) {
                    return;
                }
            }
            cel.pixels[j] = color;
            pending.push(j as u32);
        };
        if !i.is_multiple_of(width) {
            visit(i - 1);
        }
        if i % width + 1 < width {
            visit(i + 1);
        }
        if i >= width {
            visit(i - width);
        }
        if i + width < len {
            visit(i + width);
        }
    }
}
