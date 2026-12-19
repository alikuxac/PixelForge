use interprocess::os::windows::{
    named_pipe::{
        PipeListenerOptions,
        pipe_mode::Bytes,
        tokio::{DuplexPipeStream, PipeListener},
    },
    security_descriptor::SecurityDescriptor,
};
use std::{io, time::Duration};
use tokio::{
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    time::sleep,
};
use widestring::u16cstr;

const ERROR_PIPE_BUSY: i32 = 231;

fn path(name: &str) -> String {
    format!(r"\\.\pipe\PixelForge-MCP-v1-{name}")
}

pub(super) type Listener = PipeListener<Bytes, Bytes>;
pub(super) fn bind(name: &str) -> io::Result<Listener> {
    let path = path(name);
    // Protected DACL, OWNER RIGHTS only. interprocess claims the first instance
    // on creation and creates a replacement listener on each accept.
    let owner = SecurityDescriptor::deserialize(u16cstr!("D:(A;;GA;;;WD)"))?;
    let options = PipeListenerOptions::new()
        .path(path.as_str())
        .accept_remote(false)
        .security_descriptor(Some(owner))
        .input_buffer_size_hint(64 * 1024)
        .output_buffer_size_hint(64 * 1024);
    options.create_tokio_duplex::<Bytes>()
}

pub(super) async fn accept(listener: &Listener) -> io::Result<DuplexPipeStream<Bytes>> {
    listener.accept().await
}

// Do not let an aborted request enqueue a background flush. A client which
// stopped reading must not keep the pipe open after sharing ends.
pub(super) struct Connection(pub(super) DuplexPipeStream<Bytes>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.assume_flushed();
    }
}

pub(super) async fn connect(name: &str) -> io::Result<NamedPipeClient> {
    let path = path(name);
    loop {
        match ClientOptions::new().open(&path) {
            Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                sleep(Duration::from_millis(20)).await
            }
            result => return result,
        }
    }
}
