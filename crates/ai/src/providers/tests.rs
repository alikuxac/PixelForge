use super::*;
use crate::edit_schema;
use crate::protocol::{Effort, Protocol, Role, Turn};
use serde_json::{Value, json};
use std::net::Ipv4Addr;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const EDIT: &str =
    r##"{"summary":"Spark","commands":[{"op":"pixel","x":1,"y":0,"color":"#ff8800"}]}"##;

fn chat_success() -> String {
    let body = json!({"choices":[{"finish_reason":"stop","message":{"content":EDIT}}]});
    format!("200 OK\r\n\r\n{body}")
}

fn responses_success() -> String {
    let body = json!({
        "status": "completed",
        "output": [{"type":"message","content":[{"type":"output_text","text":EDIT}]}]
    });
    format!("200 OK\r\n\r\n{body}")
}

fn messages_success() -> String {
    let body = json!({
        "stop_reason": "end_turn",
        "content": [{"type":"text","text":EDIT}]
    });
    format!("200 OK\r\n\r\n{body}")
}

async fn mock(replies: Vec<String>) -> Result<(String, JoinHandle<Vec<(String, Value)>>)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let url = format!("http://localhost:{}/api/v1/", listener.local_addr()?.port());
    let task = tokio::spawn(async move {
        let mut requests = Vec::new();
        for reply in replies {
            let (socket, _) = listener.accept().await.unwrap();
            let mut stream = BufReader::new(socket);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(stream.read_line(&mut headers).await.unwrap() > 0);
            }
            let lower = headers.to_ascii_lowercase();
            let len = lower
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap_or("0");
            let mut body = vec![0; len.parse().unwrap()];
            stream.read_exact(&mut body).await.unwrap();
            let json = if body.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&body).unwrap()
            };
            requests.push((lower, json));
            let response = format!("HTTP/1.1 {reply}");
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        }
        requests
    });
    Ok((url, task))
}

fn conversation<'a>(system: &'a str, history: &'a [Turn], prompt: &'a str) -> Conversation<'a> {
    Conversation {
        system,
        history,
        prompt,
    }
}

#[test]
fn normalizes_roots_and_rejects_unsafe_urls() -> Result<()> {
    assert_eq!(
        normalize_base_url("  https://Example.com:443/api/v1//  ")?,
        "https://example.com/api/v1"
    );
    for invalid in [
        "",
        "file:///v1",
        "https:///example.com",
        "http://example.com/v1",
        "https://user:secret@example.com",
        "https://example.com/?token=secret",
        "https://example.com/#secret",
    ] {
        let error = normalize_base_url(invalid).unwrap_err();
        assert!(!format!("{error:#}").contains("secret"));
    }
    Ok(())
}

#[tokio::test]
async fn chat_completions_sends_history_effort_and_schema() -> Result<()> {
    let (url, server) = mock(vec![chat_success()]).await?;
    let schema = edit_schema();
    let history = [Turn::user("earlier"), Turn::assistant("done")];
    let endpoint = Endpoint {
        base_url: &url,
        protocol: Protocol::ChatCompletions,
        model: "model",
        effort: Effort::High,
        api_key: Some("test-key"),
    };
    let text = generate(
        &endpoint,
        &conversation("system prompt", &history, "draw a spark"),
        &schema,
    )
    .await?;
    assert_eq!(text, EDIT);
    let requests = server.await?;
    let (headers, body) = &requests[0];
    assert!(headers.starts_with("post /api/v1/chat/completions http/1.1\r\n"));
    assert!(headers.contains("\r\nauthorization: bearer test-key\r\n"));
    assert_eq!(body["model"], "model");
    assert_eq!(body["reasoning_effort"], "high");
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["role"], "user");
    assert_eq!(body["messages"][1]["content"], "earlier");
    assert_eq!(body["messages"][2]["role"], "assistant");
    assert_eq!(body["messages"][3]["content"], "draw a spark");
    assert_eq!(body["response_format"]["type"], "json_schema");
    assert_eq!(body["response_format"]["json_schema"]["schema"], schema);
    assert!(!body.to_string().contains("test-key"));
    Ok(())
}

#[tokio::test]
async fn responses_uses_instructions_input_and_text_format() -> Result<()> {
    let (url, server) = mock(vec![responses_success()]).await?;
    let schema = edit_schema();
    let history = [Turn::assistant("done")];
    let endpoint = Endpoint {
        base_url: &url,
        protocol: Protocol::Responses,
        model: "gpt",
        effort: Effort::XHigh,
        api_key: Some("test-key"),
    };
    let text = generate(
        &endpoint,
        &conversation("system prompt", &history, "draw a spark"),
        &schema,
    )
    .await?;
    assert_eq!(text, EDIT);
    let requests = server.await?;
    let (headers, body) = &requests[0];
    assert!(headers.starts_with("post /api/v1/responses http/1.1\r\n"));
    assert!(headers.contains("\r\nauthorization: bearer test-key\r\n"));
    assert_eq!(body["instructions"], "system prompt");
    assert_eq!(body["input"][0]["role"], "assistant");
    assert_eq!(body["input"][1]["content"], "draw a spark");
    assert_eq!(body["reasoning"]["effort"], "xhigh");
    assert_eq!(body["text"]["format"]["type"], "json_schema");
    assert_eq!(body["text"]["format"]["schema"], schema);
    Ok(())
}

