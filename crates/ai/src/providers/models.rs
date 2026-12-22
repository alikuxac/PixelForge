use super::http::{self, error_hint};
use crate::protocol::Protocol;
use anyhow::{Result, anyhow, ensure};
use serde::Deserialize;
use std::time::Duration;

const MAX_MODELS: usize = 4096;
const MAX_PAGES: usize = 8;
const VERSION: &str = "2023-06-01";

#[derive(Deserialize)]
struct Catalog {
    data: Vec<Entry>,
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    last_id: Option<String>,
}

#[derive(Deserialize)]
struct Entry {
    id: Option<String>,
}

fn clean(models: impl Iterator<Item = String>, api_key: Option<&str>) -> Vec<String> {
    let mut models: Vec<_> = models
        .filter(|id| !id.contains(char::is_control))
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && id.chars().count() <= 256 && Some(id.as_str()) != api_key)
        .collect();
    models.sort_unstable();
    models.dedup();
    models
}

pub async fn list_models(
    base_url: &str,
    protocol: Protocol,
    api_key: Option<&str>,
) -> Result<Vec<String>> {
    let base = http::parse_base_url(base_url)?;
    let local = http::is_loopback(&base);
    let api_key = http::optional_key(api_key)?;
    let client = http::client(local, Duration::from_secs(15))?;
    let endpoint = protocol.models_endpoint(base.as_str());
    let mut models = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut request = client.get(&endpoint);
        if protocol == Protocol::AnthropicMessages {
            request = request.header("anthropic-version", VERSION);
            if let Some(key) = api_key {
                request = request.header("x-api-key", key);
            }
        } else if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }
        if let Some(after) = &cursor {
            request = request.query(&[("after_id", after.as_str())]);
        }
        let response = request.send().await.map_err(http::transport_error)?;
        let status = response.status();
        let body = http::read_body(response).await?;
        ensure!(status.is_success(), "{}", error_hint(&body, status));
        let catalog: Catalog =
            serde_json::from_slice(&body).map_err(|_| anyhow!("Invalid model list"))?;
        models.extend(clean(
            catalog.data.into_iter().filter_map(|entry| entry.id),
            api_key,
        ));
        let next = catalog.last_id.filter(|id| !id.is_empty());
        if !catalog.has_more || next.is_none() || next == cursor {
            break;
        }
        cursor = next;
    }
    models.sort_unstable();
    models.dedup();
    ensure!(!models.is_empty(), "The provider listed no models");
    ensure!(models.len() <= MAX_MODELS, "Too many models to display");
    Ok(models)
}
