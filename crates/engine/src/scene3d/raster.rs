use super::{Camera3d, EngineError, MAX_SCENE3D_FRAGMENTS, Point, Rgba, Scene3d, mesh};

pub(super) struct PreparedObject {
    pub id: u32,
    pub triangles: Vec<Triangle>,
    bounds: Bounds,
    geometry_work: u64,
}

pub(super) struct Triangle {
    points: [[f64; 3]; 3],
    color: Rgba,
    bounds: Bounds,
}

#[derive(Clone, Copy)]
struct Bounds {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Bounds {
    fn area(self) -> u64 {
        u64::from(self.x1 - self.x0) * u64::from(self.y1 - self.y0)
    }
}

pub(super) struct Fragment {
    pub index: u32,
    pub depth: f32,
    pub color: Rgba,
    pub id: u32,
}

pub(super) fn estimated_work(
    objects: &[PreparedObject],
    canvas_len: usize,
) -> Result<u64, EngineError> {
    let work = objects.iter().fold(canvas_len as u64, |total, object| {
        // Account for mesh generation/projection even when an object is wholly
        // offscreen, then initialize surfaces, rasterize, gather and composite.
        object.triangles.iter().fold(
            total
                .saturating_add(object.geometry_work)
                .saturating_add(object.bounds.area().saturating_mul(4)),
            |sum, triangle| sum.saturating_add(triangle.bounds.area()),
        )
    });
    if work > crate::MAX_RASTER_WORK_PER_BATCH {
        return Err(EngineError::RasterWorkLimitExceeded {
            estimated: work,
            maximum: crate::MAX_RASTER_WORK_PER_BATCH,
        });
    }
    Ok(work)
}

pub(super) fn project([x, y, z]: [f64; 3], camera: &Camera3d, canvas: [u32; 2]) -> [f64; 3] {
    let (sy, cy) = f64::from(camera.yaw).to_radians().sin_cos();
    let (sp, cp) = f64::from(camera.pitch).to_radians().sin_cos();
    let zoom = f64::from(camera.zoom) / 100.;
    let horizontal = cy * x - sy * z;
    let distance = sy * x + cy * z;
    [
        f64::from(canvas[0]) * 0.5 + horizontal * zoom + f64::from(camera.offset[0]),
        f64::from(canvas[1]) * 0.5 - (cp * y - sp * distance) * zoom + f64::from(camera.offset[1]),
        sp * y + cp * distance,
    ]
}

pub(super) fn prepare(
    scene: &Scene3d,
    canvas: [u32; 2],
) -> Result<Vec<PreparedObject>, EngineError> {
    let mut objects = Vec::new();
    let mut work = 0_u64;
    let mut fragments = 0_u64;
    for object in &scene.objects {
        if !object.visible || object.color[3] == 0 {
            continue;
        }
        let mut triangles = Vec::new();
        let mesh = mesh::triangles(object);
        let geometry_work = 64_u64.saturating_add((mesh.len() as u64).saturating_mul(32));
        work = work.saturating_add(geometry_work);
        for world in mesh {
            let points = world.map(|point| project(point, &scene.camera, canvas));
            let x0 = points
                .iter()
                .map(|p| p[0])
                .fold(f64::INFINITY, f64::min)
                .floor()
                .clamp(0., f64::from(canvas[0])) as u32;
            let x1 = points
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .clamp(0., f64::from(canvas[0])) as u32;
            let y0 = points
                .iter()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min)
                .floor()
                .clamp(0., f64::from(canvas[1])) as u32;
            let y1 = points
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .clamp(0., f64::from(canvas[1])) as u32;
            let bounds = Bounds { x0, y0, x1, y1 };
            if bounds.area() == 0
                || edge(points[0], points[1], points[2][0], points[2][1]).abs() < 1e-9
            {
                continue;
            }
            work = work.saturating_add(bounds.area());
            if work > crate::MAX_RASTER_WORK_PER_BATCH {
                return Err(EngineError::RasterWorkLimitExceeded {
                    estimated: work,
                    maximum: crate::MAX_RASTER_WORK_PER_BATCH,
                });
            }
            triangles.push(Triangle {
                points,
                color: lit_color(object.color, world),
                bounds,
            });
        }
        let bounds = if triangles.is_empty() {
            Bounds {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            Bounds {
                x0: triangles
                    .iter()
                    .map(|t| t.bounds.x0)
                    .min()
                    .expect("nonempty triangles"),
                y0: triangles
                    .iter()
                    .map(|t| t.bounds.y0)
                    .min()
                    .expect("nonempty triangles"),
                x1: triangles
                    .iter()
                    .map(|t| t.bounds.x1)
                    .max()
                    .expect("nonempty triangles"),
                y1: triangles
                    .iter()
                    .map(|t| t.bounds.y1)
                    .max()
                    .expect("nonempty triangles"),
            }
        };
        fragments = fragments.saturating_add(bounds.area());
        if fragments > MAX_SCENE3D_FRAGMENTS {
            return Err(EngineError::RasterWorkLimitExceeded {
                estimated: fragments,
                maximum: MAX_SCENE3D_FRAGMENTS,
            });
        }
        objects.push(PreparedObject {
            id: object.id,
            triangles,
            bounds,
            geometry_work,
        });
    }
    Ok(objects)
}

pub(super) fn rasterize(object: &PreparedObject, canvas: [u32; 2], fragments: &mut Vec<Fragment>) {
    let bounds = object.bounds;
    let width = (bounds.x1 - bounds.x0) as usize;
    let mut depths = vec![f32::NEG_INFINITY; bounds.area() as usize];
    let mut pixels = vec![[0; 4]; depths.len()];
    for triangle in &object.triangles {
        for y in triangle.bounds.y0..triangle.bounds.y1 {
            for x in triangle.bounds.x0..triangle.bounds.x1 {
                let index = (y - bounds.y0) as usize * width + (x - bounds.x0) as usize;
                if let Some(depth) = triangle.sample(Point::new(x as i32, y as i32))
                    && depth > depths[index]
                {
                    depths[index] = depth;
                    pixels[index] = triangle.color;
                }
            }
        }
    }
    for (index, color) in pixels.into_iter().enumerate() {
        if color[3] > 0 {
            let x = bounds.x0 + (index % width) as u32;
            let y = bounds.y0 + (index / width) as u32;
            fragments.push(Fragment {
                index: y * canvas[0] + x,
                depth: depths[index],
                color,
                id: object.id,
            });
        }
    }
}

impl Triangle {
    pub fn sample(&self, point: Point) -> Option<f32> {
        let [a, b, c] = self.points;
        let x = f64::from(point.x) + 0.5;
        let y = f64::from(point.y) + 0.5;
        let area = edge(a, b, c[0], c[1]);
        let wa = edge(b, c, x, y) / area;
        let wb = edge(c, a, x, y) / area;
        let wc = 1. - wa - wb;
        if wa < -1e-9 || wb < -1e-9 || wc < -1e-9 {
            return None;
        }
        Some((wa * a[2] + wb * b[2] + wc * c[2]) as f32)
    }
}

fn edge(a: [f64; 3], b: [f64; 3], x: f64, y: f64) -> f64 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}

fn lit_color(mut color: Rgba, [a, b, c]: mesh::Triangle) -> Rgba {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let normal = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
    let diffuse = if length > f64::EPSILON {
        ((-normal[0] * 0.4 + normal[1] * 0.7 + normal[2] * 0.6) / (length * 1.01_f64.sqrt()))
            .max(0.)
    } else {
        0.
    };
    let shade = 0.3 + 0.7 * diffuse;
    for channel in &mut color[..3] {
        *channel = (f64::from(*channel) * shade).round().clamp(0., 255.) as u8;
    }
    color
}
