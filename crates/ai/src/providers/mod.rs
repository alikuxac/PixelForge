mod chat;
mod http;
mod messages;
mod models;
mod responses;
#[cfg(test)]
mod tests;

pub use http::{normalize_base_url, validate_key};
pub use models::list_models;

use crate::protocol::{Effort, Protocol, Turn};
use anyhow::{Result, ensure};
use reqwest::{Client, Url};
use serde_json::Value;
use std::time::Duration;

pub struct Endpoint<'a> {
    pub base_url: &'a str,
    pub protocol: Protocol,
    pub model: &'a str,
    pub effort: Effort,
    pub api_key: Option<&'a str>,
}

pub struct Conversation<'a> {
    pub system: &'a str,
    pub history: &'a [Turn],
    pub prompt: &'a str,
}

pub(super) struct Call<'a> {
    pub client: &'a Client,
    pub local: bool,
    pub base: &'a Url,
    pub model: &'a str,
    pub effort: Effort,
    pub api_key: Option<&'a str>,
    pub conversation: &'a Conversation<'a>,
    pub schema: &'a Value,
}

pub async fn generate(
    endpoint: &Endpoint<'_>,
    conversation: &Conversation<'_>,
    schema: &Value,
) -> Result<String> {
    let base = http::parse_base_url(endpoint.base_url)?;
    let local = http::is_loopback(&base);
    let model = endpoint.model.trim();
    ensure!(!model.is_empty(), "Enter an AI model name");
    let key = http::optional_key(endpoint.api_key)?;
    let client = http::client(local, Duration::from_secs(120))?;
    let call = Call {
        client: &client,
        local,
        base: &base,
        model,
        effort: endpoint.effort,
        api_key: key,
        conversation,
        schema,
    };
    match endpoint.protocol {
        Protocol::ChatCompletions => chat::generate(&call).await,
        Protocol::Responses => responses::generate(&call).await,
        Protocol::AnthropicMessages => messages::generate(&call).await,
    }
}

pub(super) fn role_name(role: crate::protocol::Role) -> &'static str {
    match role {
        crate::protocol::Role::User => "user",
        crate::protocol::Role::Assistant => "assistant",
    }
}
