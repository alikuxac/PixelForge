use super::*;
use crate::assistant::Settings;
use pixelforge_ai::Provider;
use pixelforge_ai::agents::AgentTransport;

#[test]
fn provider_reflects_protocol_effort_and_mode() {
    let mut settings = Settings {
        compatible: false,
        effort: Effort::High,
        ..Settings::default()
    };
    assert!(matches!(
        settings.provider(),
        Ok(Provider::Codex {
            effort: Effort::High,
            model: None
        })
    ));
    settings.compatible = true;
    settings.base_url = "https://example.org/v1/".into();
    settings.model = "claude".into();
    settings.protocol = Protocol::AnthropicMessages;
    settings.effort = Effort::Medium;
    assert!(matches!(
        settings.provider(),
        Ok(Provider::Api { base_url, protocol: Protocol::AnthropicMessages, model, effort: Effort::Medium })
        if base_url == "https://example.org/v1" && model == "claude"
    ));
    settings.model.clear();
    assert!(settings.provider().is_err());
}

#[test]
fn agent_mode_builds_an_agent_provider() {
    let settings = Settings {
        agent_transport: Some(AgentTransport::Cli),
        agent_command: "agent-cli".into(),
        agent_args: "--json\n--quiet".into(),
        agent_cwd: ".".into(),
        ..Settings::default()
    };
    assert!(matches!(
        settings.provider(),
        Ok(Provider::Agent { config, .. })
            if config.transport == AgentTransport::Cli
                && config.command == "agent-cli"
                && config.args == ["--json", "--quiet"]
                && config.cwd.is_some()
    ));
}

#[test]
fn invalid_agent_command_is_reported_before_launch() {
    let settings = Settings {
        agent_transport: Some(AgentTransport::Acp),
        agent_command: "bad\ncommand".into(),
        ..Settings::default()
    };
    let error = match settings.provider() {
        Err(error) => error,
        Ok(_) => panic!("invalid command should be rejected"),
    };
    assert!(error.contains("invalid character"));
}

#[test]
fn switching_to_agent_mode_clears_api_connection_state() {
    let mut settings = Settings {
        compatible: true,
        models: vec!["model".into()],
        notice: "stale".into(),
        ..Settings::default()
    };
    settings.set_mode(false, Some(AgentTransport::Acp));
    assert!(!settings.compatible);
    assert_eq!(settings.agent_transport, Some(AgentTransport::Acp));
    assert!(settings.models.is_empty());
    assert!(settings.notice.is_empty());
}

#[test]
fn switching_protocol_clears_fetched_models() {
    let mut settings = Settings {
        compatible: true,
        models: vec!["old".into()],
        notice: "stale".into(),
        ..Settings::default()
    };
    settings.protocol = Protocol::Responses;
    settings.reset_connection();
    assert!(settings.models.is_empty());
    assert!(settings.notice.is_empty());
}

#[test]
fn saved_settings_round_trip_through_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let settings = store::Settings {
        mode: store::Mode::Api,
        protocol: Protocol::AnthropicMessages,
        base_url: "https://example.org/v1".into(),
        model: "claude".into(),
        effort: Effort::XHigh,
        agent: None,
    };
    store::save(home, &settings).unwrap();
    let loaded = store::load(home).unwrap();
    assert_eq!(loaded, settings);
}

#[test]
fn choosing_a_model_resets_incompatible_effort_and_preserves_supported_effort() {
    let mut settings = Settings {
        model: "slow".into(),
        effort: Effort::High,
        models: vec![
            pixelforge_ai::models::Model {
                id: "fast".into(),
                name: "Fast".into(),
                description: String::new(),
                efforts: Some(vec![Effort::Low]),
            },
            pixelforge_ai::models::Model {
                id: "slow".into(),
                name: "Slow".into(),
                description: String::new(),
                efforts: Some(vec![Effort::High]),
            },
        ],
        ..Settings::default()
    };
    settings.choose_model("slow".into());
    assert_eq!(settings.effort, Effort::High);
    settings.choose_model("fast".into());
    assert_eq!(settings.effort, Effort::Off);
    assert_eq!(settings.available_efforts(), [Effort::Off, Effort::Low]);
    settings.effort = Effort::XHigh;
    assert!(settings.provider().is_err());
}

#[test]
fn codex_provider_receives_the_selected_model_and_explicit_effort() {
    let settings = Settings {
        model: "pixel-model".into(),
        effort: Effort::None,
        ..Settings::default()
    };
    assert!(
        matches!(settings.provider(), Ok(Provider::Codex {model:Some(model), effort:Effort::None}) if model == "pixel-model")
    );
}

#[test]
fn changing_provider_drops_its_model_and_effort() {
    let mut settings = Settings {
        compatible: true,
        model: "api-only-model".into(),
        effort: Effort::High,
        models: vec!["api-only-model".into()],
        ..Settings::default()
    };
    settings.set_mode(false, None);
    assert!(settings.model.is_empty() && settings.models.is_empty());
    assert_eq!(settings.effort, Effort::Off);
}
