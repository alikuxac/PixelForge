use super::*;
use pixelforge_ai::agents::{AgentConfig, AgentTransport};
use pixelforge_ai::protocol::{Effort, Protocol};

#[test]
fn saved_settings_restore_mode_protocol_url_model_and_effort() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let saved = store::Settings {
        mode: store::Mode::Api,
        protocol: Protocol::Responses,
        base_url: "https://example.org/v1".into(),
        model: "pixel".into(),
        effort: Effort::High,
        agent: None,
    };
    store::save(home, &saved).unwrap();
    let mut restored = Settings::default();
    restored.restore_from(home);
    assert!(restored.compatible && restored.connection.saved);
    assert_eq!(restored.protocol, Protocol::Responses);
    assert_eq!(restored.base_url, "https://example.org/v1");
    assert_eq!(restored.model, "pixel");
    assert_eq!(restored.effort, Effort::High);
    assert!(restored.key_input.is_empty() && restored.listing.is_none());
    let contents = std::fs::read_to_string(store::path(home)).unwrap();
    assert!(!contents.contains("api_key") && !contents.contains("sk-"));
}

#[test]
fn invalid_saved_settings_are_reported_without_overwriting_the_form() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::write(
        store::path(home),
        r#"{"mode":"api","base_url":"http://remote.invalid"}"#,
    )
    .unwrap();
    let mut rejected = Settings::default();
    rejected.restore_from(home);
    assert!(!rejected.compatible);
    assert!(rejected.connection.saved);
    assert!(!rejected.connection.status.is_empty());
}

#[test]
fn missing_settings_leave_the_defaults_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    settings.restore_from(dir.path());
    assert!(!settings.compatible && !settings.connection.saved);
    assert!(settings.connection.status.is_empty());
}

#[test]
fn saved_agent_settings_restore_transport_and_command() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let saved = store::Settings {
        mode: store::Mode::Agent,
        protocol: Protocol::ChatCompletions,
        base_url: "http://localhost:11434/v1".into(),
        model: String::new(),
        effort: Effort::Off,
        agent: Some(AgentConfig {
            transport: AgentTransport::Cli,
            command: "agent-cli".into(),
            args: vec!["--json".into(), "--quiet".into()],
            cwd: None,
        }),
    };
    store::save(home, &saved).unwrap();
    let mut restored = Settings::default();
    restored.restore_from(home);
    assert!(!restored.compatible);
    assert_eq!(restored.agent_transport, Some(AgentTransport::Cli));
    assert_eq!(restored.agent_command, "agent-cli");
    assert_eq!(restored.agent_args, "--json\n--quiet");
    assert!(restored.connection.saved);
}

#[test]
fn saved_codex_selection_restores_model_and_effort() {
    let directory = tempfile::tempdir().unwrap();
    let saved = store::Settings {
        mode: store::Mode::Codex,
        protocol: Protocol::Responses,
        base_url: "http://localhost:11434/v1".into(),
        model: "codex-selected".into(),
        effort: Effort::XHigh,
        agent: None,
    };
    store::save(directory.path(), &saved).unwrap();
    let mut restored = Settings::default();
    restored.restore_from(directory.path());
    assert!(
        matches!(restored.provider(), Ok(pixelforge_ai::Provider::Codex {model:Some(model), effort:Effort::XHigh}) if model == "codex-selected")
    );
}
