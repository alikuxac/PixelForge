use super::{Request, Response, Server, call_named};
use std::io;
use std::time::Duration;
#[cfg(windows)]
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::sync::mpsc;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

fn instance(test: &str) -> String {
    format!("test-{test}-{}", std::process::id())
}

#[tokio::test]
async fn unconsumed_reply_does_not_keep_the_editor_pipe_open_on_drop() {
    let name = instance("blocked");
    let mut server = Server::start_named(&name, || {}).unwrap();
    let mut pipe = super::transport::connect(&name).await.unwrap();
    let data = br#"{"tool":"list_documents"}"#;
    pipe.write_u32(data.len() as u32).await.unwrap();
    pipe.write_all(data).await.unwrap();
    let request = timeout(Duration::from_secs(3), server.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    request
        .reply
        .send(Response::Error("x".repeat(1024 * 1024)))
        .unwrap();
    let size = timeout(Duration::from_secs(3), pipe.read_u32())
        .await
        .unwrap()
        .unwrap();
    assert!(size > 1024 * 1024);
    assert_eq!(pipe.read_u8().await.unwrap(), b'{');
    let start = std::time::Instant::now();
    drop(server);
    assert!(start.elapsed() < Duration::from_secs(2));
    let _restarted = Server::start_named(&name, || {}).unwrap();
    drop(pipe);
}

#[tokio::test]
async fn waiting_client_gets_capacity_when_a_previous_one_disconnects() {
    let name = instance("busy");
    let mut server = Server::start_named(&name, || {}).unwrap();
    let mut clients = Vec::new();
    let mut pending = Vec::new();
    for _ in 0..4 {
        let name = name.clone();
        clients.push(tokio::spawn(async move {
            call_named(&name, Request::ListDocuments {}).await
        }));
        pending.push(
            timeout(Duration::from_secs(3), server.receiver.recv())
                .await
                .unwrap()
                .unwrap(),
        );
    }
    let contender = tokio::spawn(async move { call_named(&name, Request::ListDocuments {}).await });
    assert!(
        timeout(Duration::from_millis(120), server.receiver.recv())
            .await
            .is_err()
    );
    clients.pop().unwrap().abort();
    let next = timeout(Duration::from_secs(3), server.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(pending.last().unwrap().reply.is_closed());
    next.reply.send(Response::Json(42.into())).unwrap();
    assert!(matches!(contender.await.unwrap().unwrap(), Response::Json(value) if value == 42));
    drop(server);
    for client in clients {
        assert!(client.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn invalid_frames_never_reach_the_editor_or_disable_the_listener() {
    let name = instance("malformed");
    let mut server = Server::start_named(&name, || {}).unwrap();
    for (size, body) in [(0, ""), (1024 * 1024 + 1, ""), (3, "bad")] {
        let mut pipe = super::transport::connect(&name).await.unwrap();
        pipe.write_u32(size).await.unwrap();
        if !body.is_empty() {
            pipe.write_all(body.as_bytes()).await.unwrap();
        }
        assert!(
            timeout(Duration::from_secs(2), pipe.read_u8())
                .await
                .unwrap()
                .is_err()
        );
    }
    assert!(matches!(
        server.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    let client = tokio::spawn(async move { call_named(&name, Request::ListDocuments {}).await });
    let next = timeout(Duration::from_secs(3), server.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    next.reply.send(Response::Json(42.into())).unwrap();
    assert!(matches!(client.await.unwrap().unwrap(), Response::Json(value) if value == 42));
}

#[test]
fn only_local_instance_suffixes_are_valid() {
    for name in [
        "",
        "..",
        r"other\pipe",
        "elsewhere/x",
        "bad\0name",
        &"a".repeat(65),
    ] {
        let result = Server::start_named(name, || {});
        assert_eq!(result.err().unwrap().kind(), io::ErrorKind::InvalidInput);
    }
}

#[tokio::test]
async fn missing_listener_is_not_found() {
    let error = call_named(&instance("missing"), Request::ListDocuments {})
        .await
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[tokio::test]
async fn one_editor_owns_the_endpoint_and_wakes_for_a_request() {
    let name = instance("roundtrip");
    let (wake, mut wakes) = mpsc::channel(1);
    let mut server = Server::start_named(&name, move || {
        let _ = wake.try_send(());
    })
    .unwrap();
    assert!(Server::start_named(&name, || {}).is_err());
    let client = tokio::spawn(async move {
        call_named(
            &name,
            Request::InspectDocument {
                document_id: "abc".into(),
            },
        )
        .await
    });
    timeout(Duration::from_secs(3), wakes.recv())
        .await
        .unwrap()
        .unwrap();
    let incoming = server.try_recv().unwrap();
    assert!(
        matches!(incoming.request, Request::InspectDocument { document_id } if document_id == "abc")
    );
    incoming.reply.send(Response::Json(42.into())).unwrap();
    assert!(matches!(client.await.unwrap().unwrap(), Response::Json(value) if value == 42));
}

#[tokio::test]
async fn dropping_the_server_cancels_an_unanswered_call_and_releases_the_pipe() {
    let name = instance("cancel");
    let mut server = Server::start_named(&name, || {}).unwrap();
    let client_name = name.clone();
    let client =
        tokio::spawn(async move { call_named(&client_name, Request::ListDocuments {}).await });
    let pending = timeout(Duration::from_secs(3), server.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    drop(server);
    assert!(pending.reply.is_closed());
    assert!(
        timeout(Duration::from_secs(1), client)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    let _restarted = Server::start_named(&name, || {}).unwrap();
}

#[tokio::test]
async fn rejects_oversized_request_before_sending_it() {
    let name = instance("request-limit");
    let mut server = Server::start_named(&name, || {}).unwrap();
    let request = Request::InspectDocument {
        document_id: "x".repeat(1024 * 1024),
    };
    assert_eq!(
        call_named(&name, request).await.unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert!(matches!(
        server.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

#[tokio::test]
async fn accepts_a_request_exactly_one_mib_long() {
    let name = instance("exact");
    let mut server = Server::start_named(&name, || {}).unwrap();
    let length = 1024 * 1024 - br#"{"tool":"inspect_document","document_id":""}"#.len();
    let request = Request::InspectDocument {
        document_id: "x".repeat(length),
    };
    let client = tokio::spawn(async move { call_named(&name, request).await });
    let incoming = timeout(Duration::from_secs(3), server.receiver.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(incoming.request, Request::InspectDocument { document_id } if document_id.len() == length)
    );
    incoming.reply.send(Response::Json(42.into())).unwrap();
    assert!(matches!(client.await.unwrap().unwrap(), Response::Json(value) if value == 42));
}

#[cfg(windows)]
#[tokio::test]
async fn client_rejects_an_oversized_reply_header_without_waiting_for_a_body() {
    let name = instance("bad-reply");
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(format!(r"\\.\pipe\PixelForge-MCP-v1-{name}"))
        .unwrap();
    let client = tokio::spawn(async move { call_named(&name, Request::ListDocuments {}).await });
    server.connect().await.unwrap();
    let length = server.read_u32().await.unwrap();
    let mut request = vec![0; length as usize];
    server.read_exact(&mut request).await.unwrap();
    server.write_u32(8 * 1024 * 1024 + 1).await.unwrap();
    let error = timeout(Duration::from_secs(2), client)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[tokio::test]
async fn large_previews_are_complete_or_explicitly_rejected() {
    let name = instance("preview");
    let mut server = Server::start_named(&name, || {}).unwrap();
    for size in [256 * 1024, 8 * 1024 * 1024] {
        let client_name = name.clone();
        let client = tokio::spawn(async move {
            call_named(
                &client_name,
                Request::RenderPreview {
                    document_id: "abc".into(),
                    frame: None,
                },
            )
            .await
        });
        let incoming = timeout(Duration::from_secs(3), server.receiver.recv())
            .await
            .unwrap()
            .unwrap();
        incoming
            .reply
            .send(Response::Preview {
                metadata: 42.into(),
                png_base64: "a".repeat(size),
            })
            .unwrap();
        let response = client.await.unwrap().unwrap();
        if size == 256 * 1024 {
            assert!(
                matches!(response, Response::Preview {png_base64, ..} if png_base64 == "a".repeat(size))
            );
        } else {
            assert!(matches!(response, Response::Error(_)));
        }
    }
}
