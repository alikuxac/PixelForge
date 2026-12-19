//! Both local transports feed the same bounded queue on the editor thread.
//! There is intentionally no request for applying or accepting an edit.
mod http;
use crate::{Request, Response};
pub use http::HttpEndpoint;
use std::{io, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::timeout,
};

#[cfg(windows)]
#[path = "pipe/windows.rs"]
mod transport;
#[cfg(unix)]
#[path = "pipe/unix.rs"]
mod transport;

const REQUEST_LIMIT: usize = 1024 * 1024;
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const MAX_CLIENTS: usize = 4;
const DEADLINE: Duration = Duration::from_secs(15);
const CHUNK: usize = 32 * 1024;
const ACK: u8 = 0x06;

fn validate_name(name: &str) -> io::Result<()> {
    if !(1..=64).contains(&name.len())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid PixelForge MCP instance name",
        ));
    }
    Ok(())
}

pub struct Incoming {
    pub request: Request,
    pub reply: oneshot::Sender<Response>,
}

#[derive(Clone)]
pub(crate) struct Editor {
    sender: mpsc::Sender<Incoming>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

impl Editor {
    pub(crate) async fn call(&self, request: Request) -> io::Result<Response> {
        let (reply, response) = oneshot::channel();
        self.sender
            .send(Incoming { request, reply })
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        (self.repaint)();
        response.await.map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

pub struct Server {
    receiver: mpsc::Receiver<Incoming>,
    stop: Option<oneshot::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
    http_endpoint: Option<HttpEndpoint>,
}

impl Server {
    pub fn start(repaint: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Self::start_named(&instance_name()?, repaint)
    }

    /// Also expose MCP on a private, ephemeral loopback port for this share.
    pub fn start_with_http(repaint: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Self::start_named_with_http(&instance_name()?, repaint)
    }

    /// Start an isolated local instance with both transports.
    pub fn start_named_with_http(
        name: &str,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::start_inner(name, repaint, true)
    }

    pub fn http_endpoint(&self) -> Option<&HttpEndpoint> {
        self.http_endpoint.as_ref()
    }

    /// The instance is a local suffix. Supplying a path is an error.
    pub fn start_named(name: &str, repaint: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Self::start_inner(name, repaint, false)
    }

    fn start_inner(
        name: &str,
        repaint: impl Fn() + Send + Sync + 'static,
        with_http: bool,
    ) -> io::Result<Self> {
        validate_name(name)?;
        let name = name.to_owned();
        let (sender, receiver) = mpsc::channel(MAX_CLIENTS);
        let (stop, stopped) = oneshot::channel();
        let (ready, startup) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("pixelforge-mcp".into())
            .spawn(move || {
                let (runtime, listener, http) = match bind(&name, with_http) {
                    Ok(started) => started,
                    Err(err) => {
                        let _ = ready.send(Err(err));
                        return;
                    }
                };
                let _ = ready.send(Ok(http.as_ref().map(|s| s.endpoint.clone())));
                let editor = Editor { sender, repaint: Arc::new(repaint) };
                runtime.block_on(async move {
                    tokio::select! {
                        _ = stopped => (),
                        _ = serve(listener, editor.clone()) => (),
                        _ = async { if let Some(http) = http { http.serve(editor).await } }, if with_http => (),
                    }
                });
            })?;
        let mut server = Server {
            receiver,
            stop: Some(stop),
            worker: Some(worker),
            http_endpoint: None,
        };
        server.http_endpoint = startup.recv().map_err(io::Error::other)??;
        Ok(server)
    }

    pub fn try_recv(&mut self) -> Result<Incoming, mpsc::error::TryRecvError> {
        loop {
            let incoming = self.receiver.try_recv()?;
            if !incoming.reply.is_closed() {
                return Ok(incoming);
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.receiver.close();
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn instance_name() -> io::Result<String> {
    match std::env::var("PIXELFORGE_MCP_INSTANCE") {
        Ok(name) => Ok(name),
        Err(std::env::VarError::NotPresent) => Ok("default".into()),
        Err(err) => Err(io::Error::new(io::ErrorKind::InvalidInput, err)),
    }
}

pub async fn call(request: Request) -> io::Result<Response> {
    call_named(&instance_name()?, request).await
}

fn bind(
    name: &str,
    with_http: bool,
) -> io::Result<(
    tokio::runtime::Runtime,
    transport::Listener,
    Option<http::Listener>,
)> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _guard = runtime.enter();
        transport::bind(name)?
    };
    let http = with_http
        .then(|| runtime.block_on(http::Listener::bind()))
        .transpose()?;
    Ok((runtime, listener, http))
}

async fn serve(listener: transport::Listener, editor: Editor) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            _ = clients.join_next(), if !clients.is_empty() => (),
            connection = transport::accept(&listener), if clients.len() < MAX_CLIENTS => {
                let Ok(pipe) = connection else { break };
                let mut pipe = transport::Connection(pipe);
                let editor = editor.clone();
                clients.spawn(async move {
                    let _ = timeout(DEADLINE, exchange(&mut pipe.0, editor)).await;
                });
            }
        }
    }
}

async fn exchange(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    editor: Editor,
) -> io::Result<()> {
    let request = read_frame(pipe, REQUEST_LIMIT).await?;
    let result = tokio::select! {
        response = editor.call(request) => response?,
        _ = pipe.read_u8() => return Ok(()),
    };
    let data = encode(&result, RESPONSE_LIMIT).or_else(|_| {
        encode(
            &Response::Error("Editor reply exceeds the 8 MiB limit".into()),
            RESPONSE_LIMIT,
        )
    })?;
    write_frame(pipe, &data).await?;
    // Wait for the client's close before releasing the server's write buffer.
    let _ = pipe.read_u8().await;
    Ok(())
}

/// Connect to a particular local instance without modifying process settings.
pub async fn call_named(name: &str, request: Request) -> io::Result<Response> {
    validate_name(name)?;
    let data = encode(&request, REQUEST_LIMIT)?;
    timeout(DEADLINE, async {
        let mut pipe = transport::connect(name).await?;
        write_frame(&mut pipe, &data).await?;
        read_frame(&mut pipe, RESPONSE_LIMIT).await
    })
    .await?
}

fn encode(message: &impl serde::Serialize, limit: usize) -> io::Result<Vec<u8>> {
    let data = serde_json::to_vec(message)?;
    if data.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "PixelForge MCP message exceeds size limit",
        ));
    }
    Ok(data)
}

// A Windows overlapped write can outlive the task if the peer stops reading.
// Keep each write smaller than the pipe buffer, acknowledging chunks as read.
async fn write_frame(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    data: &[u8],
) -> io::Result<()> {
    pipe.write_u32(data.len() as u32).await?;
    for (index, chunk) in data.chunks(CHUNK).enumerate() {
        if index != 0 && pipe.read_u8().await? != ACK {
            return Err(io::ErrorKind::InvalidData.into());
        }
        pipe.write_all(chunk).await?;
    }
    Ok(())
}

async fn read_frame<T: serde::de::DeserializeOwned>(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    limit: usize,
) -> io::Result<T> {
    let size = pipe.read_u32().await? as usize;
    if size == 0 || size > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid PixelForge MCP frame length",
        ));
    }
    let mut data = vec![0; size];
    for (index, chunk) in data.chunks_mut(CHUNK).enumerate() {
        if index != 0 {
            pipe.write_u8(ACK).await?;
        }
        pipe.read_exact(chunk).await?;
    }
    serde_json::from_slice(&data).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

#[cfg(test)]
mod tests;
