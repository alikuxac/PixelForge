use crate::{Cel, EngineError, Point, Rgba};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Line {
        from: Point,
        to: Point,
        color: Rgba,
    },
    Brush {
        from: Point,
        to: Point,
        color: Rgba,
        size: u32,
    },
    Shade {
        from: Point,
        to: Point,
        size: u32,
        amount: i16,
    },
    Rectangle {
        from: Point,
        to: Point,
        color: Rgba,
        filled: bool,
    },
    Ellipse {
        from: Point,
        to: Point,
        color: Rgba,
        filled: bool,
    },
    Fill {
        at: Point,
        color: Rgba,
        tolerance: u8,
    },
    Gradient {
        from: Point,
        to: Point,
        start: Rgba,
        end: Rgba,
        dither: bool,
    },
    Curve {
        from: Point,
        to: Point,
        control: Point,
        color: Rgba,
    },
}

impl Command {
    pub(crate) fn validate(&self) -> Result<(), EngineError> {
        if let Self::Shade { size, amount, .. } = self
            && (!(1..=64).contains(size) || !(-100..=100).contains(amount))
        {
            return Err(EngineError::InvalidEffect);
        }
        Ok(())
    }

    pub(crate) fn needs_expansion(
        &self,
        cel: &Cel,
        [width, height]: [u32; 2],
    ) -> Result<bool, EngineError> {
        self.validate()?;
        if let Self::Shade { from, to, size, .. } = self {
            let first = -(i64::from(*size) / 2);
            let last = first + i64::from(*size) - 1;
            for &point in [from, to] {
                let (x, y) = (i64::from(point.x), i64::from(point.y));
                let intersects_canvas = x + last >= 0
                    && y + last >= 0
                    && x + first < i64::from(width)
                    && y + first < i64::from(height);
                if !intersects_canvas && cel.index_of(point).is_none() {
                    return Err(EngineError::CoordinateOutOfBounds { point });
                }
            }
            // Shading preserves alpha, so transparent padding cannot gain pixels.
            return Ok(false);
        }
        let (first, second) = match self {
            Self::Line { from, to, .. }
            | Self::Brush { from, to, .. }
            | Self::Shade { from, to, .. }
            | Self::Rectangle { from, to, .. }
            | Self::Ellipse { from, to, .. }
            | Self::Gradient { from, to, .. }
            | Self::Curve { from, to, .. } => (*from, Some(*to)),
            Self::Fill { at, .. } => (*at, None),
        };
        let mut expand = matches!(self, Self::Fill { at, .. } if (at.x as u32) < width && (at.y as u32) < height)
            && !cel.covers_canvas(width, height);
        if matches!(self, Self::Gradient { .. }) && !cel.covers_canvas(width, height) {
            expand = true;
        }
        let control = match self {
            Self::Curve { control, .. } => Some(*control),
            _ => None,
        };
        for point in std::iter::once(first).chain(second).chain(control) {
            if cel.index_of(point).is_none() {
                if point.x as u32 >= width || point.y as u32 >= height {
                    return Err(EngineError::CoordinateOutOfBounds { point });
                }
                expand = true;
            }
        }
        if let Self::Brush { from, to, size, .. } = self {
            let pad = i64::from((*size).max(1) / 2);
            let x0 = (i64::from(from.x.min(to.x)) - pad).max(0);
            let y0 = (i64::from(from.y.min(to.y)) - pad).max(0);
            let x1 = (i64::from(from.x.max(to.x)) + pad).min(i64::from(width) - 1);
            let y1 = (i64::from(from.y.max(to.y)) + pad).min(i64::from(height) - 1);
            let covered = x0 > x1
                || y0 > y1
                || (x0 >= i64::from(cel.offset.x)
                    && y0 >= i64::from(cel.offset.y)
                    && x1 < i64::from(cel.offset.x) + i64::from(cel.width)
                    && y1 < i64::from(cel.offset.y) + i64::from(cel.height));
            expand |= !covered;
        }
        Ok(expand)
    }

    pub(crate) fn estimated_work(&self, cel: &Cel) -> u64 {
        match self {
            Self::Line { from, to, .. } => {
                let dx = (i64::from(to.x) - i64::from(from.x)).unsigned_abs();
                let dy = (i64::from(to.y) - i64::from(from.y)).unsigned_abs();
                dx.max(dy) + 1
            }
            Self::Brush { from, to, size, .. } | Self::Shade { from, to, size, .. } => {
                let dx = (i64::from(to.x) - i64::from(from.x)).unsigned_abs();
                let dy = (i64::from(to.y) - i64::from(from.y)).unsigned_abs();
                let side = u64::from((*size).max(1));
                (dx.max(dy) + 1).saturating_mul(side.saturating_mul(side))
            }
            Self::Rectangle { from, to, .. } | Self::Ellipse { from, to, .. } => {
                let width = u64::from(to.x.abs_diff(from.x)) + 1;
                let height = u64::from(to.y.abs_diff(from.y)) + 1;
                if matches!(self, Self::Rectangle { filled: false, .. }) {
                    2 * width + 2 * height
                } else {
                    width * height
                }
            }
            Self::Fill { .. } => u64::from(cel.width) * u64::from(cel.height),
            Self::Gradient { .. } => u64::from(cel.width) * u64::from(cel.height),
            Self::Curve {
                from, to, control, ..
            } => crate::render::curve_steps(*from, *to, *control) as u64,
        }
    }
}

pub(crate) fn shift_command(command: Command, dx: i64, dy: i64) -> Command {
    let shift = |p: Point| {
        let shifted = |value: i32, delta: i64| {
            (i64::from(value) + delta).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        Point::new(shifted(p.x, dx), shifted(p.y, dy))
    };
    match command {
        Command::Line { from, to, color } => Command::Line {
            from: shift(from),
            to: shift(to),
            color,
        },
        Command::Brush {
            from,
            to,
            color,
            size,
        } => Command::Brush {
            from: shift(from),
            to: shift(to),
            color,
            size,
        },
        Command::Shade {
            from,
            to,
            size,
            amount,
        } => Command::Shade {
            from: shift(from),
            to: shift(to),
            size,
            amount,
        },
        Command::Rectangle {
            from,
            to,
            color,
            filled,
        } => Command::Rectangle {
            from: shift(from),
            to: shift(to),
            color,
            filled,
        },
        Command::Ellipse {
            from,
            to,
            color,
            filled,
        } => Command::Ellipse {
            from: shift(from),
            to: shift(to),
            color,
            filled,
        },
        Command::Fill {
            at,
            color,
            tolerance,
        } => Command::Fill {
            at: shift(at),
            color,
            tolerance,
        },
        Command::Gradient {
            from,
            to,
            start,
            end,
            dither,
        } => Command::Gradient {
            from: shift(from),
            to: shift(to),
            start,
            end,
            dither,
        },
        Command::Curve {
            from,
            to,
            control,
            color,
        } => Command::Curve {
            from: shift(from),
            to: shift(to),
            control: shift(control),
            color,
        },
    }
}
