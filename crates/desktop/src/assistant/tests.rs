use super::*;
use crate::{
    PixelForgeApp,
    files::Replace,
    panels,
    tests::{bounds, click, frame},
};
use pixelforge_ai::Provider;
use pixelforge_ai::profiles::{Kind, Profile, Source};
use pixelforge_engine::{Edit, Point};
use std::time::{Duration, Instant};

const ANSWER: &str = r##"{"summary":"Spark","commands":[{"op":"pixel","x":1,"y":0,"color":"#ff8800"},{"op":"duplicate_frame"},{"op":"move","dx":1,"dy":0}]}"##;

fn click_text(app: &mut PixelForgeApp, ctx: &egui::Context, size: [f32; 2], label: &str) {
    frame(app, ctx, size, vec![]);
    let output = frame(app, ctx, size, vec![]);
    let button = bounds(&output, label);
    assert!(
        button.bottom() < size[1] - 22. && button.right() <= size[0],
        "{label} outside {size:?} at {button:?}"
    );
    click(app, ctx, size, button.center());
}

fn poll(app: &mut PixelForgeApp) {
    let PixelForgeApp {
        assistant,
        documents,
        active,
        ..
    } = app;
    assistant.poll(&documents[*active].editor);
}

fn deliver(app: &mut PixelForgeApp, ctx: &egui::Context) {
    let request = Request::new(&app.editor, "two frames", None).unwrap();
    app.assistant.prompt = "two frames".into();
    app.assistant
        .launch(ctx, app.editor.edit_target(), async move {
            request.preview(ANSWER).map_err(|e| e.to_string())
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.assistant.pending.is_some() {
        poll(app);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(app.assistant.review.is_some());
}

#[test]
fn panel_previews_each_frame_and_only_accept_writes_history() {
    for size in [[820., 560.], [1160., 780.]] {
        let ctx = egui::Context::default();
        panels::theme(&ctx);
        let mut app = PixelForgeApp::new([8, 8]);
        let original = app.editor.project();
        let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, size, label);
        press(&mut app, "AI");
        assert!(!app.assistant.enabled && app.assistant.runtime.is_none());
        press(&mut app, "Enabled");
        press(&mut app, "Include artwork once");
        assert!(app.assistant.share_once);
        deliver(&mut app, &ctx);
        assert!(!app.assistant.share_once);
        press(&mut app, "<");
        assert_eq!(app.assistant.review.as_ref().unwrap().frame, 0);
        press(&mut app, ">");
        assert_eq!(app.assistant.review.as_ref().unwrap().frame, 1);
        press(&mut app, "Reject");
        assert!(app.assistant.review.is_none());
        assert_eq!(app.editor.project(), original);
        assert!(!app.dirty() && !app.editor.can_undo());
        deliver(&mut app, &ctx);
        press(&mut app, "Layers");
        assert!(!app.assistant.open);
        press(&mut app, "Review");
        press(&mut app, "Accept");
        assert!(app.dirty());
        assert_eq!(app.editor.frame_count(), 2);
        assert_eq!(
            app.editor.cel().get(Point::new(2, 0)),
            Some([255, 136, 0, 255])
        );
        press(&mut app, "Edit");
        press(&mut app, "Undo");
        assert_eq!(app.editor.project(), original);
        assert!(!app.dirty() && !app.editor.can_undo());
        press(&mut app, "Edit");
        press(&mut app, "Redo");
        assert_eq!(app.editor.frame_count(), 2);
    }
}

#[test]
fn codex_config_is_the_default_and_ignores_manual_api_settings() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, [820., 560.], label);
    press(&mut app, "AI");
    press(&mut app, "Enabled");
    assert!(matches!(
        app.assistant.settings.provider(),
        Ok(Provider::Codex { .. })
    ));
    press(&mut app, "Settings");
    press(&mut app, "Bring your own API key");
    app.assistant.settings.base_url.clear();
    app.assistant.settings.key_input = "test-key".into();
    press(&mut app, "Codex CLI \u{b7} config.toml");
    assert!(app.assistant.settings.key_input.is_empty());
    assert!(matches!(
        app.assistant.settings.provider(),
        Ok(Provider::Codex { .. })
    ));
    press(&mut app, "Done");
    assert!(app.assistant.runtime.is_none());
}

#[test]
fn long_prompt_and_settings_fit_the_compact_window() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, [820., 560.], label);
    press(&mut app, "AI");
    press(&mut app, "Enabled");
    press(&mut app, "Settings");
    press(&mut app, "Bring your own API key");
    assert!(app.assistant.settings.compatible);
    app.assistant.settings.key_input = "test-key".into();
    press(&mut app, "Done");
    assert!(app.assistant.settings.key_input.is_empty());
    app.assistant.prompt = "A very long prompt\n".repeat(100);
    press(&mut app, "Send");
    assert!(app.assistant.runtime.is_none());
    assert!(app.assistant.log.back().unwrap().1.contains("model"));
}

