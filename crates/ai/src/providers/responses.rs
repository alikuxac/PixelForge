use super::Call;
use super::http::{self, error_hint};
use crate::protocol::Protocol;
use anyhow::{Result, anyhow, ensure};
use serde_json::{Value, json};

pub(super) fn extract_content(bytes: &[u8]) -> Result<String> {
    let response: Value =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Invalid Responses API response"))?;
    if response["status"] == "incomplete" {
        let reason = response["incomplete_details"]["reason"]
            .as_str()
            .unwrap_or("incomplete");
        ensure!(
            reason != "max_output_tokens",
            "The provider did not finish the edit"
        );
        return Err(anyhow!("The provider returned an incomplete response"));
    }
    if let Some(text) = response["output_text"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
    {
        return Ok(text.to_owned());
    }
    if let Some(items) = response["output"].as_array() {
        for item in items {
            if item["type"] != "message" {
                continue;
            }
            let Some(content) = item["content"].as_array() else {
                continue;
            };
            for block in content {
                if block["type"] == "refusal" {
                    return Err(anyhow!("The provider declined this request"));
                }
                if block["type"] == "output_text"
                    && let Some(text) = block["text"].as_str().filter(|t| !t.trim().is_empty())
                {
                    return Ok(text.to_owned());
                }
            }
        }
    }
    if response["error"].is_object() {
        return Err(anyhow!("The provider returned an error"));
    }
    Err(anyhow!("The provider returned no edit"))
}

pub(super) async fn generate(call: &Call<'_>) -> Result<String> {
    let endpoint = Protocol::Responses.endpoint(call.base.as_str());
    let mut input = Vec::new();
    for turn in call.conversation.history {
        input.push(json!({
            "role": super::role_name(turn.role),
            "content": turn.text
        }));
    }
    input.push(json!({"role": "user", "content": call.conversation.prompt}));
    let mut payload = json!({
        "model": call.model,
        "instructions": call.conversation.system,
        "input": input,
        "text": {
            "format": {
                "type": "json_schema",
                "name": "pixelforge_edits",
                "strict": true,
                "schema": call.schema
            }
        }
    });
    if let Some(level) = call.effort.wire(Protocol::Responses) {
        payload["reasoning"] = json!({"effort": level});
    }
    let mut request = call.client.post(&endpoint);
    if let Some(key) = call.api_key {
        request = request.bearer_auth(key);
    }
    let response = request
        .json(&payload)
        .send()
        .await
        .map_err(http::transport_error)?;
    let status = response.status();
    let body = http::read_body(response).await?;
    ensure!(status.is_success(), "{}", error_hint(&body, status));
    extract_content(&body)
}
