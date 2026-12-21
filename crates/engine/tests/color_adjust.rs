use pixelforge_engine::{
    Cel, Command, Edit, Editor, Point, Rgba, Selection, adjust_brightness_contrast,
    adjust_color_balance,
};

const CLEAR: Rgba = [0; 4];
const ORIGIN: Point = Point::new(0, 0);

fn blank(w: u32, h: u32) -> Editor {
    Editor::new(Cel::new(w, h, ORIGIN).unwrap())
}

fn dot(at: Point, color: Rgba) -> Command {
    Command::Line {
        from: at,
        to: at,
        color,
    }
}

#[test]
fn brightness_contrast_identity_returns_the_same_pixel() {
    for pixel in [[0, 0, 0, 255], [255, 255, 255, 255], [12, 128, 240, 255]] {
        assert_eq!(adjust_brightness_contrast(pixel, 0, 0), pixel);
    }
}

#[test]
fn brightness_pushes_channels_to_the_ends() {
    assert_eq!(
        adjust_brightness_contrast([10, 120, 200, 255], 100, 0),
        [255, 255, 255, 255]
    );
    assert_eq!(
        adjust_brightness_contrast([10, 120, 200, 255], -100, 0),
        [0, 0, 0, 255]
    );
    // Half brightness lifts a 100 by 127.5 -> 228.
    assert_eq!(
        adjust_brightness_contrast([100, 100, 100, 255], 50, 0),
        [228, 228, 228, 255]
    );
}

#[test]
fn contrast_pivots_around_mid_grey() {
    // Full contrast splits channels at mid grey.
    assert_eq!(
        adjust_brightness_contrast([127, 128, 200, 255], 0, 100),
        [0, 255, 255, 255]
    );
    // Full negative contrast flattens everything to mid grey.
    assert_eq!(
        adjust_brightness_contrast([0, 128, 255, 255], 0, -100),
        [128, 128, 128, 255]
    );
}

#[test]
fn brightness_contrast_keeps_alpha_and_transparent_pixels() {
    assert_eq!(adjust_brightness_contrast([10, 20, 30, 77], 40, 20)[3], 77);
    assert_eq!(adjust_brightness_contrast(CLEAR, 100, 100), CLEAR);
}

#[test]
fn color_balance_shifts_each_channel_independently() {
    assert_eq!(
        adjust_color_balance([100, 100, 100, 255], 100, 0, -100),
        [255, 100, 0, 255]
    );
    // 10% of 255 is 25.5, rounded to 26.
    assert_eq!(
        adjust_color_balance([100, 100, 100, 255], 10, -10, 0),
        [126, 74, 100, 255]
    );
    assert_eq!(
        adjust_color_balance([1, 2, 3, 255], 0, 0, 0),
        [1, 2, 3, 255]
    );
}

#[test]
fn color_balance_keeps_alpha_and_transparent_pixels() {
    assert_eq!(adjust_color_balance([10, 20, 30, 9], 50, 50, 50)[3], 9);
    assert_eq!(adjust_color_balance(CLEAR, 100, 100, 100), CLEAR);
}

#[test]
fn brightness_contrast_edit_clips_to_the_selection() {
    let mut editor = blank(3, 1);
    editor
        .apply(&[
            dot(Point::new(0, 0), [100, 100, 100, 255]),
            dot(Point::new(1, 0), [100, 100, 100, 255]),
            dot(Point::new(2, 0), [100, 100, 100, 255]),
        ])
        .unwrap();
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(1, 0), Point::new(1, 0)).unwrap(),
        ))
        .unwrap();
    editor
        .edit(&Edit::AdjustBrightnessContrast {
            brightness: 50,
            contrast: 0,
        })
        .unwrap();
    assert_eq!(
        editor.cel().get(Point::new(0, 0)),
        Some([100, 100, 100, 255])
    );
    assert_eq!(
        editor.cel().get(Point::new(1, 0)),
        Some([228, 228, 228, 255])
    );
    assert_eq!(
        editor.cel().get(Point::new(2, 0)),
        Some([100, 100, 100, 255])
    );
}

#[test]
fn color_balance_edit_clips_to_the_selection() {
    let mut editor = blank(3, 1);
    editor
        .apply(&[
            dot(Point::new(0, 0), [100, 100, 100, 255]),
            dot(Point::new(1, 0), [100, 100, 100, 255]),
            dot(Point::new(2, 0), [100, 100, 100, 255]),
        ])
        .unwrap();
    editor
        .set_selection(Some(
            Selection::rectangle(Point::new(2, 0), Point::new(2, 0)).unwrap(),
        ))
        .unwrap();
    editor
        .edit(&Edit::AdjustColorBalance {
            red: 100,
            green: 0,
            blue: -100,
        })
        .unwrap();
    assert_eq!(
        editor.cel().get(Point::new(0, 0)),
        Some([100, 100, 100, 255])
    );
    assert_eq!(editor.cel().get(Point::new(2, 0)), Some([255, 100, 0, 255]));
}

#[test]
fn color_adjustments_respect_layer_lock_and_visibility() {
    let mut editor = blank(2, 2);
    editor
        .apply(&[dot(Point::new(0, 0), [100, 100, 100, 255])])
        .unwrap();
    editor.edit(&Edit::SetLocked(true)).unwrap();
    assert_eq!(
        editor.edit(&Edit::AdjustBrightnessContrast {
            brightness: 10,
            contrast: 0
        }),
        Err(pixelforge_engine::EngineError::LockedLayer)
    );
    editor.edit(&Edit::SetLocked(false)).unwrap();
    editor.edit(&Edit::SetVisible(false)).unwrap();
    assert_eq!(
        editor.edit(&Edit::AdjustColorBalance {
            red: 10,
            green: 0,
            blue: 0
        }),
        Err(pixelforge_engine::EngineError::HiddenLayer)
    );
}

#[test]
fn color_adjustments_undo_and_redo_as_single_steps() {
    let mut editor = blank(2, 2);
    editor
        .apply(&[dot(Point::new(0, 0), [100, 100, 100, 255])])
        .unwrap();
    let before = editor.composite();
    let revision = editor.revision();
    editor
        .edit(&Edit::AdjustBrightnessContrast {
            brightness: 50,
            contrast: 0,
        })
        .unwrap();
    assert_eq!(editor.revision(), revision + 1);
    assert_eq!(
        editor.composite().get(Point::new(0, 0)),
        Some([228, 228, 228, 255])
    );
    assert!(editor.undo());
    assert_eq!(editor.composite(), before);
    assert!(editor.redo());
    assert_eq!(
        editor.composite().get(Point::new(0, 0)),
        Some([228, 228, 228, 255])
    );
}

#[test]
fn brightness_contrast_and_color_balance_chain_in_one_batch() {
    let mut editor = blank(2, 2);
    editor
        .apply(&[dot(Point::new(0, 0), [100, 100, 100, 255])])
        .unwrap();
    let batch = editor
        .prepare_batch(&[
            Edit::AdjustBrightnessContrast {
                brightness: 50,
                contrast: 0,
            },
            Edit::AdjustColorBalance {
                red: 100,
                green: 0,
                blue: -100,
            },
        ])
        .unwrap();
    assert!(editor.accept_batch(batch).unwrap());
    assert_eq!(
        editor.composite().get(Point::new(0, 0)),
        Some([255, 228, 0, 255])
    );
}