#[test]
fn stale_disabled_and_replaced_documents_discard_jobs_and_consent() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    let started = {
        let PixelForgeApp {
            assistant,
            documents,
            active,
            ..
        } = &mut app;
        let document = &documents[*active];
        assistant.start(&ctx, &document.editor, &document.colors)
    };
    assert!(started.is_err());
    assert!(app.assistant.runtime.is_none());
    app.assistant.enabled = true;
    app.assistant.open = true;
    app.assistant
        .launch(&ctx, app.editor.edit_target(), std::future::pending())
        .unwrap();
    app.apply(Edit::AddLayer);
    poll(&mut app);
    assert!(app.assistant.pending.is_none());
    assert_eq!(app.assistant.log.back().unwrap().0, "Outdated");
    app.history(false);
    deliver(&mut app, &ctx);
    app.select_all();
    poll(&mut app);
    assert!(app.assistant.review.is_none());
    assert!(!app.dirty() && app.editor.can_redo());
    app.assistant.settings.model = "local".into();
    app.assistant.share_once = true;
    app.assistant.prompt = "Private".into();
    app.replace(Replace::New([4, 4]));
    assert_eq!(app.assistant.settings.model, "local");
    assert!(
        !app.assistant.share_once
            && app.assistant.prompt.is_empty()
            && app.assistant.log.is_empty()
    );
    app.assistant
        .launch(&ctx, app.editor.edit_target(), std::future::pending())
        .unwrap();
    click_text(&mut app, &ctx, [820., 560.], "Enabled");
    assert!(
        !app.assistant.enabled
            && app.assistant.pending.is_none()
            && app.assistant.runtime.is_none()
    );
}

#[test]
fn inspect_and_apply_settings_are_separate_offline_actions() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, [820., 560.], label);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("sample.json");
    std::fs::write(&path, r#"{"provider":"pixel","model":"tiny","base_url":"http://localhost:1234/v1/","apiKey":"sample-only"}"#).unwrap();
    press(&mut app, "AI");
    press(&mut app, "Enabled");
    press(&mut app, "Settings");
    app.assistant.settings.import = profiles::Import::Sources(vec![Source {
        agent: "Test",
        path,
    }]);
    press(&mut app, "Test \u{b7} sample.json");
    assert!(!app.assistant.settings.compatible);
    assert!(matches!(
        app.assistant.settings.import,
        profiles::Import::Preview { .. }
    ));
    press(&mut app, "Use profile");
    assert!(
        matches!(app.assistant.settings.provider(), Ok(Provider::Api { base_url, model, .. })
        if base_url == "http://localhost:1234/v1" && model == "tiny")
    );
    assert!(app.assistant.settings.key_input.is_empty());
    assert!(app.assistant.runtime.is_none());
    app.assistant.settings.base_url = "http://example.invalid".into();
    press(&mut app, "Load models");
    assert!(app.assistant.settings.notice.contains("HTTPS"));
    assert!(app.assistant.runtime.is_none());
}

#[test]
fn an_unsupported_profile_cannot_change_the_provider_and_codex_uses_defaults() {
    let mut settings = Settings {
        compatible: true,
        model: "local".into(),
        key_input: "sample-key".into(),
        models: vec!["local".into()],
        ..Settings::default()
    };
    let mut profile = Profile {
        provider: "native".into(),
        model: "other".into(),
        base_url: String::new(),
        kind: Kind::Unsupported("Native endpoint"),
    };
    settings.apply_profile(profile.clone());
    assert!(settings.compatible);
    assert_eq!(settings.model, "local");
    profile.kind = Kind::CodexCli;
    settings.apply_profile(profile);
    assert!(matches!(settings.provider(), Ok(Provider::Codex { .. })));
    assert!(settings.key_input.is_empty() && settings.models.is_empty());
}

