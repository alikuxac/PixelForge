//! Each account owns a private directory under the sticky temporary directory.
//! Short paths keep even 64-byte names within macOS's sockaddr_un limit.
use rustix::process::geteuid;
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt},
    path::PathBuf,
};
use tokio::net::{UnixListener, UnixStream};

fn path(name: &str, create: bool) -> io::Result<PathBuf> {
    let uid = geteuid().as_raw();
    let dir = PathBuf::from(format!("/tmp/pixelforge-{uid}"));
    if create {
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
            _ => (),
        }
    }
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "PixelForge requires a private socket directory",
        ));
    }
    Ok(dir.join(format!("{name}.sock")))
}

pub(super) struct Listener {
    socket: UnixListener,
    path: PathBuf,
    _lock: File,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn bind(name: &str) -> io::Result<Listener> {
    let path = path(name, true)?;
    // Keep a stable lock inode across restarts. Only the lock holder may
    // replace the stale socket left behind after an interrupted session.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.try_lock().map_err(io::Error::from)?;
    match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(&path)?,
        Ok(_) => return Err(io::ErrorKind::AddrInUse.into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => (),
        Err(err) => return Err(err),
    }
    let socket = UnixListener::bind(&path)?;
    Ok(Listener {
        socket,
        path,
        _lock: lock,
    })
}

pub(super) struct Connection(pub(super) UnixStream);

pub(super) async fn accept(listener: &Listener) -> io::Result<UnixStream> {
    listener.socket.accept().await.map(|(stream, _)| stream)
}

pub(super) async fn connect(name: &str) -> io::Result<UnixStream> {
    match UnixStream::connect(path(name, false)?).await {
        Err(err) if err.kind() == io::ErrorKind::ConnectionRefused => {
            Err(io::ErrorKind::NotFound.into())
        }
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe::Server;

    #[test]
    fn a_crash_leaves_a_reclaimable_socket_in_a_private_directory() {
        let name = format!("crash-{:0>58}", std::process::id());
        let path = path(&name, true).unwrap();
        let meta = path.parent().unwrap().symlink_metadata().unwrap();
        assert_eq!(meta.mode() & 0o777, 0o700);
        assert_eq!(meta.uid(), geteuid().as_raw());
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        assert!(path.exists());
        let server = Server::start_named(&name, || {}).unwrap();
        assert!(path.exists());
        drop(server);
        assert!(!path.exists());
    }
}
