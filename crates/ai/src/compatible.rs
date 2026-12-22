use anyhow::{Result, anyhow, ensure};
use reqwest::{Client, Response, StatusCode, Url, redirect::Policy};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

fn is_loopback(url: &Url) -> bool {
    match url.host_str() {
        Some("localhost" | "[::1]") => true,
        Some(host) => host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

fn parse_base_url(base_url: &str) -> Result<Url> {
    let base_url = base_url.trim();
    let url = Url::parse(base_url).map_err(|_| anyhow!("Invalid API base URL"))?;
    ensure!(
        base_url.split_once("://").is_some_and(|(scheme, rest)| {
            scheme.eq_ignore_ascii_case(url.scheme()) && !rest.starts_with('/')
        }) && !base_url.contains(['\\', '\n', '\r', '\t']),
        "Enter a full API base URL including the scheme"
    );
    ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && is_loopback(&url)),
        "Use HTTPS for remote providers. HTTP is allowed only on loopback."
    );
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "The API base URL cannot contain credentials, a query or a fragment"
    );
    Ok(url)
}

pub fn normalize_base_url(base_url: &str) -> Result<String> {
    Ok(parse_base_url(base_url)?
        .as_str()
        .trim_end_matches('/')
        .to_owned())
}

pub(crate) fn validate_key(key: &str) -> Result<&str> {
    let key = key.trim();
    ensure!(
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()),
        "Invalid API key"
    );
    Ok(key)
}

fn transport_error(error: reqwest::Error) -> anyhow::Error {
    if error.is_timeout() {
        anyhow!("The AI provider timed out")
    } else if error.is_connect() {
        anyhow!("Could not connect to the AI provider. Check the base URL and TLS certificate.")
    } else {
        anyhow!("Could not complete the AI provider request")
    }
}

async fn read_body(mut response: Response) -> Result<Vec<u8>> {
    ensure!(
        response
            .content_length()
            .is_none_or(|len| len <= MAX_RESPONSE_BYTES as u64),
        "AI provider response too large"
    );
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        ensure!(
            chunk.len() <= MAX_RESPONSE_BYTES - body.len(),
            "AI provider response too large"
        );
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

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

fn extract_content(bytes: &[u8]) -> Result<String> {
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

fn optional_key(api_key: Option<&str>) -> Result<Option<&str>> {
    api_key
        .filter(|key| !key.trim().is_empty())
        .map(validate_key)
        .transpose()
}

fn client(local: bool, timeout: Duration) -> Result<Client> {
    let mut builder = Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout);
    if local {
        builder = builder.no_proxy().resolve_to_addrs(
            "localhost",
            &[
                SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                SocketAddr::from((Ipv6Addr::LOCALHOST, 0)),
            ],
        );
    }
    builder.build().map_err(transport_error)
}

pub async fn list_models(base_url: &str, api_key: Option<&str>) -> Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Catalog {
        data: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        id: Option<String>,
    }

    let base = parse_base_url(base_url)?;
    let endpoint = format!("{}/models", base.as_str().trim_end_matches('/'));
    let api_key = optional_key(api_key)?;
    let mut request = client(is_loopback(&base), Duration::from_secs(15))?.get(endpoint);
    if let Some(key) = api_key {
        request = request.bearer_auth(key);
    }
    let response = request.send().await.map_err(transport_error)?;
    ensure!(
        response.status().is_success(),
        "Model list returned HTTP {}",
        response.status()
    );
    let catalog: Catalog = serde_json::from_slice(&read_body(response).await?)
        .map_err(|_| anyhow!("Invalid model list"))?;
    let mut models: Vec<_> = catalog
        .data
        .into_iter()
        .filter_map(|entry| entry.id)
        .filter(|id| !id.contains(char::is_control))
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty() && id.chars().count() <= 256 && Some(id.as_str()) != api_key)
        .collect();
    models.sort_unstable();
    models.dedup();
    ensure!(!models.is_empty(), "The provider listed no models");
    ensure!(models.len() <= 4096, "Too many models to display");
    Ok(models)
}

pub async fn generate(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
    prompt: &str,
    schema: &Value,
) -> Result<String> {
    let base = parse_base_url(base_url)?;
    let local = is_loopback(&base);
    let endpoint = format!("{}/chat/completions", base.as_str().trim_end_matches('/'));
    let model = model.trim();
    ensure!(!model.is_empty(), "Enter an AI model name");
    let api_key = optional_key(api_key)?;
    let client = client(local, Duration::from_secs(120))?;
    let post = |structured: bool| {
        let mut instruction =
            String::from("Return only the requested JSON edit object, without Markdown.");
        if !structured {
            instruction.push_str(&format!(" Match this JSON schema.\n{schema}"));
        }
        let mut payload = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": instruction},
                {"role": "user", "content": prompt}
            ]
        });
        if structured {
            payload["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "pixelforge_edits", "strict": true, "schema": schema}
            });
        }
        let mut request = client.post(&endpoint);
        if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }
        request.json(&payload).send()
    };
    let mut response = post(true).await.map_err(transport_error)?;
    let status = response.status();
    if local
        && matches!(
            status,
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
        )
    {
        let body = read_body(response).await?;
        let error = String::from_utf8_lossy(&body).to_ascii_lowercase();
        ensure!(
            error.contains("response_format") || error.contains("json_schema"),
            "AI provider returned HTTP {status}"
        );
        response = post(false).await.map_err(transport_error)?;
    }
    ensure!(
        response.status().is_success(),
        "AI provider returned HTTP {}",
        response.status()
    );
    extract_content(&read_body(response).await?)
}

#[cfg(test)]
mod tests;
