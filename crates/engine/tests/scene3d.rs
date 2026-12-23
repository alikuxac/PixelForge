use pixelforge_engine::{Camera3d, EngineError, Point, Primitive3d, Scene3d, Shape3d, source_over};

fn scene(primitive: Primitive3d, color: [u8; 4]) -> Scene3d {
    Scene3d {
        objects: vec![Shape3d::new(1, primitive, [32, 32], color)],
        camera: Camera3d::default(),
    }
}

#[test]
fn all_retained_primitives_render_repeatably_and_can_be_picked() {
    for primitive in [
        Primitive3d::Cube,
        Primitive3d::Sphere,
        Primitive3d::Cylinder,
        Primitive3d::Plane,
    ] {
        let scene = scene(primitive, [220, 120, 70, 255]);
        let retained = scene.clone();
        let cel = scene.render([32, 32]).unwrap();
        assert!(
            cel.pixels().iter().any(|pixel| pixel[3] > 0),
            "{primitive:?}"
        );
        assert_eq!(scene.render([32, 32]).unwrap(), cel);
        assert_eq!(scene, retained);
        let point = cel
            .pixels()
            .iter()
            .enumerate()
            .find_map(|(index, pixel)| {
                (pixel[3] > 0).then_some(Point::new((index % 32) as i32, (index / 32) as i32))
            })
            .unwrap();
        assert_eq!(scene.hit_test([32, 32], point), Some(1));
        assert_eq!(scene.hit_test([32, 32], Point::new(0, 0)), None);
    }
}

#[test]
fn depth_overrides_object_order_for_opaque_and_transparent_solids() {
    let mut far = scene(Primitive3d::Cube, [255, 0, 0, 128]);
    far.camera.yaw = 0;
    far.camera.pitch = 0;
    let mut near = far.clone();
    near.objects[0].id = 2;
    near.objects[0].position[2] = 32;
    near.objects[0].color = [0, 0, 255, 128];
    let point = Point::new(16, 16);
    let red = far.render([32, 32]).unwrap().get(point).unwrap();
    let blue = near.render([32, 32]).unwrap().get(point).unwrap();
    let expected = source_over(red, blue, 255);
    assert!(expected[0] > 0 && expected[2] > 0);
    let mut both = far.clone();
    both.objects.push(near.objects[0].clone());
    let first = both.render([32, 32]).unwrap();
    assert_eq!(first.get(point), Some(expected));
    assert_eq!(both.hit_test([32, 32], point), Some(2));
    both.objects.reverse();
    assert_eq!(both.render([32, 32]).unwrap(), first);
    both.objects[0].color[3] = 255;
    let opaque = both.render([32, 32]).unwrap().get(point).unwrap();
    assert_eq!(opaque[0], 0);
    assert_eq!(opaque[3], 255);
}

#[test]
fn alpha_is_applied_once_per_solid_without_internal_triangle_seams() {
    for primitive in [
        Primitive3d::Cube,
        Primitive3d::Sphere,
        Primitive3d::Cylinder,
        Primitive3d::Plane,
    ] {
        let scene = scene(primitive, [100, 150, 200, 128]);
        let cel = scene.render([32, 32]).unwrap();
        assert!(cel.pixels().iter().any(|pixel| pixel[3] == 128));
        assert!(
            cel.pixels()
                .iter()
                .all(|pixel| pixel[3] == 0 || pixel[3] == 128)
        );
    }
}

#[test]
fn hidden_and_fully_transparent_objects_do_not_render_or_capture_hits() {
    let mut scene = scene(Primitive3d::Cube, [200, 100, 50, 255]);
    scene.objects[0].visible = false;
    assert!(
        scene
            .render([32, 32])
            .unwrap()
            .pixels()
            .iter()
            .all(|pixel| *pixel == [0; 4])
    );
    assert_eq!(scene.hit_test([32, 32], Point::new(16, 16)), None);
    scene.objects[0].visible = true;
    scene.objects[0].color[3] = 0;
    assert!(
        scene
            .render([32, 32])
            .unwrap()
            .pixels()
            .iter()
            .all(|pixel| *pixel == [0; 4])
    );
    assert_eq!(scene.hit_test([32, 32], Point::new(16, 16)), None);
}

