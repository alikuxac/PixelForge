use super::Call;
use super::http::{self, error_hint};
use crate::protocol::Protocol;
use anyhow::{Result, anyhow, ensure};
use reqwest::StatusCode;
use serde_json::{Value, json};

const VERSION: &str = "2023-06-01";
const MAX_TOKENS: u32 = 8192;

pub(super) fn extract_content(bytes: &[u8]) -> Result<String> {
    let response: Value =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Invalid Messages API response"))?;
    match response["stop_reason"].as_str() {
        Some("refusal") => return Err(anyhow!("The provider declined this request")),
        Some("max_tokens") => return Err(anyhow!("The provider did not finish the edit")),
        _ => {}
    }
    let content = response["content"]
        .as_array()
        .ok_or_else(|| anyhow!("The provider returned no content"))?;
    let mut text = String::new();
    for block in content {
        if block["type"] == "text"
            && let Some(part) = block["text"].as_str()
        {
            text.push_str(part);
        }
    }
    if text.trim().is_empty() {
        return Err(anyhow!("The provider returned no edit"));
    }
    Ok(text)
}

fn request(call: &Call<'_>, endpoint: &str, structured: bool) -> reqwest::RequestBuilder {
    let mut system = call.conversation.system.to_owned();
    if !structured {
        system.push_str(&format!(
            "\nReturn only the requested JSON edit object, without Markdown. Match this JSON schema.\n{}",
            call.schema
        ));
    }
    let mut messages: Vec<Value> = call
        .conversation
        .history
        .iter()
        .map(|turn| {
            json!({
                "role": super::role_name(turn.role),
                "content": turn.text
            })
        })
        .collect();
    messages.push(json!({"role": "user", "content": call.conversation.prompt}));
    let mut payload = json!({
        "model": call.model,
        "max_tokens": MAX_TOKENS,
        "system": system,
        "messages": messages
    });
    let mut output_config = json!({});
    if let Some(level) = call.effort.wire(Protocol::AnthropicMessages) {
        output_config["effort"] = json!(level);
    }
    if structured {
        output_config["format"] = json!({"type": "json_schema", "schema": call.schema});
    }
    if output_config.as_object().is_some_and(|o| !o.is_empty()) {
        payload["output_config"] = output_config;
    }
    let mut builder = call
        .client
        .post(endpoint)
        .header("anthropic-version", VERSION)
        .header("content-type", "application/json");
    if let Some(key) = call.api_key {
        builder = builder.header("x-api-key", key);
    }
    builder.json(&payload)
}

fn retryable(status: StatusCode, body: &[u8]) -> bool {
    if !matches!(
        status,
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
    ) {
        return false;
    }
    let error = String::from_utf8_lossy(body).to_ascii_lowercase();
    error.contains("output_config") || error.contains("json_schema") || error.contains("structured")
}

pub(super) async fn generate(call: &Call<'_>) -> Result<String> {
    let endpoint = Protocol::AnthropicMessages.endpoint(call.base.as_str());
    let mut response = request(call, &endpoint, true)
        .send()
        .await
        .map_err(http::transport_error)?;
    let status = response.status();
    if matches!(
        status,
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
    ) {
        let body = http::read_body(response).await?;
        if !retryable(status, &body) {
            return Err(anyhow!("{}", error_hint(&body, status)));
        }
        response = request(call, &endpoint, false)
            .send()
            .await
            .map_err(http::transport_error)?;
    }
    let status = response.status();
    let body = http::read_body(response).await?;
    ensure!(status.is_success(), "{}", error_hint(&body, status));
    extract_content(&body)
}
