use pixelforge_engine::{Command, Point, Rgba, line_points};

// Fit the three visible faces inside the drag rectangle. Keeping every point
// inside it also makes the shape work at the canvas edge and in tile mode.
pub(super) fn commands(
    from: Point,
    to: Point,
    color: Rgba,
    filled: bool,
    depth: u8,
    shading: u8,
) -> Vec<Command> {
    let (x0, x1) = (from.x.min(to.x), from.x.max(to.x));
    let (y0, y1) = (from.y.min(to.y), from.y.max(to.y));
    let height = y1 - y0;
    if x0 == x1 || height < 2 {
        return vec![Command::Rectangle {
            from,
            to,
            color,
            filled,
        }];
    }
    let roof = ((height * i32::from(depth.clamp(10, 45)) + 50) / 100)
        .max(1)
        .min(height / 2);
    let center = x0 + (x1 - x0) / 2;
    let top = Point::new(center, y0);
    let left = Point::new(x0, y0 + roof);
    let right = Point::new(x1, y0 + roof);
    let front = Point::new(center, y0 + roof * 2);
    let bottom = Point::new(center, y1);
    let lower_left = Point::new(x0, y1 - roof);
    let lower_right = Point::new(x1, y1 - roof);
    let mut commands = Vec::new();
    if filled {
        fill_face(&mut commands, [top, right, front, left], color);
        fill_face(
            &mut commands,
            [left, front, bottom, lower_left],
            darkened(color, shading / 2),
        );
        fill_face(
            &mut commands,
            [front, right, lower_right, bottom],
            darkened(color, shading),
        );
    }
    for (from, to) in [
        (top, left),
        (top, right),
        (left, front),
        (right, front),
        (left, lower_left),
        (right, lower_right),
        (front, bottom),
        (lower_left, bottom),
        (lower_right, bottom),
    ] {
        commands.push(Command::Line { from, to, color });
    }
    commands
}

fn darkened(mut color: Rgba, amount: u8) -> Rgba {
    for channel in &mut color[..3] {
        *channel = ((u16::from(*channel) * u16::from(100 - amount.min(100)) + 50) / 100) as u8;
    }
    color
}

fn fill_face(commands: &mut Vec<Command>, points: [Point; 4], color: Rgba) {
    let y0 = points.iter().map(|p| p.y).min().expect("four corners");
    let y1 = points.iter().map(|p| p.y).max().expect("four corners");
    let mut spans = vec![(i32::MAX, i32::MIN); (y1 - y0 + 1) as usize];
    for index in 0..4 {
        line_points(points[index], points[(index + 1) % 4], |point| {
            let row = &mut spans[(point.y - y0) as usize];
            row.0 = row.0.min(point.x);
            row.1 = row.1.max(point.x);
        });
    }
    for (index, (left, right)) in spans.into_iter().enumerate() {
        if left <= right {
            let y = y0 + index as i32;
            commands.push(Command::Rectangle {
                from: Point::new(left, y),
                to: Point::new(right, y),
                color,
                filled: true,
            });
        }
    }
}
