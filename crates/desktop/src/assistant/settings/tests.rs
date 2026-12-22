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
            effort: Effort::High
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
        Ok(Provider::Agent(config))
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
