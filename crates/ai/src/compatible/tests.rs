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
async fn rejects_redirects_provider_errors_and_oversized_bodies_without_echoing_keys() -> Result<()>
{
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
