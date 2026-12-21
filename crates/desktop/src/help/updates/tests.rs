use super::*;
use crate::{
    Dialog, PixelForgeApp,
    help::BETA_WARNING,
    tests::{bounds, click, frame},
};
use serde_json::json;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn beta(commit: &str, date: &str) -> Value {
    json!({"tag_name": format!("beta-{commit}"), "target_commitish": commit,
        "prerelease": true, "draft": false, "published_at": date, "assets": []})
}

fn attach(data: &mut Value, name: &str) {
    let tag = data["tag_name"].as_str().unwrap();
    let url = format!(
        "https://github.com/{}/releases/download/{tag}/{name}",
        release_repo()
    );
    data["assets"].as_array_mut().unwrap().push(json!({
        "name": name, "state": "uploaded", "browser_download_url": url
    }));
}

#[test]
fn official_source_and_both_channels_start_offline() {
    assert_eq!(release_repo(), "alikuxac/PixelForge");
    assert!(valid_repo(release_repo()));
    let mut updates = Updates::default();
    assert!(updates.pending.is_none() && updates.result.is_none());
    updates.set_channel(Channel::Stable);
    updates.set_channel(Channel::Beta);
    assert!(updates.pending.is_none() && updates.result.is_none());
    assert!(
        Channel::Stable
            .endpoint(release_repo(), 1)
            .ends_with("/releases/latest")
    );
    assert!(
        Channel::Beta
            .endpoint(release_repo(), 2)
            .ends_with("/releases?per_page=30&page=2")
    );
    for repo in [
        PLACEHOLDER,
        "",
        "a",
        "a/b/c",
        "a/..",
        "a/",
        "a/http:",
        "a/b?x",
        "a/b#x",
        "a/%2F",
    ] {
        updates.repo = repo.into();
        updates.start(&egui::Context::default());
        assert!(updates.pending.is_none());
    }
    assert!(valid_repo("art-tools/pixel_forge.rs"));
}

#[test]
fn stable_versions_compare_numerically_and_exclude_previews() {
    let parse = |tag| {
        parse_release(&json!({"tag_name":tag}), Channel::Stable, release_repo())
            .unwrap()
            .version
            .unwrap()
    };
    assert!(parse("v1.10.0") > parse("1.9.1"));
    for data in [
        json!({"tag_name":"v1.2.3-beta"}),
        json!({"tag_name":"v1.2.3", "draft":true}),
        json!({"tag_name":"v1.2.3", "prerelease":true}),
        json!({"tag_name":"latest"}),
        json!({}),
    ] {
        assert!(parse_release(&data, Channel::Stable, release_repo()).is_err());
    }
}

#[test]
fn beta_uses_the_latest_published_development_commit() {
    let releases = json!([
        beta(SHA, "2026-12-15T08:00:00Z"),
        {"tag_name":"v9.0.0", "prerelease":false},
        beta(OTHER_SHA, "2026-12-16T08:00:00Z"),
        {"tag_name":"v10.0.0-preview", "prerelease":true}
    ]);
    let release = latest_beta(&releases, release_repo()).unwrap().unwrap();
    assert_eq!(release.commit.as_deref(), Some(OTHER_SHA));
    assert_eq!(
        release.url(release_repo()),
        format!("{REPOSITORY}/releases/tag/beta-{OTHER_SHA}")
    );
    assert!(latest_beta(&json!([]), release_repo()).unwrap().is_none());
    assert!(latest_beta(&json!({}), release_repo()).is_err());
    for (key, value) in [
        ("draft", json!(true)),
        ("prerelease", json!(false)),
        ("target_commitish", json!("master")),
        ("tag_name", json!("beta-latest")),
        ("published_at", Value::Null),
    ] {
        let mut invalid = beta(SHA, "2026-12-16T08:00:00Z");
        invalid[key] = value;
        assert!(
            parse_release(&invalid, Channel::Beta, release_repo()).is_err(),
            "{key}"
        );
    }
}

