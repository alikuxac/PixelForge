use super::*;
use crate::{
    Edit, Output,
    files::Replace,
    tests::{bounds, click, frame},
};
use pixelforge_formats::load_pxf;

fn launch(root: &Path) -> PixelForgeApp {
    let mut app = PixelForgeApp::new([8, 8]);
    app.enable_recovery(Ok(root.join("Recovery")));
    app
}

fn tick(app: &mut PixelForgeApp, now: Instant) {
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| app.poll_recovery(ctx, now));
}

fn finish(app: &mut PixelForgeApp, now: Instant) {
    let job = &app.recovery.as_ref().unwrap().pending.as_ref().unwrap().job;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !job.is_finished() {
        assert!(Instant::now() < deadline, "recovery job timed out");
        thread::sleep(Duration::from_millis(1));
    }
    tick(app, now);
}

fn snapshot(app: &mut PixelForgeApp) -> PathBuf {
    let now = Instant::now();
    tick(app, now);
    tick(app, now + INTERVAL);
    finish(app, now + INTERVAL);
    app.recovery
        .as_ref()
        .unwrap()
        .current
        .as_ref()
        .unwrap()
        .path
        .clone()
}

fn choose(app: &mut PixelForgeApp, label: &str) {
    let size = [820., 560.];
    let ctx = egui::Context::default();
    crate::panels::theme(&ctx);
    for _ in 0..3 {
        frame(app, &ctx, size, vec![]);
    }
    let mut output = frame(app, &ctx, size, vec![]);
    // Pick the modal's Save button, which is painted after the toolbar's.
    output.shapes.reverse();
    let button = bounds(&output, label);
    click(app, &ctx, size, button.center());
}

#[test]
fn import_recovery_is_untitled_locked_and_preserves_the_source() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let path = root.join("glider.pxo");
    let original = include_bytes!("../../../formats/tests/fixtures/glider.pxo");
    fs::write(&path, original)?;
    let mut app = launch(root);
    app.open_path(&path)?;
    let expected = app.editor.project();
    let draft = snapshot(&mut app);
    assert!(launch(root).dialog.is_none());
    drop(app);
    let mut app = launch(root);
    assert!(launch(root).dialog.is_none());
    choose(&mut app, "Recover");
    assert!(app.dialog.is_none() && app.dirty() && !app.files.has_path());
    assert_eq!(app.editor.project(), expected);
    assert!(app.write_path(Output::Project, &draft).is_err());
    assert!(draft.exists());
    assert!(launch(root).dialog.is_none());
    app.write_path(Output::Project, &root.join("restored.pxf"))?;
    assert!(!app.dirty() && !draft.exists());
    assert_eq!(fs::read(path)?, original);
    Ok(())
}

#[test]
fn palette_only_edits_recover_and_invalid_replacement_preserves_the_draft() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut app = launch(root);
    let original = root.join("original.pxf");
    app.write_path(Output::Project, &original)?;
    let before = fs::read(&original)?;
    app.colors.custom.push([1, 2, 3, 4]);
    let draft = snapshot(&mut app);
    assert_eq!(load_pxf(File::open(&draft)?)?.palette, app.colors.custom);
    app.replace(Replace::Open(root.join("missing.pxf")));
    choose(&mut app, "Don't save");
    assert!(matches!(app.dialog, Some(Dialog::Notice(..))));
    assert!(app.dirty() && draft.exists());
    drop(app);
    let mut app = launch(root);
    choose(&mut app, "Later");
    assert!(!app.dirty() && draft.exists());
    let mut app = launch(root);
    choose(&mut app, "Recover");
    assert_eq!(app.colors.custom, [[1, 2, 3, 4]]);
    app.replace(Replace::CloseWindow);
    choose(&mut app, "Don't save");
    assert!(!draft.exists());
    assert_eq!(fs::read(original)?, before);
    Ok(())
}

