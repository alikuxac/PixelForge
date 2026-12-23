use super::{Primitive3d, Shape3d};

pub(super) type Vec3 = [f64; 3];
pub(super) type Triangle = [Vec3; 3];

pub(super) fn triangles(object: &Shape3d) -> Vec<Triangle> {
    let mut triangles = Vec::new();
    match object.primitive {
        Primitive3d::Cube => {
            for corners in [
                [
                    [-0.5, -0.5, 0.5],
                    [0.5, -0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                ],
                [
                    [0.5, -0.5, -0.5],
                    [-0.5, -0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                    [0.5, 0.5, -0.5],
                ],
                [
                    [0.5, -0.5, 0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, 0.5, -0.5],
                    [0.5, 0.5, 0.5],
                ],
                [
                    [-0.5, -0.5, -0.5],
                    [-0.5, -0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                    [-0.5, 0.5, -0.5],
                ],
                [
                    [-0.5, 0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [0.5, 0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                ],
                [
                    [-0.5, -0.5, -0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, -0.5, 0.5],
                    [-0.5, -0.5, 0.5],
                ],
            ] {
                quad(&mut triangles, corners);
            }
        }
        Primitive3d::Sphere => {
            let point = |latitude: usize, longitude: usize| {
                let phi = std::f64::consts::PI * latitude as f64 / 8.;
                let theta = std::f64::consts::TAU * longitude as f64 / 16.;
                [
                    phi.sin() * theta.cos() * 0.5,
                    phi.cos() * 0.5,
                    phi.sin() * theta.sin() * 0.5,
                ]
            };
            for latitude in 0..8 {
                for longitude in 0..16 {
                    quad(
                        &mut triangles,
                        [
                            point(latitude, longitude),
                            point(latitude, longitude + 1),
                            point(latitude + 1, longitude + 1),
                            point(latitude + 1, longitude),
                        ],
                    );
                }
            }
        }
        Primitive3d::Cylinder => {
            let point = |longitude: usize, height: f64| {
                let theta = std::f64::consts::TAU * longitude as f64 / 16.;
                [theta.cos() * 0.5, height, theta.sin() * 0.5]
            };
            for longitude in 0..16 {
                let a = point(longitude, -0.5);
                let b = point(longitude + 1, -0.5);
                let c = point(longitude + 1, 0.5);
                let d = point(longitude, 0.5);
                quad(&mut triangles, [b, a, d, c]);
                triangles.push([[0., 0.5, 0.], c, d]);
                triangles.push([[0., -0.5, 0.], a, b]);
            }
        }
        Primitive3d::Plane => quad(
            &mut triangles,
            [
                [-0.5, 0., 0.5],
                [0.5, 0., 0.5],
                [0.5, 0., -0.5],
                [-0.5, 0., -0.5],
            ],
        ),
    }
    let rotation = object
        .rotation
        .map(|angle| f64::from(angle).to_radians().sin_cos());
    for triangle in &mut triangles {
        for point in triangle {
            for (index, coordinate) in point.iter_mut().enumerate() {
                *coordinate *= f64::from(object.size[index]);
            }
            let [mut x, mut y, mut z] = *point;
            let [(sx, cx), (sy, cy), (sz, cz)] = rotation;
            (y, z) = (cx * y - sx * z, sx * y + cx * z);
            (x, z) = (cy * x + sy * z, -sy * x + cy * z);
            (x, y) = (cz * x - sz * y, sz * x + cz * y);
            *point = [
                x + f64::from(object.position[0]),
                y + f64::from(object.position[1]),
                z + f64::from(object.position[2]),
            ];
        }
    }
    triangles
}

fn quad(triangles: &mut Vec<Triangle>, [a, b, c, d]: [Vec3; 4]) {
    triangles.push([a, b, c]);
    triangles.push([a, c, d]);
}
