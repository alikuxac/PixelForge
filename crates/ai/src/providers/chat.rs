use super::Call;
use super::http::{self, error_hint};
use crate::protocol::Protocol;
use anyhow::{Result, anyhow, ensure};
use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    finish_reason: Option<String>,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}

pub(super) fn extract_content(bytes: &[u8]) -> Result<String> {
    let completion: Completion =
        serde_json::from_slice(bytes).map_err(|_| anyhow!("Invalid Chat Completions response"))?;
    let choice = completion
        .choices
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("The provider returned no choices"))?;
    ensure!(
        choice.message.refusal.as_deref().is_none_or(str::is_empty),
        "The provider declined this request"
    );
    ensure!(
        matches!(choice.finish_reason.as_deref(), None | Some("stop")),
        "The provider did not finish the edit"
    );
    choice
        .message
        .content
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| anyhow!("The provider returned no edit"))
}

pub(super) async fn generate(call: &Call<'_>) -> Result<String> {
    let endpoint = Protocol::ChatCompletions.endpoint(call.base.as_str());
    let post = |structured: bool| {
        let mut instruction =
            String::from("Return only the requested JSON edit object, without Markdown.");
        if !structured {
            instruction.push_str(&format!(" Match this JSON schema.\n{}", call.schema));
        }
        let mut messages = vec![json!({"role": "system", "content": instruction})];
        for turn in call.conversation.history {
            messages.push(json!({
                "role": super::role_name(turn.role),
                "content": turn.text
            }));
        }
        messages.push(json!({"role": "user", "content": call.conversation.prompt}));
        let mut payload = json!({"model": call.model, "messages": messages});
        if let Some(level) = call.effort.wire(Protocol::ChatCompletions) {
            payload["reasoning_effort"] = json!(level);
        }
        if structured {
            payload["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "pixelforge_edits", "strict": true, "schema": call.schema}
            });
        }
        let mut request = call.client.post(&endpoint);
        if let Some(key) = call.api_key {
            request = request.bearer_auth(key);
        }
        request.json(&payload).send()
    };
    let mut response = post(true).await.map_err(http::transport_error)?;
    let status = response.status();
    if call.local
        && matches!(
            status,
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
        )
    {
        let body = http::read_body(response).await?;
        let error = String::from_utf8_lossy(&body).to_ascii_lowercase();
        ensure!(
            error.contains("response_format") || error.contains("json_schema"),
            "{}",
            error_hint(&body, status)
        );
        response = post(false).await.map_err(http::transport_error)?;
    }
    let status = response.status();
    let body = http::read_body(response).await?;
    ensure!(status.is_success(), "{}", error_hint(&body, status));
    extract_content(&body)
}
