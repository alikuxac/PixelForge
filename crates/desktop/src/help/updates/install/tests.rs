use super::*;

#[test]
fn checksum_requires_one_exact_filename_and_a_sha256_digest() {
    let hash = "a".repeat(64);
    let manifest = format!("{hash}  app.zip\n{}  other.zip\n", "b".repeat(64));
    assert_eq!(checksum(&manifest, "app.zip").unwrap(), hash);
    assert!(checksum(&manifest, "pp.zip").is_err());
    assert!(checksum("1234  app.zip\n", "app.zip").is_err());
    assert!(checksum(&format!("{manifest}{hash}  app.zip\n"), "app.zip").is_err());
    let digest = hex_digest(&Sha256::digest(b"verified package"));
    assert_ne!(digest, hex_digest(&Sha256::digest(b"tampered package")));
    assert_eq!(
        checksum(&format!("{digest}  app.zip\n"), "app.zip").unwrap(),
        digest
    );
}

fn archive(path: &Path, name: &str, bytes: &[u8]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    zip.start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(bytes).unwrap();
    zip.finish().unwrap();
}

#[test]
fn extraction_accepts_a_package_and_rejects_paths_outside_staging() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("app.zip");
    let output = dir.path().join("output");
    archive(&zip, "app/pixelforge.exe", b"new build");
    extract(&zip, &output).unwrap();
    assert_eq!(
        fs::read(output.join("app/pixelforge.exe")).unwrap(),
        b"new build"
    );
    for path in [
        "../escaped.txt",
        "app/../../escaped.txt",
        "C:/escaped.txt",
        "app\\escaped.txt",
    ] {
        archive(&zip, path, b"unsafe");
        assert!(extract(&zip, &dir.path().join("unsafe")).is_err(), "{path}");
        assert!(!dir.path().join("escaped.txt").exists());
    }
}

#[test]
fn changing_source_cancels_a_staged_update_without_applying_it() {
    let dir = tempfile::Builder::new()
        .prefix("pixelforge-update-test-")
        .tempdir()
        .unwrap();
    let stage = dir.path().to_owned();
    let mut installer = Installer {
        prepared: Some(Prepared {
            workspace: Some(dir),
            destination: Destination {
                mode: "portable",
                target: PathBuf::from("unused"),
                executable: PathBuf::from("unused/pixelforge.exe"),
            },
            package: stage.join("app.zip"),
            payload: stage.join("payload"),
        }),
        ..Default::default()
    };
    assert!(installer.busy());
    installer.reset();
    assert!(!stage.exists());
    assert!(!installer.busy() && !installer.take_requested());
}

#[test]
fn restart_to_update_asks_to_save_unsaved_work_and_cancel_keeps_the_app_open() {
    use crate::{
        Dialog, PixelForgeApp,
        files::Replace,
        tests::{bounds, click, frame},
    };
    let ctx = egui::Context::default();
    crate::panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    app.apply(pixelforge_engine::Edit::AddLayer);
    let revision = app.editor.revision();
    let workspace = tempfile::Builder::new()
        .prefix("pixelforge-update-test-")
        .tempdir()
        .unwrap();
    let stage = workspace.path().to_owned();
    app.updates.installer.prepared = Some(Prepared {
        workspace: Some(workspace),
        destination: Destination {
            mode: "portable",
            target: stage.join("app"),
            executable: stage.join("app/pixelforge.exe"),
        },
        package: stage.join("app.zip"),
        payload: stage.join("payload"),
    });
    app.dialog = Some(Dialog::Updates);
    let size = [820., 560.];
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    let restart = bounds(&output, "Restart and update");
    assert!(restart.bottom() <= size[1]);
    assert!(bounds(&output, "Close").bottom() <= size[1]);
    click(&mut app, &ctx, size, restart.center());
    assert!(matches!(app.dialog, Some(Dialog::Confirm(Replace::Update))));
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    let pos = bounds(&output, "Cancel").center();
    click(&mut app, &ctx, size, pos);
    assert!(!app.files.closing());
    assert_eq!(app.editor.revision(), revision);
    assert!(app.dirty());
}

#[test]
fn internal_restart_close_is_sent_even_without_an_open_dialog() {
    let ctx = egui::Context::default();
    let mut app = crate::PixelForgeApp::new([8, 8]);
    app.replace(crate::files::Replace::CloseWindow);
    assert!(app.files.closing() && app.dialog.is_none());
    let output = crate::tests::frame(&mut app, &ctx, [820., 560.], vec![]);
    assert!(output.viewport_output.values().any(|viewport| {
        viewport
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Close))
    }));
}

