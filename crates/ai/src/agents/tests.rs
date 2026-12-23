use super::*;
use serde_json::json;

#[test]
fn cli_model_and_effort_substitution_keeps_each_argument_separate() {
    let mut config = AgentConfig::new("agent", AgentTransport::Cli);
    assert!(cli_options(&config, Some("artist"), Effort::High).is_err());
    config.args = vec![
        "--model".into(),
        "{model}".into(),
        "--effort={effort}".into(),
    ];
    let selected = cli_options(&config, Some("artist;echo x"), Effort::High).unwrap();
    assert_eq!(selected.args, ["--model", "artist;echo x", "--effort=high"]);
    assert!(cli_options(&config, None, Effort::Off).is_err());
}

fn options(model: &str, effort: &str) -> Value {
    json!([
        {"id":"model-select","type":"select","category":"model","currentValue":model,"options":[
            {"group":"Models","options":[{"value":"artist","name":"Artist"},{"value":"fast","name":"Fast"}]}]},
        {"id":"reasoning","type":"select","category":"thought_level","currentValue":effort,
         "options":[{"value":"low","name":"Low"},{"value":"high","name":"High"}]}
    ])
}

#[test]
fn acp_model_catalog_reads_grouped_options_and_selected_models_efforts() {
    let models = session_models(&json!({"configOptions":options("artist", "low")}));
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].id, "artist");
    assert_eq!(models[0].efforts, Some(vec![Effort::Low, Effort::High]));
    assert_eq!(models[1].efforts, None);
    let legacy = session_models(
        &json!({"models":{"currentModelId":"old","availableModels":[{"modelId":"old","name":"Legacy"}]}}),
    );
    assert_eq!(legacy[0].id, "old");
    assert_eq!(legacy[0].efforts, Some(vec![]));
}

#[tokio::test]
async fn acp_applies_and_confirms_model_and_effort_before_prompt() {
    let input = [
        json!({"id":10,"result":{"configOptions":options("fast", "low")}}),
        json!({"id":11,"result":{"configOptions":options("fast", "high")}}),
    ]
    .iter()
    .map(|value| format!("{value}\n"))
    .collect::<String>();
    let mut rpc = AcpRpc {
        reader: input.as_bytes(),
        writer: Vec::new(),
        bytes: 0,
    };
    let mut session = json!({"sessionId":"s","configOptions":options("artist", "low")});
    rpc.configure(&mut session, Some("fast"), Effort::High)
        .await
        .unwrap();
    let sent = String::from_utf8(std::mem::take(&mut rpc.writer)).unwrap();
    let requests: Vec<Value> = sent
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(requests[0]["method"], "session/set_config_option");
    assert_eq!(requests[0]["params"]["configId"], "model-select");
    assert_eq!(requests[1]["params"]["value"], "high");
    assert_eq!(session["configOptions"][1]["currentValue"], "high");
    assert!(
        rpc.configure(&mut session, None, Effort::XHigh)
            .await
            .is_err()
    );
}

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
