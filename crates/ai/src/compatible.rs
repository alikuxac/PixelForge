//! OpenAI-compatible Chat Completions. The caller validates the returned JSON
//! against the same edit rules as every other provider before making a preview.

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

/// The full API root, including the configured path (typically /v1).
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
        // Keep local prompts and keys on loopback even with a system proxy or
        // a custom DNS mapping for localhost.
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

/// List model IDs without sending a prompt, artwork or an edit schema.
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
        // A few local Chat Completions servers reject response_format. Only
        // retry explicit format errors, never a timeout or completed generation.
        let body = read_body(response).await?;
        let error = String::from_utf8_lossy(&body).to_ascii_lowercase();
        ensure!(
            error.contains("response_format") || error.contains("json_schema"),
            "AI provider returned HTTP {status}"
        );
        response = post(false).await.map_err(transport_error)?;
    }
    // Never show error bodies or redirect destinations. They may echo secrets.
    ensure!(
        response.status().is_success(),
        "AI provider returned HTTP {}",
        response.status()
    );
    extract_content(&read_body(response).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Request, edit_schema};
    use pixelforge_engine::{Cel, Editor, Point};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    const EDIT: &str = r##"{"summary":"Spark","commands":[{"op":"pixel","x":1,"y":0,"color":"#ff8800"},{"op":"duplicate_frame"},{"op":"move","dx":1,"dy":0}]}"##;

    fn success() -> String {
        let body = json!({"choices":[{"finish_reason":"stop","message":{"content":EDIT}}]});
        format!("200 OK\r\n\r\n{body}")
    }

    // Use a fresh loopback port per test. Connection close delimits each
    // response, exercising the receive limit even without Content-Length.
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
                let headers = headers.to_ascii_lowercase();
                let len = headers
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
                requests.push((headers, json));
                let response = format!("HTTP/1.1 {reply}");
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
            requests
        });
        Ok((url, task))
    }

    #[test]
    fn normalizes_roots_and_rejects_unsafe_urls() -> Result<()> {
        assert_eq!(
            normalize_base_url("  https://Example.com:443/api/v1//  ")?,
            "https://example.com/api/v1"
        );
        for root in [
            "http://localhost:9000",
            "http://127.0.0.1",
            "http://[::1]/v1",
        ] {
            assert_eq!(normalize_base_url(root)?, root);
        }
        for invalid in [
            "",
            "file:///v1",
            "https:///example.com",
            "https:example.com/path://foo",
            "http://example.com/v1",
            "http://localhost.example.com/",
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
    async fn model_listing_uses_the_api_root_and_never_posts_artwork() -> Result<()> {
        let list = json!({"data":[
            {"id":" z "}, {"id":"a"}, {"id":"a"}, {"id":""}, {},
            {"id":"test-key"}, {"id":"x\ny"}, {"id":"z".repeat(257)}
        ]});
        let (url, server) = mock(vec![format!("200 OK\r\n\r\n{list}"); 2]).await?;
        assert_eq!(list_models(&url, Some(" test-key ")).await?, ["a", "z"]);
        assert!(list_models(&url, None).await.is_ok());
        let requests = server.await?;
        for (headers, body) in &requests {
            assert!(headers.starts_with("get /api/v1/models http/1.1\r\n"));
            assert!(body.is_null());
        }
        assert!(
            requests[0]
                .0
                .contains("\r\nauthorization: bearer test-key\r\n")
        );
        assert!(!requests[1].0.contains("authorization:"));
        Ok(())
    }

    #[tokio::test]
    async fn model_listing_handles_unavailable_or_invalid_catalogs_privately() -> Result<()> {
        for (reply, expected) in [
            ("302 Found\r\nLocation: /test-key\r\n\r\n", "302"),
            ("401 Unauthorized\r\n\r\ntest-key", "401"),
            ("200 OK\r\nContent-Length: 99999999\r\n\r\n", "too large"),
            ("200 OK\r\n\r\ninvalid test-key", "Invalid"),
            ("200 OK\r\n\r\n{\"data\":[]}", "no models"),
        ] {
            let (url, server) = mock(vec![reply.into()]).await?;
            let error = list_models(&url, Some("test-key")).await.unwrap_err();
            assert!(!format!("{error:#}").contains("test-key"));
            assert!(error.to_string().contains(expected), "{error}");
            server.await?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn structured_edit_is_previewed_then_accepted_and_undone_once() -> Result<()> {
        let (url, server) = mock(vec![success()]).await?;
        let schema = edit_schema();
        let text = generate(&url, "model", Some("test-key"), "draw a spark", &schema).await?;
        let requests = server.await?;
        let (headers, body) = &requests[0];
        assert!(headers.starts_with("post /api/v1/chat/completions http/1.1\r\n"));
        assert!(headers.contains("\r\nauthorization: bearer test-key\r\n"));
        assert_eq!(body["model"], "model");
        assert_eq!(body["messages"][1]["content"], "draw a spark");
        assert_eq!(body["response_format"]["type"], "json_schema");
        assert_eq!(body["response_format"]["json_schema"]["strict"], true);
        assert_eq!(body["response_format"]["json_schema"]["schema"], schema);
        assert!(!body.to_string().contains("test-key"));

        let mut editor = Editor::new(Cel::new(4, 2, Point::default())?);
        let before = editor.project();
        let proposal = Request::new(&editor, "draw a spark", None)?.preview(&text)?;
        assert_eq!(proposal.command_count, 3);
        assert_eq!(editor.project(), before);
        assert!(editor.accept_batch(proposal.batch)?);
        assert_eq!(editor.frame_count(), 2);
        for frame in 0..2 {
            let pixel = editor
                .composite_frame(frame)?
                .get(Point::new(frame as i32 + 1, 0));
            assert_eq!(pixel, Some([255, 136, 0, 255]));
        }
        assert!(editor.undo());
        assert_eq!(editor.project(), before);
        Ok(())
    }

    #[tokio::test]
    async fn keyless_local_server_can_request_plain_json() -> Result<()> {
        let (url, server) = mock(vec![
            "400 Bad Request\r\n\r\nunsupported response_format".into(),
            success(),
        ])
        .await?;
        let schema = edit_schema();
        assert_eq!(generate(&url, "local", None, "draw", &schema).await?, EDIT);
        let requests = server.await?;
        assert!(
            requests
                .iter()
                .all(|(headers, _)| !headers.contains("authorization:"))
        );
        assert!(requests[0].1.get("response_format").is_some());
        let retry = &requests[1].1;
        assert!(retry.get("response_format").is_none());
        assert!(
            retry["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains(&schema.to_string())
        );
        assert_eq!(retry["messages"][1]["content"], "draw");
        Ok(())
    }

    #[tokio::test]
    async fn rejects_redirects_provider_errors_and_oversized_bodies_without_echoing_keys()
    -> Result<()> {
        for (reply, expected) in [
            (
                "307 Temporary Redirect\r\nLocation: /test-key\r\n\r\n".into(),
                "307",
            ),
            ("401 Unauthorized\r\n\r\nInvalid key test-key".into(), "401"),
            ("400 Bad Request\r\n\r\nunknown model".into(), "400"),
            (
                "200 OK\r\nContent-Length: 99999999\r\n\r\n".into(),
                "too large",
            ),
            (
                format!("200 OK\r\n\r\n{}", "x".repeat(MAX_RESPONSE_BYTES + 1)),
                "too large",
            ),
        ] {
            let (url, server) = mock(vec![reply]).await?;
            let error = generate(&url, "model", Some("test-key"), "draw", &edit_schema())
                .await
                .unwrap_err();
            assert!(!format!("{error:#}").contains("test-key"));
            assert!(error.to_string().contains(expected), "{error}");
            server.await?;
        }
        Ok(())
    }

    #[test]
    fn rejects_invalid_refused_or_incomplete_generations() {
        for body in [
            "invalid",
            r#"{"choices":[]}"#,
            r#"{"choices":[{"message":{"content":""}}]}"#,
            r#"{"choices":[{"message":{"refusal":"declined","content":"{}"}}]}"#,
            r#"{"choices":[{"finish_reason":"length","message":{"content":"{}"}}]}"#,
        ] {
            assert!(extract_content(body.as_bytes()).is_err());
        }
    }
}