#[cfg(windows)]
fn helper_fixture(conflict: bool) -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("portable app with spaces");
    fs::create_dir_all(&app).unwrap();
    fs::write(app.join("pixelforge.exe"), "previous editor").unwrap();
    fs::write(app.join("A.txt"), "previous notice").unwrap();
    fs::write(app.join("artwork.pxf"), "private project").unwrap();
    let stage = root.path().join("pixelforge-update-test with spaces");
    let payload = stage.join("payload/package");
    fs::create_dir_all(&payload).unwrap();
    fs::write(payload.join("pixelforge.exe"), "new editor").unwrap();
    fs::write(payload.join("A.txt"), "new notice").unwrap();
    fs::write(payload.join("pixelforge-mcp.exe"), "new bridge").unwrap();
    if conflict {
        fs::create_dir(app.join("z-conflict.txt")).unwrap();
        fs::write(app.join("z-conflict.txt/private.pxf"), "keep me").unwrap();
        fs::write(payload.join("z-conflict.txt"), "conflicting update file").unwrap();
    }
    let script = stage.join("Apply-DesktopUpdate.ps1");
    fs::write(&script, WINDOWS_HELPER).unwrap();
    let plan = stage.join("plan.json");
    let error_file = root.path().join("settings/update-error.txt");
    let json = serde_json::json!({"pid":2147483647u32, "stage":stage, "target":app,
        "executable":app.join("pixelforge.exe"), "previous_executable":app.join("pixelforge.exe"),
        "mode":"portable", "package":stage.join("app.zip"), "payload":payload,
        "error_file":error_file, "ready":stage.join("ready")});
    fs::write(&plan, json.to_string()).unwrap();
    (root, app, script, plan)
}

#[cfg(windows)]
fn run_helper(script: &Path, plan: &Path) -> std::process::Output {
    use std::os::windows::process::CommandExt;
    Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script)
        .arg("-Plan")
        .arg(plan)
        .arg("-NoRestart")
        .output()
        .unwrap()
}

#[cfg(windows)]
#[test]
fn windows_update_command_handles_canonical_staging_paths() {
    let root = tempfile::tempdir().unwrap();
    let canonical = fs::canonicalize(root.path()).unwrap();
    let workspace = tempfile::Builder::new()
        .prefix("pixelforge-update-beta with spaces-")
        .tempdir_in(&canonical)
        .unwrap();
    let target = canonical.join("portable ' tranh tiếng Việt");
    let payload = workspace.path().join("payload");
    fs::create_dir(&target).unwrap();
    fs::create_dir(&payload).unwrap();
    fs::write(target.join("pixelforge.exe"), b"old editor").unwrap();
    fs::write(target.join("artwork.pxf"), b"private project").unwrap();
    fs::write(payload.join("pixelforge.exe"), b"new editor").unwrap();
    let error_file = canonical.join("update-error.txt");
    let prepared = Prepared {
        package: workspace.path().join("app.zip"),
        payload,
        workspace: Some(workspace),
        destination: Destination {
            mode: "portable",
            executable: target.join("pixelforge.exe"),
            target: target.clone(),
        },
    };
    let output = prepared
        .command(&error_file, 2_147_483_647)
        .unwrap()
        .arg("-NoRestart")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}: {} {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(target.join("pixelforge.exe")).unwrap(),
        b"new editor"
    );
    assert_eq!(
        fs::read(target.join("artwork.pxf")).unwrap(),
        b"private project"
    );
    assert!(!error_file.exists());
}

#[cfg(windows)]
#[test]
fn windows_portable_update_replaces_files_and_preserves_projects() {
    let (root, app, script, plan) = helper_fixture(false);
    let output = run_helper(&script, &plan);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(app.join("pixelforge.exe")).unwrap(),
        "new editor"
    );
    assert_eq!(
        fs::read_to_string(app.join("pixelforge-mcp.exe")).unwrap(),
        "new bridge"
    );
    assert_eq!(
        fs::read_to_string(app.join("artwork.pxf")).unwrap(),
        "private project"
    );
    assert!(!root.path().join("settings/update-error.txt").exists());
    assert!(!script.parent().unwrap().exists());
}

#[cfg(windows)]
#[test]
fn windows_failed_update_restores_every_changed_file_and_keeps_user_data() {
    let (root, app, script, plan) = helper_fixture(true);
    let output = run_helper(&script, &plan);
    assert!(!output.status.success());
    assert_eq!(
        fs::read_to_string(app.join("pixelforge.exe")).unwrap(),
        "previous editor"
    );
    assert_eq!(
        fs::read_to_string(app.join("A.txt")).unwrap(),
        "previous notice"
    );
    assert!(!app.join("pixelforge-mcp.exe").exists());
    assert_eq!(
        fs::read_to_string(app.join("artwork.pxf")).unwrap(),
        "private project"
    );
    assert_eq!(
        fs::read_to_string(app.join("z-conflict.txt/private.pxf")).unwrap(),
        "keep me"
    );
    assert!(
        fs::read_to_string(root.path().join("settings/update-error.txt"))
            .unwrap()
            .contains("conflicts")
    );
}

#[cfg(windows)]
#[test]
fn windows_helper_rejects_an_unsafe_root_before_acknowledging() {
    let (_root, _app, script, plan) = helper_fixture(false);
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    json["target"] = serde_json::json!("C:\\");
    fs::write(&plan, json.to_string()).unwrap();
    let output = run_helper(&script, &plan);
    assert!(!output.status.success());
    assert!(!script.parent().unwrap().join("ready").exists());
}