#[test]
fn transformations_camera_controls_and_screen_movement_change_the_projection() {
    let mut scene = scene(Primitive3d::Cube, [200, 100, 50, 255]);
    let original = scene.render([64, 64]).unwrap();
    scene.objects[0].rotation = [20, 45, 35];
    assert_ne!(scene.render([64, 64]).unwrap(), original);
    scene.objects[0].rotation = [0; 3];
    scene.camera.zoom = 200;
    let zoomed = scene.render([64, 64]).unwrap();
    assert!(
        zoomed.pixels().iter().filter(|p| p[3] > 0).count()
            > original.pixels().iter().filter(|p| p[3] > 0).count()
    );
    scene.camera.offset = [5, -3];
    assert_eq!(scene.project([64, 64], [0; 3]), Point::new(37, 29));
    let delta = Point::new(13, -7);
    let start = scene.project([64, 64], [0; 3]);
    let moved = scene.project([64, 64], scene.screen_delta(delta));
    assert!((moved.x - start.x - delta.x).abs() <= 2);
    assert!((moved.y - start.y - delta.y).abs() <= 2);
    scene.camera.yaw = -45;
    scene.camera.pitch = -30;
    assert_ne!(scene.render([64, 64]).unwrap(), zoomed);
}

#[test]
fn invalid_scene_values_fail_before_rendering_or_hit_testing() {
    let base = scene(Primitive3d::Cube, [255; 4]);
    let mut cases = Vec::new();
    let mut invalid = base.clone();
    invalid.objects[0].size[0] = 0;
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.objects[0].position[0] = i32::MIN;
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.objects[0].rotation[2] = 361;
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.objects[0].name = "bad\nname".into();
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.objects.push(invalid.objects[0].clone());
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.camera.zoom = 0;
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.camera.pitch = 90;
    cases.push(invalid);
    let mut invalid = base.clone();
    invalid.camera.offset[0] = i32::MAX;
    cases.push(invalid);
    for invalid in cases {
        assert_eq!(invalid.validate(), Err(EngineError::InvalidScene3d));
        assert_eq!(invalid.render([32, 32]), Err(EngineError::InvalidScene3d));
        assert_eq!(invalid.hit_test([32, 32], Point::new(16, 16)), None);
    }
    assert!(base.render([0, 32]).is_err());
    assert_eq!(base.hit_test([32, 32], Point::new(-1, 16)), None);
}

#[test]
fn raster_work_is_bounded_before_large_projected_surfaces_allocate() {
    let mut scene = scene(Primitive3d::Sphere, [255; 4]);
    scene.objects[0].size = [4096; 3];
    scene.camera.zoom = 800;
    assert!(matches!(
        scene.render([4096, 4096]),
        Err(EngineError::RasterWorkLimitExceeded { .. })
    ));
    assert!(matches!(
        scene.estimated_work([4096, 4096]),
        Err(EngineError::RasterWorkLimitExceeded { .. })
    ));
    scene.objects[0].size = [16; 3];
    scene.camera.zoom = 100;
    assert!(scene.estimated_work([32, 32]).unwrap() > 32 * 32);
}

#[test]
fn offscreen_objects_clip_cleanly_and_empty_scene_is_transparent() {
    let mut scene = scene(Primitive3d::Sphere, [255; 4]);
    scene.objects[0].position = [8192, 8192, 8192];
    assert!(
        scene
            .render([8, 8])
            .unwrap()
            .pixels()
            .iter()
            .all(|pixel| *pixel == [0; 4])
    );
    assert_eq!(scene.hit_test([8, 8], Point::new(4, 4)), None);
    let offscreen_work = scene.estimated_work([8, 8]).unwrap();
    let empty_work = Scene3d::default().estimated_work([8, 8]).unwrap();
    assert!(offscreen_work > empty_work);
    let mut another = scene.objects[0].clone();
    another.id = 2;
    scene.objects.push(another);
    assert_eq!(
        scene.estimated_work([8, 8]).unwrap() - empty_work,
        (offscreen_work - empty_work) * 2
    );
    assert!(
        Scene3d::default()
            .render([1, 1])
            .unwrap()
            .pixels()
            .iter()
            .all(|pixel| *pixel == [0; 4])
    );
}