#[test]
fn periodic_work_is_bounded_and_late_writes_cannot_revive_a_draft() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut app = launch(root);
    let now = Instant::now();
    tick(&mut app, now);
    assert!(app.recovery.as_ref().unwrap().due.is_none());
    app.apply(Edit::AddFrame);
    tick(&mut app, now);
    app.apply(Edit::AddLayer);
    tick(&mut app, now + INTERVAL / 2);
    assert!(app.recovery.as_ref().unwrap().pending.is_none());
    let t = now + INTERVAL;
    tick(&mut app, t);
    finish(&mut app, t);
    let draft = app
        .recovery
        .as_ref()
        .unwrap()
        .current
        .as_ref()
        .unwrap()
        .path
        .clone();
    assert_eq!(
        load_pxf(File::open(&draft)?)?.editor.project(),
        app.editor.project()
    );
    tick(&mut app, t + INTERVAL);
    assert!(app.recovery.as_ref().unwrap().due.is_none());
    app.history(false);
    app.history(false);
    tick(&mut app, t + INTERVAL);
    assert!(!draft.exists());
    app.history(true);
    tick(&mut app, t + INTERVAL);
    tick(&mut app, t + INTERVAL * 2);
    app.write_path(Output::Project, &root.join("clean.pxf"))?;
    finish(&mut app, t + INTERVAL * 2);
    assert!(fs::read_dir(root.join("Recovery"))?.next().is_none());
    Ok(())
}

#[test]
fn corrupt_or_unrelated_files_are_preserved_until_explicit_discard() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join("Recovery");
    fs::create_dir(&dir)?;
    let bad = dir.join(format!("recovery-{}.pxf", Uuid::new_v4()));
    let unrelated = dir.join("other.pxf");
    fs::write(&bad, b"truncated")?;
    fs::write(&unrelated, b"leave alone")?;
    let mut app = launch(root);
    choose(&mut app, "Recover");
    assert!(matches!(app.dialog, Some(Dialog::Notice(..))));
    assert!(!app.dirty() && bad.exists());
    let mut app = launch(root);
    choose(&mut app, "Discard recovery file");
    assert!(app.dialog.is_none() && !bad.exists());
    assert_eq!(fs::read(unrelated)?, b"leave alone");
    Ok(())
}

#[test]
fn failed_background_write_warns_keeps_the_last_copy_and_retries() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut app = launch(temp.path());
    app.apply(Edit::AddFrame);
    let draft = snapshot(&mut app);
    let before = fs::read(&draft)?;
    // Point temporary file creation at a file, even when running as administrator.
    app.recovery.as_mut().unwrap().dir = draft.clone();
    app.apply(Edit::AddLayer);
    let now = Instant::now();
    tick(&mut app, now);
    tick(&mut app, now + INTERVAL);
    finish(&mut app, now + INTERVAL);
    assert!(matches!(app.dialog.take(), Some(Dialog::Notice(..))));
    assert_eq!(fs::read(&draft)?, before);
    app.recovery.as_mut().unwrap().dir = temp.path().join("Recovery");
    tick(&mut app, now + INTERVAL * 2);
    finish(&mut app, now + INTERVAL * 2);
    assert_eq!(
        load_pxf(File::open(&draft)?)?.editor.project(),
        app.editor.project()
    );
    assert!(!app.recovery.as_ref().unwrap().failed);
    Ok(())
}

#[test]
fn skipping_one_of_two_abandoned_sessions_preserves_the_other() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut one = launch(temp.path());
    let mut two = launch(temp.path());
    one.apply(Edit::AddFrame);
    two.apply(Edit::AddLayer);
    let first = snapshot(&mut one);
    let second = snapshot(&mut two);
    assert_ne!(first, second);
    drop((one, two));
    let mut app = launch(temp.path());
    let Some(Dialog::Recover(draft)) = &app.dialog else {
        panic!("missing draft");
    };
    let skipped = draft.path.clone();
    choose(&mut app, "Skip this file");
    choose(&mut app, "Discard recovery file");
    assert!(skipped.exists());
    assert_ne!(first.exists(), second.exists());
    Ok(())
}

