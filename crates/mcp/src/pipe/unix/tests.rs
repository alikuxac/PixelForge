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
