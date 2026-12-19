//! Stateless Streamable HTTP. Only the editor owns a sharing session.
use super::{DEADLINE, Editor, MAX_CLIENTS, REQUEST_LIMIT, RESPONSE_LIMIT};
use crate::bridge::Bridge;
use http_body_util::{BodyExt, Empty, combinators::BoxBody};
use hyper::{
    Request, Response, StatusCode,
    body::{Body, Bytes, Incoming},
    header::{AUTHORIZATION, CACHE_CONTROL, HOST, HeaderValue, ORIGIN, WWW_AUTHENTICATE},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};
use std::{convert::Infallible, fmt::Write, io, net::Ipv4Addr, sync::Arc};
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, task::JoinSet, time::timeout};

#[cfg(test)]
mod tests;

/// Valid only until the editor stops this share. Never put the token in the URL.
#[derive(Clone)]
pub struct HttpEndpoint {
    pub url: String,
    pub token: String,
}

pub(super) struct Listener {
    pub(super) endpoint: HttpEndpoint,
    socket: TcpListener,
    authority: String,
}

impl Listener {
    /// Fixed default HTTP port for the Streamable HTTP MCP listener.
    const DEFAULT_PORT: u16 = 4417;

    pub(super) async fn bind() -> io::Result<Self> {
        let socket = match TcpListener::bind((Ipv4Addr::LOCALHOST, Self::DEFAULT_PORT)).await {
            Ok(socket) => socket,
            Err(_) => TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?,
        };
        let authority = socket.local_addr()?.to_string();
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(io::Error::other)?;
        let mut token = String::with_capacity(64);
        for byte in bytes {
            write!(token, "{byte:02x}").unwrap();
        }
        let endpoint = HttpEndpoint {
            url: format!("http://{authority}/mcp"),
            token,
        };
        Ok(Self {
            endpoint,
            socket,
            authority,
        })
    }

    pub(super) async fn serve(self, editor: Editor) {
        let config = StreamableHttpServerConfig::default()
            .with_allowed_origins([format!("http://{}", self.authority)])
            .with_allowed_hosts([self.authority])
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(REQUEST_LIMIT);
        let service = Arc::new(StreamableHttpService::new(
            move || Ok(Bridge::Local(editor.clone())),
            Arc::new(NeverSessionManager::default()),
            config,
        ));
        let token: Arc<str> = self.endpoint.token.into();
        let mut clients = JoinSet::new();
        loop {
            tokio::select! {
                _ = clients.join_next(), if !clients.is_empty() => (),
                connection = self.socket.accept(), if clients.len() < MAX_CLIENTS => {
                    let Ok((socket, _)) = connection else { break };
                    let service = service.clone();
                    let token = token.clone();
                    clients.spawn(async move {
                        let handler = service_fn(move |request| {
                            handle(request, service.clone(), token.clone())
                        });
                        let connection = http1::Builder::new()
                            .max_buf_size(32 * 1024)
                            .keep_alive(false)
                            .serve_connection(TokioIo::new(socket), handler);
                        let _ = timeout(DEADLINE, connection).await;
                    });
                }
            }
        }
    }
}

type HttpResponse = Response<BoxBody<Bytes, Infallible>>;

fn empty(status: StatusCode) -> HttpResponse {
    let mut response = Response::new(Empty::new().boxed());
    *response.status_mut() = status;
    response
}

async fn handle(
    mut request: Request<Incoming>,
    service: Arc<StreamableHttpService<Bridge, NeverSessionManager>>,
    token: Arc<str>,
) -> Result<HttpResponse, Infallible> {
    // Check Origin even on unauthenticated requests, including browser preflights.
    let mut origins = request.headers().get_all(ORIGIN).iter();
    if let Some(origin) = origins.next()
        && (origins.next().is_some()
            || !service
                .config
                .allowed_origins
                .iter()
                .any(|allowed| origin == allowed.as_str()))
    {
        return Ok(empty(StatusCode::FORBIDDEN));
    }
    if request.uri() != "/mcp" {
        return Ok(empty(StatusCode::NOT_FOUND));
    }
    let headers = request.headers_mut();
    // Reject ambiguous headers before handing off to the SDK's host validation.
    if [HOST, AUTHORIZATION]
        .iter()
        .any(|key| headers.get_all(key).iter().nth(1).is_some())
    {
        return Ok(empty(StatusCode::BAD_REQUEST));
    }
    let authorized = headers.remove(AUTHORIZATION).is_some_and(|value| {
        value
            .to_str()
            .ok()
            .and_then(|s| s.split_once(' '))
            .is_some_and(|(scheme, secret)| {
                scheme.eq_ignore_ascii_case("Bearer")
                    && bool::from(secret.as_bytes().ct_eq(token.as_bytes()))
            })
    });
    if !authorized {
        let mut response = empty(StatusCode::UNAUTHORIZED);
        response
            .headers_mut()
            .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return Ok(response);
    }
    let mut response = service.handle(request).await;
    if response.body().size_hint().lower() > RESPONSE_LIMIT as u64 {
        return Ok(empty(StatusCode::INTERNAL_SERVER_ERROR));
    }
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}