#[tokio::test]
async fn anthropic_messages_uses_headers_system_and_output_config() -> Result<()> {
    let (url, server) = mock(vec![messages_success()]).await?;
    let schema = edit_schema();
    let history = [Turn::user("earlier")];
    let endpoint = Endpoint {
        base_url: &url,
        protocol: Protocol::AnthropicMessages,
        model: "claude",
        effort: Effort::Medium,
        api_key: Some("test-key"),
    };
    let text = generate(
        &endpoint,
        &conversation("system prompt", &history, "draw a spark"),
        &schema,
    )
    .await?;
    assert_eq!(text, EDIT);
    let requests = server.await?;
    let (headers, body) = &requests[0];
    assert!(headers.starts_with("post /api/v1/messages http/1.1\r\n"));
    assert!(headers.contains("\r\nx-api-key: test-key\r\n"));
    assert!(headers.contains("\r\nanthropic-version: 2023-06-01\r\n"));
    assert_eq!(body["system"], "system prompt");
    assert_eq!(body["max_tokens"], 8192);
    assert_eq!(body["messages"][0]["content"], "earlier");
    assert_eq!(body["messages"][1]["content"], "draw a spark");
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert_eq!(body["output_config"]["format"]["schema"], schema);
    Ok(())
}

#[tokio::test]
async fn keyless_local_chat_can_retry_without_response_format() -> Result<()> {
    let (url, server) = mock(vec![
        "400 Bad Request\r\n\r\nunsupported response_format".into(),
        chat_success(),
    ])
    .await?;
    let schema = edit_schema();
    let endpoint = Endpoint {
        base_url: &url,
        protocol: Protocol::ChatCompletions,
        model: "local",
        effort: Effort::Off,
        api_key: None,
    };
    assert_eq!(
        generate(&endpoint, &conversation("system", &[], "draw"), &schema).await?,
        EDIT
    );
    let requests = server.await?;
    assert!(requests.iter().all(|(h, _)| !h.contains("authorization:")));
    assert!(requests[0].1.get("response_format").is_some());
    assert!(requests[1].1.get("response_format").is_none());
    assert!(
        requests[1].1["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains(&schema.to_string())
    );
    Ok(())
}

#[tokio::test]
async fn model_listing_paginates_and_uses_protocol_headers() -> Result<()> {
    let page = json!({"data":[{"id":"b"},{"id":"a"}],"has_more":true,"last_id":"b"});
    let last = json!({"data":[{"id":"c"}],"has_more":false});
    let (url, server) = mock(vec![
        format!("200 OK\r\n\r\n{page}"),
        format!("200 OK\r\n\r\n{last}"),
    ])
    .await?;
    let models = list_models(&url, Protocol::AnthropicMessages, Some("test-key")).await?;
    assert_eq!(models, ["a", "b", "c"]);
    let requests = server.await?;
    assert!(requests[0].0.starts_with("get /api/v1/models http/1.1\r\n"));
    assert!(requests[0].0.contains("\r\nx-api-key: test-key\r\n"));
    assert!(
        requests[0]
            .0
            .contains("\r\nanthropic-version: 2023-06-01\r\n")
    );
    assert!(requests[1].0.contains("after_id=b"));
    Ok(())
}

#[test]
fn rejects_invalid_refused_or_incomplete_responses() {
    assert!(chat::extract_content(b"invalid").is_err());
    assert!(chat::extract_content(br#"{"choices":[]}"#).is_err());
    assert!(
        chat::extract_content(
            br#"{"choices":[{"message":{"refusal":"declined","content":"{}"}}]}"#
        )
        .is_err()
    );
    assert!(
        chat::extract_content(
            br#"{"choices":[{"finish_reason":"length","message":{"content":"{}"}}]}"#
        )
        .is_err()
    );
    assert!(
        responses::extract_content(
            br#"{"status":"incomplete","incomplete_details":{"reason":"max_output_tokens"}}"#
        )
        .is_err()
    );
    assert!(
        responses::extract_content(
            br#"{"output":[{"type":"message","content":[{"type":"refusal","refusal":"no"}]}]}"#
        )
        .is_err()
    );
    assert!(messages::extract_content(br#"{"stop_reason":"refusal","content":[]}"#).is_err());
    assert!(messages::extract_content(br#"{"stop_reason":"max_tokens","content":[]}"#).is_err());
    assert!(messages::extract_content(br#"{"content":[]}"#).is_err());
}

#[test]
fn turn_roles_map_to_wire_names() {
    assert_eq!(role_name(Role::User), "user");
    assert_eq!(role_name(Role::Assistant), "assistant");
}
