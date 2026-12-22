use anyhow::{Result, anyhow, ensure};
use reqwest::{Client, Response, Url, redirect::Policy};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

pub const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

pub fn is_loopback(url: &Url) -> bool {
    match url.host_str() {
        Some("localhost" | "[::1]") => true,
        Some(host) => host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

pub fn parse_base_url(base_url: &str) -> Result<Url> {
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

pub fn validate_key(key: &str) -> Result<&str> {
    let key = key.trim();
    ensure!(
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()),
        "Invalid API key"
    );
    Ok(key)
}

pub fn optional_key(api_key: Option<&str>) -> Result<Option<&str>> {
    api_key
        .filter(|key| !key.trim().is_empty())
        .map(validate_key)
        .transpose()
}

pub fn transport_error(error: reqwest::Error) -> anyhow::Error {
    if error.is_timeout() {
        anyhow!("The AI provider timed out")
    } else if error.is_connect() {
        anyhow!("Could not connect to the AI provider. Check the base URL and TLS certificate.")
    } else {
        anyhow!("Could not complete the AI provider request")
    }
}

pub async fn read_body(mut response: Response) -> Result<Vec<u8>> {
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

pub fn client(local: bool, timeout: Duration) -> Result<Client> {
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

pub fn error_hint(body: &[u8], status: reqwest::StatusCode) -> String {
    let text = String::from_utf8_lossy(body);
    let lower = text.to_ascii_lowercase();
    if lower.contains("model") && (lower.contains("not found") || lower.contains("does not exist"))
    {
        return format!("AI provider returned HTTP {status}: unknown model");
    }
    if lower.contains("context") && (lower.contains("length") || lower.contains("too long")) {
        return format!("AI provider returned HTTP {status}: the conversation is too long");
    }
    format!("AI provider returned HTTP {status}")
}
