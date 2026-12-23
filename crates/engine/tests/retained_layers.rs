use pixelforge_engine::{
    Cel, Command, Edit, Editor, EngineError, LayerContent, Point, Primitive3d, Scene3d, Shape3d,
};

fn editor() -> Editor {
    Editor::new(Cel::new(32, 32, Point::default()).unwrap())
}

fn scene() -> Scene3d {
    Scene3d {
        objects: vec![Shape3d::new(
            1,
            Primitive3d::Cube,
            [32, 32],
            [200, 120, 60, 255],
        )],
        ..Scene3d::default()
    }
}

#[test]
fn scene_edits_preview_then_accept_as_one_undoable_retained_change() {
    let mut editor = editor();
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    let before = editor.project();
    let edit = Edit::SetScene3d(scene());
    let preview = editor.preview_edit(&edit).unwrap();
    assert!(
        preview
            .composite()
            .pixels()
            .iter()
            .any(|pixel| pixel[3] > 0)
    );
    assert_eq!(editor.project(), before);
    let batch = editor.prepare_batch(&[edit]).unwrap();
    assert_eq!(batch.composite_frame(0).unwrap(), *preview.composite());
    editor.accept_batch(batch).unwrap();
    assert_eq!(
        editor.layers()[1].content(),
        &LayerContent::Scene3d(scene())
    );
    editor.project().validate().unwrap();
    assert!(editor.undo());
    assert_eq!(editor.project(), before);
    assert!(editor.redo());
    assert_eq!(
        editor.layers()[1].content(),
        &LayerContent::Scene3d(scene())
    );
}

#[test]
fn scene_properties_without_pixel_changes_still_create_history() {
    let mut editor = editor();
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    let initial = scene();
    editor.edit(&Edit::SetScene3d(initial.clone())).unwrap();
    let pixels = editor.composite();
    let revision = editor.revision();
    let mut renamed = initial.clone();
    renamed.objects[0].name = "Renamed cube".to_owned();
    assert!(editor.edit(&Edit::SetScene3d(renamed)).unwrap());
    assert_eq!(editor.composite(), pixels);
    assert_eq!(editor.revision(), revision + 1);
    editor.undo();
    assert_eq!(
        editor.layers()[1].content(),
        &LayerContent::Scene3d(initial)
    );
}

#[test]
fn scene_layers_keep_objects_in_new_duplicate_and_duplicated_layer_frames() {
    let mut editor = editor();
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    editor.edit(&Edit::SetScene3d(scene())).unwrap();
    let pixels = editor.composite();
    editor.edit(&Edit::AddFrame).unwrap();
    assert_eq!(
        editor.layers()[1].content(),
        &LayerContent::Scene3d(scene())
    );
    assert_eq!(editor.composite(), pixels);
    editor.edit(&Edit::DuplicateFrame).unwrap();
    editor.edit(&Edit::DuplicateLayer).unwrap();
    assert_eq!(
        editor.layers()[2].content(),
        &LayerContent::Scene3d(scene())
    );
    editor.project().validate().unwrap();
    editor.select_frame(0).unwrap();
    assert_eq!(
        editor.layers()[2].content(),
        &LayerContent::Scene3d(scene())
    );
}

#[test]
fn scene_edits_are_scoped_to_the_active_frame_and_rasterization_to_the_layer() {
    let mut editor = editor();
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    editor.edit(&Edit::SetScene3d(scene())).unwrap();
    editor.edit(&Edit::DuplicateFrame).unwrap();
    let mut moved = scene();
    moved.objects[0].position[0] = 5;
    editor.edit(&Edit::SetScene3d(moved.clone())).unwrap();
    let moved_pixels = editor.composite();
    editor.select_frame(0).unwrap();
    assert_eq!(
        editor.layers()[1].content(),
        &LayerContent::Scene3d(scene())
    );
    editor.select_frame(1).unwrap();
    assert_eq!(editor.layers()[1].content(), &LayerContent::Scene3d(moved));
    editor.edit(&Edit::RasterizeLayer).unwrap();
    assert_eq!(editor.composite(), moved_pixels);
    assert!(editor.layers()[1].content().is_raster());
    editor.select_frame(0).unwrap();
    assert!(editor.layers()[1].content().is_raster());
}

#[test]
fn invalid_scene_batches_leave_all_document_content_untouched() {
    let mut editor = editor();
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    let before = editor.project();
    let mut invalid = scene();
    invalid.objects.push(invalid.objects[0].clone());
    assert_eq!(
        editor
            .prepare_batch(&[Edit::SetScene3d(scene()), Edit::SetScene3d(invalid)])
            .unwrap_err(),
        EngineError::InvalidScene3d
    );
    assert_eq!(editor.project(), before);
    assert_eq!(
        editor.apply(&[Command::Line {
            from: Point::new(0, 0),
            to: Point::new(1, 1),
            color: [255; 4]
        }]),
        Err(EngineError::WrongLayerType)
    );
    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert_eq!(
        editor.edit(&Edit::SetScene3d(scene())),
        Err(EngineError::LockedLayer)
    );
    editor.edit(&Edit::SetLocked(false)).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(
        editor.edit(&Edit::SetScene3d(scene())),
        Err(EngineError::HiddenLayer)
    );
}

#[test]
fn raster_layers_reject_structured_setters_and_scene_layers_reject_tile_conversion() {
    let mut editor = editor();
    assert_eq!(
        editor.edit(&Edit::SetScene3d(scene())),
        Err(EngineError::WrongLayerType)
    );
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    assert_eq!(
        editor.edit(&Edit::ConvertToTilemap { tile_size: [8, 8] }),
        Err(EngineError::WrongLayerType)
    );
}

#[test]
fn project_regeneration_work_is_checked_before_raster_cache_validation() {
    let canvas = [256, 256];
    let mut editor = Editor::new(Cel::new(canvas[0], canvas[1], Point::default()).unwrap());
    editor.edit(&Edit::AddScene3dLayer).unwrap();
    let scene = Scene3d {
        objects: vec![Shape3d::new(
            1,
            Primitive3d::Sphere,
            canvas,
            [200, 120, 60, 255],
        )],
        ..Scene3d::default()
    };
    let work = scene.estimated_work(canvas).unwrap();
    editor.edit(&Edit::SetScene3d(scene)).unwrap();
    editor.select_layer(0).unwrap();
    editor.edit(&Edit::DeleteLayer).unwrap();
    let mut project = editor.project();
    let count = (pixelforge_engine::MAX_RASTER_WORK_PER_BATCH / work + 1) as usize;
    assert!(count <= pixelforge_engine::MAX_FRAMES);
    let mut frame = project.frames[0].clone();
    // An invalid cache would produce WrongLayerType if validation rasterized
    // before discovering the aggregate retained work exceeds the limit.
    frame.cels[0].cel = std::sync::Arc::new(Cel::new(1, 1, Point::default()).unwrap());
    project.frames = vec![frame; count];
    assert!(matches!(
        project.validate(),
        Err(EngineError::RasterWorkLimitExceeded { .. })
    ));
}