#[test]
fn model_fetches_preserve_manual_input_and_never_create_an_edit() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.assistant.enabled = true;
    app.assistant.settings.compatible = true;
    app.assistant.share_once = true;
    app.assistant.prompt = "Private sketch".into();
    let complete = |app: &mut PixelForgeApp, answer| {
        let assistant = &mut app.assistant;
        assistant.settings.listing =
            Some(Job::start(&mut assistant.runtime, &ctx, std::future::ready(answer)).unwrap());
        assistant.settings.model = "manual-id".into();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.assistant.settings.listing.is_some() {
            poll(app);
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    };
    complete(&mut app, Ok(vec!["provider-model".into()]));
    assert_eq!(app.assistant.settings.models[0].id, "provider-model");
    assert_eq!(app.assistant.settings.model, "manual-id");
    complete(&mut app, Err("Unsupported".into()));
    assert!(app.assistant.settings.models.is_empty());
    assert!(app.assistant.settings.notice.contains("manually"));
    assert_eq!(app.assistant.settings.model, "manual-id");
    assert_eq!(app.assistant.prompt, "Private sketch");
    assert!(app.assistant.share_once && app.assistant.log.is_empty());
    assert!(app.assistant.pending.is_none() && app.assistant.review.is_none());
    assert!(!app.dirty());
}

#[test]
fn picker_selects_a_listed_model_in_the_compact_window() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    app.assistant.open = true;
    app.assistant.enabled = true;
    app.assistant.configuring = true;
    app.assistant.settings.compatible = true;
    app.assistant.settings.models = vec!["first".into(), "second".into(), "x".repeat(256).into()];
    let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, [820., 560.], label);
    press(&mut app, "Choose model (3)");
    press(&mut app, "second");
    assert_eq!(app.assistant.settings.model, "second");
    assert!(app.assistant.runtime.is_none());
}

#[test]
fn compact_picker_filters_a_large_list_without_editing_the_typed_model() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    app.assistant.open = true;
    app.assistant.enabled = true;
    app.assistant.configuring = true;
    app.assistant.settings.compatible = true;
    app.assistant.settings.model = "manual".into();
    app.assistant.settings.models = (0..4096)
        .map(|i| format!("vendor/model-{i}").into())
        .collect();
    let size = [820., 560.];
    let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, size, label);
    press(&mut app, "manual");
    press(&mut app, "Filter models");
    frame(
        &mut app,
        &ctx,
        size,
        vec![egui::Event::Text("MODEL-4095".into())],
    );
    assert_eq!(app.assistant.settings.model, "manual");
    press(&mut app, "vendor/model-4095");
    assert_eq!(app.assistant.settings.model, "vendor/model-4095");
    assert!(app.assistant.settings.model_filter.is_empty());
}

#[test]
fn long_import_preview_keeps_apply_visible_in_the_compact_window() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    app.assistant.open = true;
    app.assistant.enabled = true;
    app.assistant.configuring = true;
    let profile = Profile {
        provider: "p".repeat(192),
        model: "m".repeat(192),
        base_url: format!("https://example.org/{}/v1", "long".repeat(480)),
        kind: Kind::ChatCompletions,
    };
    app.assistant.settings.import = profiles::Import::Preview {
        profiles: vec![profile.clone()],
        selected: 0,
    };
    click_text(&mut app, &ctx, [820., 560.], "Use profile");
    assert_eq!(app.assistant.settings.base_url, profile.base_url);
    assert!(app.assistant.runtime.is_none());
}

#[test]
fn protocol_picker_shows_full_labels_and_switches_protocol() {
    let ctx = egui::Context::default();
    panels::theme(&ctx);
    let mut app = PixelForgeApp::new([8, 8]);
    app.assistant.open = true;
    app.assistant.enabled = true;
    app.assistant.configuring = true;
    app.assistant.settings.compatible = true;
    app.assistant.settings.protocol = Protocol::AnthropicMessages;
    let size = [820., 560.];
    let output = frame(&mut app, &ctx, size, vec![]);
    let label = bounds(&output, "Anthropic Messages");
    assert!(
        label.left() >= size[0] - 246. && label.right() <= size[0],
        "protocol label clipped at {label:?}"
    );
    let press = |app: &mut PixelForgeApp, label| click_text(app, &ctx, size, label);
    press(&mut app, "Anthropic Messages");
    press(&mut app, "Responses");
    assert_eq!(app.assistant.settings.protocol, Protocol::Responses);
    assert!(app.assistant.runtime.is_none());
}

#[test]
fn switching_profiles_or_disabling_cancels_model_loading() {
    let ctx = egui::Context::default();
    let mut app = PixelForgeApp::new([8, 8]);
    app.assistant.open = true;
    app.assistant.enabled = true;
    app.assistant.configuring = true;
    app.assistant.settings.compatible = true;
    for label in ["Codex CLI \u{b7} config.toml", "Enabled"] {
        app.assistant.settings.models = vec!["old".into()];
        app.assistant.settings.listing =
            Some(Job::start(&mut app.assistant.runtime, &ctx, std::future::pending()).unwrap());
        click_text(&mut app, &ctx, [820., 560.], label);
        assert!(app.assistant.settings.listing.is_none());
        assert!(app.assistant.settings.models.is_empty());
    }
    assert!(app.assistant.runtime.is_none());
}
