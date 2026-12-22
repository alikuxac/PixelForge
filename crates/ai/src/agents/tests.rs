use super::*;
use serde_json::json;

#[test]
fn extracts_plain_and_fenced_json() {
    let proposal = json!({"summary":"spark","commands":[]});
    assert_eq!(
        extract_json(proposal.to_string().as_bytes()).unwrap(),
        proposal.to_string()
    );
    assert_eq!(
        extract_json(format!("```json\n{}\n```", proposal).as_bytes()).unwrap(),
        proposal.to_string()
    );
    assert_eq!(
        extract_json(format!("Here is the edit: {}\nDone.", proposal).as_bytes()).unwrap(),
        proposal.to_string()
    );
}

#[test]
fn extracts_text_from_acp_session_update_chunk() {
    let message = json!({
        "method":"session/update",
        "params":{
            "update":{
                "sessionUpdate":"agent_message_chunk",
                "content":{"type":"text","text":"{\"summary\":\"spark\"}"}
            }
        }
    });
    assert_eq!(
        extract_acp_text_chunk(&message).as_deref(),
        Some("{\"summary\":\"spark\"}")
    );
}

#[test]
fn validates_command_arguments_without_shell_interpolation() {
    let mut config = AgentConfig::new("agent", AgentTransport::Cli);
    assert!(config.validate().is_ok());
    config.command = "agent\n--flag".into();
    assert!(config.validate().is_err());
    config.command = "agent".into();
    config.args = vec!["x\0y".into()];
    assert!(config.validate().is_err());
    config.args = vec!["x".into(); MAX_ARGUMENTS + 1];
    assert!(config.validate().is_err());
}

#[test]
fn discovers_known_executable_names_on_path() {
    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("codex");
    std::fs::write(&executable, b"agent").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&executable).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&executable, permissions).unwrap();
    }
    let found = discover_in([directory.path().to_path_buf()]);
    assert_eq!(found, vec![AgentConfig::new("codex", AgentTransport::Acp)]);
}
