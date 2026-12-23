use super::*;

#[test]
fn protocol_parses_aliases_and_builds_endpoints() {
    assert_eq!(Protocol::parse("chat").unwrap(), Protocol::ChatCompletions);
    assert_eq!(Protocol::parse("responses").unwrap(), Protocol::Responses);
    assert_eq!(
        Protocol::parse("anthropic").unwrap(),
        Protocol::AnthropicMessages
    );
    assert_eq!(
        Protocol::parse("anthropic-messages").unwrap(),
        Protocol::AnthropicMessages
    );
    assert!(Protocol::parse("gemini").is_err());
    assert_eq!(
        Protocol::ChatCompletions.endpoint("https://example.org/v1/"),
        "https://example.org/v1/chat/completions"
    );
    assert_eq!(
        Protocol::Responses.endpoint("https://example.org/v1/responses"),
        "https://example.org/v1/responses"
    );
    assert_eq!(
        Protocol::AnthropicMessages.endpoint("https://example.org/v1/messages"),
        "https://example.org/v1/messages"
    );
    assert_eq!(
        Protocol::AnthropicMessages.models_endpoint("https://example.org/v1/messages"),
        "https://example.org/v1/models"
    );
}

#[test]
fn effort_wire_values_follow_each_protocol() {
    assert_eq!(Effort::Off.wire(Protocol::ChatCompletions), None);
    assert_eq!(Effort::Off.wire(Protocol::Responses), None);
    assert_eq!(Effort::Off.wire(Protocol::AnthropicMessages), None);
    assert_eq!(Effort::High.wire(Protocol::ChatCompletions), Some("high"));
    assert_eq!(Effort::XHigh.wire(Protocol::Responses), Some("xhigh"));
    assert_eq!(
        Effort::Minimal.wire(Protocol::AnthropicMessages),
        Some("low")
    );
    assert_eq!(Effort::Max.wire(Protocol::AnthropicMessages), Some("max"));
    assert_eq!(Effort::parse("none").unwrap(), Effort::None);
    assert_eq!(Effort::None.wire(Protocol::Responses), Some("none"));
    assert_eq!(Effort::parse("XHIGH").unwrap(), Effort::XHigh);
    assert!(Effort::parse("turbo").is_err());
}