#[test]
fn abrupt_exit_releases_the_lock_and_preserves_the_last_published_snapshot() -> Result<()> {
    const CHILD_ROOT: &str = "PIXELFORGE_TEST_INTERRUPTED_SESSION";
    const EXIT_CODE: i32 = 93;
    if let Some(root) = env::var_os(CHILD_ROOT) {
        let root = Path::new(&root);
        let mut app = launch(root);
        app.apply(Edit::AddFrame);
        app.apply(Edit::SetDuration(250));
        snapshot(&mut app);
        assert!(launch(root).dialog.is_none());
        app.apply(Edit::SetDuration(400));
        let now = Instant::now();
        tick(&mut app, now);
        tick(&mut app, now + INTERVAL);
        assert!(app.recovery.as_ref().unwrap().pending.is_some());
        // Exit without running destructors or publishing the second snapshot.
        std::process::exit(EXIT_CODE);
    }

    let temp = tempfile::tempdir()?;
    let status = std::process::Command::new(env::current_exe()?)
        .args(["--exact", thread::current().name().unwrap()])
        .env(CHILD_ROOT, temp.path())
        .status()?;
    assert_eq!(status.code(), Some(EXIT_CODE));
    let mut app = launch(temp.path());
    choose(&mut app, "Recover");
    assert!(app.dirty() && !app.files.has_path());
    assert_eq!(app.editor.frame_count(), 2);
    assert_eq!(app.editor.frame_duration(1)?, 250);
    app.write_path(Output::Project, &temp.path().join("recovered.pxf"))?;
    assert!(launch(temp.path()).dialog.is_none());
    Ok(())
}

#[test]
fn manual_open_claims_only_managed_files_and_rejects_active_drafts() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let mut app = launch(root);
    app.apply(Edit::AddFrame);
    let draft = snapshot(&mut app);
    let snapshot_bytes = fs::read(&draft)?;
    let unrelated = root.join("Recovery/other.pxf");
    fs::copy(&draft, &unrelated)?;
    assert!(launch(root).open_path(&draft).is_err());
    app.apply(Edit::AddLayer);
    let before = app.editor.project();
    app.replace(Replace::Open(draft.clone()));
    choose(&mut app, "Don't save");
    assert!(matches!(app.dialog, Some(Dialog::Notice(..))));
    assert_eq!(app.editor.project(), before);
    assert_eq!(fs::read(&draft)?, snapshot_bytes);
    drop(app);
    let mut app = launch(root);
    choose(&mut app, "Later");
    app.open_path(&draft)?;
    assert!(app.dirty() && !app.files.has_path());
    assert!(launch(root).dialog.is_none());
    app.write_path(Output::Project, &root.join("restored.pxf"))?;
    assert!(!draft.exists() && launch(root).dialog.is_none());
    app.open_path(&unrelated)?;
    app.replace(Replace::New([4, 4]));
    assert_eq!(fs::read(unrelated)?, snapshot_bytes);
    Ok(())
}

#[cfg(windows)]
#[test]
fn locked_draft_requires_explicit_close_after_save_or_discard() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    for save in [true, false] {
        let temp = tempfile::tempdir()?;
        let mut app = launch(temp.path());
        let path = temp.path().join("original.pxf");
        app.write_path(Output::Project, &path)?;
        app.apply(Edit::AddFrame);
        let draft = snapshot(&mut app);
        let _held = File::options().read(true).share_mode(1).open(&draft)?;
        app.replace(Replace::CloseWindow);
        choose(&mut app, if save { "Save changes" } else { "Don't save" });
        assert!(!app.files.closing());
        assert!(
            matches!(&app.dialog, Some(Dialog::CloseWarning(message)) if message.contains("next launch"))
        );
        assert_eq!(
            load_pxf(File::open(&path)?)?.editor.frame_count(),
            if save { 2 } else { 1 }
        );
        assert_eq!(app.dirty(), !save);
        assert!(draft.exists());
        choose(&mut app, "Close anyway");
        assert!(app.files.closing());
    }
    Ok(())
}
