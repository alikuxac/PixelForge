use super::*;
use crate::agents::AgentTransport;

#[test]
fn settings_round_trip_and_validate() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    assert!(load(home).is_err());
    let settings = Settings {
        mode: Mode::Api,
        protocol: Protocol::Responses,
        base_url: "https://example.org/v1/".into(),
        model: "  gpt-pixel  ".into(),
        effort: Effort::High,
        agent: None,
    };
    save(home, &settings).unwrap();
    let loaded = load(home).unwrap();
    assert_eq!(loaded.base_url, "https://example.org/v1");
    assert_eq!(loaded.model, "gpt-pixel");
    assert_eq!(loaded.protocol, Protocol::Responses);
    assert_eq!(loaded.effort, Effort::High);
    assert_eq!(loaded.mode, Mode::Api);
    let bad = Settings {
        base_url: "http://remote.invalid/v1".into(),
        ..settings
    };
    assert!(save(home, &bad).is_err());
    let contents = fs::read_to_string(path(home)).unwrap();
    assert!(!contents.contains("api_key") && !contents.contains("sk-"));
}

#[test]
fn codex_mode_does_not_require_a_url() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings {
        mode: Mode::Codex,
        base_url: String::new(),
        ..Settings::default()
    };
    save(dir.path(), &settings).unwrap();
    assert_eq!(load(dir.path()).unwrap().mode, Mode::Codex);
}

#[test]
fn old_settings_without_agent_field_still_load() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path()).unwrap();
    fs::write(
        path(dir.path()),
        r#"{"mode":"codex","protocol":"chat-completions","base_url":"","model":"","effort":"off"}"#,
    )
    .unwrap();
    let loaded = load(dir.path()).unwrap();
    assert_eq!(loaded.agent, None);
}

#[test]
fn agent_settings_round_trip_and_validate() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings {
        mode: Mode::Agent,
        agent: Some(AgentConfig {
            transport: AgentTransport::Cli,
            command: "codex".into(),
            args: vec!["--quiet".into()],
            cwd: Some(dir.path().to_path_buf()),
        }),
        ..Settings::default()
    };
    save(dir.path(), &settings).unwrap();
    assert_eq!(load(dir.path()).unwrap().agent, settings.agent);
}

#[test]
fn agent_settings_reject_unsafe_or_incomplete_commands() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings {
        mode: Mode::Agent,
        agent: Some(AgentConfig::new("codex", AgentTransport::Cli)),
        ..Settings::default()
    };
    settings.agent.as_mut().unwrap().command = "codex\n--flag".into();
    assert!(save(dir.path(), &settings).is_err());
    settings.agent = None;
    assert!(save(dir.path(), &settings).is_err());
}