#[test]
fn equal_app_versions_can_switch_channels_and_beta_builds_compare_commits() {
    let stable = parse_release(
        &json!({"tag_name":"v0.0.1"}),
        Channel::Stable,
        release_repo(),
    )
    .unwrap();
    let version = Version::parse("0.0.1").unwrap();
    assert!(stable.needs_update(Channel::Stable, Channel::Beta, &version, SHA));
    assert!(!stable.needs_update(Channel::Stable, Channel::Stable, &version, SHA));
    assert_eq!(
        stable.status(Channel::Stable, Channel::Beta, &version, SHA),
        "Switch to Stable 0.0.1."
    );
    assert!(
        stable
            .status(Channel::Stable, Channel::Stable, &version, SHA)
            .contains("up to date")
    );
    let beta = parse_release(
        &beta(SHA, "2026-12-16T08:00:00Z"),
        Channel::Beta,
        release_repo(),
    )
    .unwrap();
    assert!(!beta.needs_update(Channel::Beta, Channel::Beta, &version, SHA));
    assert!(beta.needs_update(Channel::Beta, Channel::Beta, &version, OTHER_SHA));
    assert!(
        beta.status(Channel::Beta, Channel::Beta, &version, SHA)
            .contains("up to date")
    );
    for (installed, commit) in [
        (Channel::Stable, SHA),
        (Channel::Beta, OTHER_SHA),
        (Channel::Beta, ""),
    ] {
        assert!(
            beta.status(Channel::Beta, installed, &version, commit)
                .contains("is available")
        );
    }
}

#[test]
fn downloads_match_each_platform_and_channel_and_stay_on_github() {
    for (os, arch, expected, extension) in [
        ("windows", "x86_64", "windows-x64", "msi"),
        ("windows", "x86", "windows-x86", "msi"),
        ("macos", "aarch64", "macos-arm64", "pkg"),
        ("macos", "x86_64", "macos-x64", "pkg"),
    ] {
        assert_eq!(platform(os, arch), Some(expected));
        for channel in [Channel::Stable, Channel::Beta] {
            let mut data = if channel == Channel::Stable {
                json!({"tag_name":"v0.0.1", "assets":[]})
            } else {
                beta(SHA, "2026-12-16T08:00:00Z")
            };
            let suffix = if channel == Channel::Stable {
                ""
            } else {
                "-development"
            };
            for kind in [extension, "zip"] {
                attach(
                    &mut data,
                    &format!("PixelForge-0.0.1{suffix}-{expected}.{kind}"),
                );
            }
            let release = parse_release(&data, channel, release_repo()).unwrap();
            for kind in [extension, "zip"] {
                let url = release
                    .download(release_repo(), channel, expected, kind)
                    .unwrap();
                assert!(url.ends_with(&format!("PixelForge-0.0.1{suffix}-{expected}.{kind}")));
                assert!(url.starts_with(REPOSITORY));
            }
            let wrong = if channel == Channel::Stable {
                Channel::Beta
            } else {
                Channel::Stable
            };
            assert!(
                release
                    .download(release_repo(), wrong, expected, extension)
                    .is_none()
            );
            data["assets"][0]["browser_download_url"] = json!("https://example.com/installer.msi");
            data["assets"][1]["state"] = json!("new");
            let release = parse_release(&data, channel, release_repo()).unwrap();
            assert!(release.assets.is_empty());
        }
    }
    assert!(platform("linux", "x86_64").is_none());
    assert!(platform("windows", "aarch64").is_none());
    let mut data = json!({"tag_name":"v0.0.1", "assets":[]});
    attach(&mut data, "PixelForge-9.0.0-windows-x64.msi");
    let release = parse_release(&data, Channel::Stable, release_repo()).unwrap();
    assert!(
        release
            .download(release_repo(), Channel::Stable, "windows-x64", "msi")
            .is_none()
    );
}

