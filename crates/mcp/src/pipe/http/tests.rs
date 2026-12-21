use super::{HttpEndpoint, REQUEST_LIMIT};
use crate::{
    Request, Response,
    pipe::{Server, call_named},
};
use reqwest::{Client, RequestBuilder, StatusCode, Url};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{sync::mpsc, time::timeout};

const WAIT: Duration = Duration::from_secs(5);

fn client() -> Client {
    Client::builder().no_proxy().timeout(WAIT).build().unwrap()
}

fn post(client: &Client, endpoint: &HttpEndpoint) -> RequestBuilder {
    client
        .post(&endpoint.url)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25")
        .bearer_auth(&endpoint.token)
}

fn rpc(client: &Client, endpoint: &HttpEndpoint, method: &str, params: Value) -> RequestBuilder {
    post(client, endpoint).json(&json!({"jsonrpc":"2.0", "id":3, "method":method, "params":params}))
}

async fn response(request: RequestBuilder) -> Value {
    let reply = request.send().await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    assert_eq!(reply.headers()["cache-control"], "no-store");
    let message = reply.json::<Value>().await.unwrap();
    assert_eq!(message["id"], 3);
    message
}

#[tokio::test]
async fn sharing_is_opt_in_and_rotates_the_token_when_restarted() {
    let name = format!("http-opt-in-{}", std::process::id());
    let pipe = Server::start_named(&name, || {}).unwrap();
    assert!(pipe.http_endpoint().is_none());
    drop(pipe);

    let server = Server::start_inner(&name, || {}, true).unwrap();
    let endpoint = server.http_endpoint().unwrap().clone();
    let url = Url::parse(&endpoint.url).unwrap();
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert!(url.port().unwrap() > 1023);
    assert_eq!(url.path(), "/mcp");
    assert!(url.query().is_none());
    assert_eq!(endpoint.token.len(), 64);
    drop(server);
    let client = client();
    assert!(post(&client, &endpoint).send().await.is_err());
    let server = Server::start_inner(&name, || {}, true).unwrap();
    let next = server.http_endpoint().unwrap();
    assert!(next.token != endpoint.token);
    let stale = client
        .post(&next.url)
        .bearer_auth(endpoint.token)
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rejects_untrusted_requests_without_contacting_the_editor() {
    let name = format!("http-guard-{}", std::process::id());
    let mut server = Server::start_inner(&name, || {}, true).unwrap();
    let endpoint = server.http_endpoint().unwrap();
    let client = client();
    let list = || {
        rpc(
            &client,
            endpoint,
            "tools/call",
            json!({"name":"list_documents"}),
        )
    };
    let unsigned = client.get(&endpoint.url).send().await.unwrap();
    assert_eq!(unsigned.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(unsigned.headers()["www-authenticate"], "Bearer");
    for (request, status) in [
        (
            client
                .get(&endpoint.url)
                .header("Origin", "https://example.org"),
            StatusCode::FORBIDDEN,
        ),
        (
            list().header("Origin", "https://example.org"),
            StatusCode::FORBIDDEN,
        ),
        (list().header("Host", "example.org"), StatusCode::FORBIDDEN),
        (list().header("Host", "127.0.0.1:1"), StatusCode::FORBIDDEN),
        (list().header("Origin", "null"), StatusCode::FORBIDDEN),
        (
            list().header("Authorization", "Bearer invalid"),
            StatusCode::BAD_REQUEST,
        ),
        (list().query(&[("key", "test")]), StatusCode::NOT_FOUND),
        (
            client.get(&endpoint.url).bearer_auth(&endpoint.token),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            post(&client, endpoint).json(&"x".repeat(REQUEST_LIMIT)),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        assert_eq!(request.send().await.unwrap().status(), status);
    }
    let invalid = rpc(
        &client,
        endpoint,
        "tools/call",
        json!({"name":"apply_edits"}),
    );
    assert_eq!(response(invalid).await["error"]["code"], -32602);
    assert!(matches!(
        server.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

#[tokio::test]
async fn disconnecting_closes_the_editor_reply_channel() {
    let name = format!("http-abort-{}", std::process::id());
    let mut server = Server::start_inner(&name, || {}, true).unwrap();
    let client = client();
    let request = rpc(
        &client,
        server.http_endpoint().unwrap(),
        "tools/call",
        json!({"name":"list_documents"}),
    );
    let pending = tokio::spawn(request.send());
    let mut incoming = timeout(WAIT, server.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    pending.abort();
    let _ = pending.await;
    drop(client);
    timeout(WAIT, incoming.reply.closed()).await.unwrap();
}

#[tokio::test]
async fn http_handshake_and_stdio_calls_use_the_same_editor_queue() {
    let name = format!("http-shared-{}", std::process::id());
    let (wake, mut wakes) = mpsc::unbounded_channel();
    let mut server = Server::start_inner(
        &name,
        move || {
            let _ = wake.send(());
        },
        true,
    )
    .unwrap();
    let endpoint = server.http_endpoint().unwrap().clone();
    let client = client();
    let hello = response(rpc(
        &client,
        &endpoint,
        "initialize",
        json!({
            "protocolVersion":"2025-11-25", "capabilities":{},
            "clientInfo":{"name":"local-test","version":"1"}
        }),
    ))
    .await;
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(hello["result"]["serverInfo"]["name"], "pixelforge-mcp");
    let initialized = post(&client, &endpoint)
        .json(&json!({
            "jsonrpc":"2.0", "method":"notifications/initialized"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(initialized.status(), StatusCode::ACCEPTED);
    let listing = response(rpc(&client, &endpoint, "tools/list", json!({}))).await;
    let tools = listing["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 7);
    assert!(tools.iter().any(|tool| tool["name"] == "propose_edits"));
    assert!(tools.iter().any(|tool| tool["name"] == "export_custom"));

    let call = rpc(
        &client,
        &endpoint,
        "tools/call",
        json!({
            "name":"propose_edits", "arguments":{
                "document_id":"doc", "revision":7, "summary":"Frame", "commands":[{"op":"add_frame"}]
            }
        }),
    );
    let http = tokio::spawn(response(call));
    timeout(WAIT, wakes.recv()).await.unwrap().unwrap();
    let incoming = server.try_recv().unwrap();
    assert!(matches!(
        incoming.request,
        Request::ProposeEdits { revision: 7, .. }
    ));
    incoming
        .reply
        .send(Response::Json(json!({"proposal_id":"p"})))
        .unwrap();
    assert_eq!(
        http.await.unwrap()["result"]["structuredContent"]["proposal_id"],
        "p"
    );

    let pipe = tokio::spawn(async move {
        call_named(
            &name,
            Request::ProposalStatus {
                proposal_id: "p".into(),
            },
        )
        .await
    });
    timeout(WAIT, wakes.recv()).await.unwrap().unwrap();
    let incoming = server.try_recv().unwrap();
    assert!(
        matches!(incoming.request, Request::ProposalStatus {proposal_id} if proposal_id == "p")
    );
    incoming
        .reply
        .send(Response::Json(json!({"status":"pending"})))
        .unwrap();
    assert!(
        matches!(pipe.await.unwrap().unwrap(), Response::Json(result) if result["status"] == "pending")
    );

    let request = rpc(
        &client,
        &endpoint,
        "tools/call",
        json!({"name":"list_documents"}),
    );
    let pending = tokio::spawn(request.send());
    timeout(WAIT, wakes.recv()).await.unwrap().unwrap();
    let incoming = server.try_recv().unwrap();
    drop(server);
    assert!(incoming.reply.is_closed());
    assert!(pending.await.unwrap().is_err());
}
