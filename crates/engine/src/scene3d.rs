use crate::{Cel, EngineError, Point, Rgba, source_over, validate_dimensions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

mod mesh;
mod raster;

pub const MAX_SCENE3D_OBJECTS: usize = 64;
pub const MAX_SCENE3D_SIZE: u32 = 4096;
pub const MAX_SCENE3D_POSITION: i32 = 8192;
const MAX_SCENE3D_FRAGMENTS: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Primitive3d {
    #[default]
    Cube,
    Sphere,
    Cylinder,
    Plane,
}

impl Primitive3d {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
            Self::Plane => "Plane",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape3d {
    pub id: u32,
    pub name: String,
    pub primitive: Primitive3d,
    pub position: [i32; 3],
    pub rotation: [i16; 3],
    pub size: [u32; 3],
    pub color: Rgba,
    pub visible: bool,
}

impl Shape3d {
    pub fn new(id: u32, primitive: Primitive3d, canvas: [u32; 2], color: Rgba) -> Self {
        let side = (canvas[0].min(canvas[1]) / 2).clamp(1, 64);
        Self {
            id,
            name: format!("{} {id}", primitive.label()),
            primitive,
            position: [0; 3],
            rotation: [0; 3],
            size: [side; 3],
            color,
            visible: true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera3d {
    pub yaw: i16,
    pub pitch: i16,
    pub zoom: u16,
    pub offset: [i32; 2],
}

impl Default for Camera3d {
    fn default() -> Self {
        Self {
            yaw: 35,
            pitch: 25,
            zoom: 100,
            offset: [0; 2],
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene3d {
    pub objects: Vec<Shape3d>,
    pub camera: Camera3d,
}

impl Scene3d {
    pub fn validate(&self) -> Result<(), EngineError> {
        let valid_angle = |angle: i16| (-360..=360).contains(&angle);
        if self.objects.len() > MAX_SCENE3D_OBJECTS
            || !valid_angle(self.camera.yaw)
            || !(-89..=89).contains(&self.camera.pitch)
            || !(10..=800).contains(&self.camera.zoom)
            || self
                .camera
                .offset
                .iter()
                .any(|value| value.unsigned_abs() > 32768)
        {
            return Err(EngineError::InvalidScene3d);
        }
        let mut ids = BTreeSet::new();
        for object in &self.objects {
            if !ids.insert(object.id)
                || object.name.trim().is_empty()
                || object.name.chars().count() > crate::MAX_LAYER_NAME_CHARS
                || object.name.chars().any(char::is_control)
                || object
                    .position
                    .iter()
                    .any(|value| value.unsigned_abs() > MAX_SCENE3D_POSITION as u32)
                || object.rotation.iter().any(|&angle| !valid_angle(angle))
                || object
                    .size
                    .iter()
                    .any(|value| !(1..=MAX_SCENE3D_SIZE).contains(value))
            {
                return Err(EngineError::InvalidScene3d);
            }
        }
        Ok(())
    }

    pub fn render(&self, canvas: [u32; 2]) -> Result<Cel, EngineError> {
        self.validate()?;
        let len = validate_dimensions(canvas[0], canvas[1], Point::default())?;
        let prepared = raster::prepare(self, canvas)?;
        raster::estimated_work(&prepared, len)?;
        // The triangle work and fragment upper bounds are checked before any
        // canvas-sized allocation. Each object contributes its nearest surface
        // once, so semitransparent closed solids do not darken their own seams.
        let mut fragments = Vec::new();
        for object in &prepared {
            raster::rasterize(object, canvas, &mut fragments);
        }
        fragments.sort_unstable_by(|a, b| {
            a.index
                .cmp(&b.index)
                .then_with(|| a.depth.total_cmp(&b.depth))
                .then_with(|| b.id.cmp(&a.id))
        });
        let mut pixels = vec![[0; 4]; len];
        for fragment in fragments {
            let target = &mut pixels[fragment.index as usize];
            *target = source_over(*target, fragment.color, 255);
        }
        Cel::from_pixels(canvas[0], canvas[1], Point::default(), pixels)
    }

    pub fn estimated_work(&self, canvas: [u32; 2]) -> Result<u64, EngineError> {
        self.validate()?;
        let len = validate_dimensions(canvas[0], canvas[1], Point::default())?;
        raster::estimated_work(&raster::prepare(self, canvas)?, len)
    }

    pub fn hit_test(&self, canvas: [u32; 2], point: Point) -> Option<u32> {
        if self.validate().is_err()
            || validate_dimensions(canvas[0], canvas[1], Point::default()).is_err()
            || point.x < 0
            || point.y < 0
            || point.x as u32 >= canvas[0]
            || point.y as u32 >= canvas[1]
        {
            return None;
        }
        let objects = raster::prepare(self, canvas).ok()?;
        let mut nearest: Option<(f32, u32)> = None;
        for object in objects {
            for triangle in &object.triangles {
                if let Some(depth) = triangle.sample(point)
                    && nearest.is_none_or(|(old_depth, id)| {
                        depth > old_depth || (depth == old_depth && object.id < id)
                    })
                {
                    nearest = Some((depth, object.id));
                }
            }
        }
        nearest.map(|(_, id)| id)
    }

    pub fn screen_delta(&self, delta: Point) -> [i32; 3] {
        let scale = f64::from(self.camera.zoom.max(1)) / 100.;
        let x = f64::from(delta.x) / scale;
        let y = -f64::from(delta.y) / scale;
        let (sin_yaw, cos_yaw) = f64::from(self.camera.yaw).to_radians().sin_cos();
        let (sin_pitch, cos_pitch) = f64::from(self.camera.pitch).to_radians().sin_cos();
        [
            (cos_yaw * x - sin_pitch * sin_yaw * y).round() as i32,
            (cos_pitch * y).round() as i32,
            (-sin_yaw * x - sin_pitch * cos_yaw * y).round() as i32,
        ]
    }

    pub fn project(&self, canvas: [u32; 2], position: [i32; 3]) -> Point {
        let point = raster::project(position.map(f64::from), &self.camera, canvas);
        Point::new(point[0].round() as i32, point[1].round() as i32)
    }
}