#[test]
fn preferences_round_trip_without_making_a_network_request() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings/update-channel");
    let mut updates = Updates::default();
    updates.load_from(path.clone());
    for channel in [Channel::Stable, Channel::Beta, Channel::Stable] {
        // Force a change even when the installed channel equals the first choice.
        updates.channel = if channel == Channel::Beta {
            Channel::Stable
        } else {
            Channel::Beta
        };
        updates.set_channel(channel);
        assert!(updates.preference_error.is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), channel.key());
        let mut reloaded = Updates::default();
        reloaded.load_from(path.clone());
        assert_eq!(reloaded.channel, channel);
        assert!(reloaded.pending.is_none() && reloaded.result.is_none());
    }
    fs::write(&path, "invalid").unwrap();
    let mut reloaded = Updates::default();
    reloaded.load_from(path);
    assert_eq!(reloaded.channel, Channel::installed());
}

#[test]
fn changing_channel_or_source_discards_a_pending_result() {
    let mut updates = Updates {
        channel: Channel::Stable,
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    updates.pending = Some(rx);
    updates.set_channel(Channel::Beta);
    assert!(tx.send(Err("old stable result".into())).is_err());
    updates.poll();
    assert!(updates.result.is_none());
    let (tx, rx) = mpsc::channel();
    updates.pending = Some(rx);
    updates.repo = "different/repository".into();
    updates.reset_check();
    assert!(tx.send(Err("old repository result".into())).is_err());
    updates.poll();
    assert!(updates.result.is_none());
}

#[test]
fn about_opens_offline_updates_and_channel_switching_shows_beta_warning() {
    let ctx = egui::Context::default();
    crate::panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    app.updates.repo.clear();
    app.updates.channel = Channel::Stable;
    let size = [820., 560.];
    let press = |app: &mut PixelForgeApp, label| {
        frame(app, &ctx, size, vec![]);
        let pos = bounds(&frame(app, &ctx, size, vec![]), label).center();
        click(app, &ctx, size, pos);
    };
    press(&mut app, "Help");
    press(&mut app, "About PixelForge");
    assert!(matches!(app.dialog, Some(Dialog::About)));
    press(&mut app, "Check for Updates…");
    assert!(matches!(app.dialog, Some(Dialog::Updates)));
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, "Update source is not configured.");
    bounds(&output, PLACEHOLDER);
    press(&mut app, "Beta (Dev)");
    assert_eq!(app.updates.channel, Channel::Beta);
    let output = frame(&mut app, &ctx, size, vec![]);
    bounds(&output, BETA_WARNING);
    bounds(&output, "Report an issue");
    assert!(bounds(&output, "Close").bottom() <= size[1]);
    let issue = bounds(&output, "Report an issue").center();
    frame(
        &mut app,
        &ctx,
        size,
        vec![
            egui::Event::PointerMoved(issue),
            egui::Event::PointerButton {
                pos: issue,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let output = frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::PointerButton {
            pos: issue,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(output.platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::OpenUrl(url) if url.url == format!("{REPOSITORY}/issues"))));
    press(&mut app, "Stable");
    assert_eq!(app.updates.channel, Channel::Stable);
    press(&mut app, "Check now");
    assert!(app.updates.pending.is_none() && app.updates.result.is_none());
    press(&mut app, "Close");
    assert!(app.dialog.is_none());
}

#[test]
fn desktop_menu_starts_at_file_and_edit_actions_work_at_minimum_size() {
    let ctx = egui::Context::default();
    crate::panels::theme(&ctx);
    let mut app = PixelForgeApp::new([32, 32]);
    let size = [820., 560.];
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    assert!(bounds(&output, "File").left() < 30.);
    for label in ["Edit", "View", "Help", "MCP"] {
        assert!(bounds(&output, label).right() <= size[0]);
    }
    assert!(
        !output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "PixelForge"))
    );
    let pos = bounds(&output, "Edit").center();
    click(&mut app, &ctx, size, pos);
    frame(&mut app, &ctx, size, vec![]);
    let output = frame(&mut app, &ctx, size, vec![]);
    // "Select all" also labels a button in the selection panel, which the open
    // popup covers. The menu item is painted last, so take the last match.
    let pos = output
        .shapes
        .iter()
        .rev()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Select all" => {
                Some(t.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("Select all menu item")
        .center();
    click(&mut app, &ctx, size, pos);
    assert!(app.editor.selection().is_some());
    assert_eq!(app.editor.revision(), 0);
}
