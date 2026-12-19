//! Local release check. No startup recovery scan, network, file dialogs or user data.
use crate::{Edit, Key, Output, PixelForgeApp, Point, panels};
use eframe::egui::{Context, Modifiers, PointerButton};
use pixelforge_formats::Result;

// Exercise the same actions and file paths as the interactive editor. A failed
// check must return a nonzero process exit code even in an optimized build.
pub(super) fn offline_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let project = dir.path().join("sprite.pxf");
    let image = dir.path().join("frame.png");
    let ctx = Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    #[cfg(feature = "builtin-ai")]
    assert!(!app.assistant.enabled());
    let at = Point::new(2, 3);
    let ink = app.colors.get(0);
    app.begin(PointerButton::Primary, at);
    app.finish();
    assert_eq!(app.editor.cel().get(at), Some(ink));
    app.shortcut(Key::Z, Modifiers::COMMAND, &ctx);
    assert_eq!(app.editor.cel().get(at), Some([0; 4]));
    app.shortcut(Key::Y, Modifiers::COMMAND, &ctx);
    assert_eq!(app.editor.cel().get(at), Some(ink));
    app.shortcut(Key::N, Modifiers::COMMAND | Modifiers::SHIFT, &ctx);
    app.shortcut(Key::F, Modifiers::SHIFT, &ctx);
    app.apply(Edit::SetDuration(230));
    let second = Point::new(5, 6);
    app.begin(PointerButton::Primary, second);
    app.finish();
    let expected = app.editor.project();
    assert_eq!((expected.frames.len(), expected.layers.len()), (2, 2));
    assert_eq!((expected.active_frame, expected.active_layer), (1, 1));
    assert_eq!(expected.frames[0].cels[1].cel.get(second), Some([0; 4]));
    assert_eq!(expected.frames[1].cels[0].cel.get(second), Some([0; 4]));
    assert_eq!(expected.frames[1].cels[1].cel.get(second), Some(ink));
    assert_eq!(expected.frames[1].duration_ms, 230);
    let composite = app.editor.composite();
    assert_eq!(composite.get(at), Some(ink));
    assert_eq!(composite.get(second), Some(ink));
    app.write_path(Output::Project, &project)?;
    assert!(!app.dirty());
    let mut reopened = PixelForgeApp::new([1, 1]);
    reopened.open_path(&project)?;
    assert!(reopened.editor.project() == expected);
    let output = ctx.run(Default::default(), |ctx| reopened.show(ctx));
    assert!(!output.shapes.is_empty());
    reopened.write_path(Output::Png, &image)?;
    reopened.open_path(&image)?;
    assert!(reopened.editor.composite() == composite);
    #[cfg(feature = "builtin-ai")]
    assert!(!reopened.assistant.enabled());
    Ok(())
}

#[test]
fn packaged_editor_check() -> Result<()> {
    offline_edit()
}
