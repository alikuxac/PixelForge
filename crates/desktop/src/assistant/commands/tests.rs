use super::*;

#[test]
fn parses_commands_and_arguments() {
    assert!(matches!(parse("/new"), Some(Command::New)));
    assert!(matches!(parse("  /compact  "), Some(Command::Compact)));
    assert!(matches!(parse("/model gpt-pixel"), Some(Command::Model(m)) if m == "gpt-pixel"));
    assert!(matches!(
        parse("/effort high"),
        Some(Command::Effort(Effort::High))
    ));
    assert!(matches!(
        parse("/protocol responses"),
        Some(Command::Protocol(Protocol::Responses))
    ));
    assert!(matches!(parse("/history"), Some(Command::History)));
    assert!(matches!(parse("/resume chat-1"), Some(Command::Resume(id)) if id == "chat-1"));
    assert!(matches!(parse("/help"), Some(Command::Help)));
    assert!(matches!(parse("/effort turbo"), Some(Command::Unknown(_))));
    assert!(matches!(parse("/nope"), Some(Command::Unknown(_))));
    assert!(parse("draw a spark").is_none());
    assert!(parse(" / ").is_some());
}

#[test]
fn commands_update_settings_and_report_state() {
    let mut assistant = Assistant::default();
    assistant.run_command(Command::Model("gpt-pixel".into()));
    assert_eq!(assistant.settings.model, "gpt-pixel");
    assistant.run_command(Command::Effort(Effort::XHigh));
    assert_eq!(assistant.settings.effort, Effort::XHigh);
    assistant.run_command(Command::Protocol(Protocol::AnthropicMessages));
    assert_eq!(assistant.settings.protocol, Protocol::AnthropicMessages);
    let answer = assistant
        .run_command(Command::Model(String::new()))
        .unwrap();
    assert!(answer.contains("gpt-pixel"));
    let long = assistant
        .run_command(Command::Model("x".repeat(300)))
        .unwrap();
    assert!(long.contains("single model"));
    let help = assistant.run_command(Command::Help).unwrap();
    assert!(help.contains("/compact") && help.contains("/effort"));
}

#[test]
fn new_and_compact_manage_the_conversation() {
    let mut assistant = Assistant::default();
    for i in 0..12 {
        assistant.chat.push_user(&format!("turn {i}"));
    }
    let answer = assistant.run_command(Command::Compact).unwrap();
    assert!(answer.contains("dropped 4"));
    assert_eq!(assistant.chat.turns().len(), 8);
    assistant.run_command(Command::New);
    assert!(assistant.chat.turns().is_empty());
    let answer = assistant.run_command(Command::Compact).unwrap();
    assert!(answer.contains("Nothing to compact"));
}
