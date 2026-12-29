//! Files, sockets and console, by descriptor.
//!
//! Results: -1 is an error, -2 means "try again" (non-blocking socket), -3 an unknown host.

#[cfg(unix)]
pub use native::*;
#[cfg(target_family = "wasm")]
pub use browser::*;

#[cfg(unix)]
mod native {
    use std::io::{Error, ErrorKind, Write};
    use std::mem::ManuallyDrop;
    use std::net::{TcpListener, TcpStream, ToSocketAddrs};
    use std::os::fd::{FromRawFd, IntoRawFd};

    pub fn print(fd: i32, b: &[u8]) {
        let _ = if fd == 1 { std::io::stdout().write_all(b).and_then(|_| std::io::stdout().flush()) } else { std::io::stderr().write_all(b) };
    }
    /// Modes: read, write, append, create a new file.
    pub fn open(path: &str, mode: i32) -> i32 {
        let mut o = std::fs::OpenOptions::new();
        match mode { 0 => o.read(true), 1 => o.write(true).create(true).truncate(true), 2 => o.append(true).create(true), _ => o.write(true).create_new(true) };
        match o.open(path) {
            Ok(f) if !f.metadata().is_ok_and(|m| m.is_dir()) => f.into_raw_fd(),
            _ => -1,
        }
    }
    fn result(r: isize) -> i32 {
        if r >= 0 { return r as i32; }
        match Error::last_os_error().kind() { ErrorKind::WouldBlock | ErrorKind::Interrupted => -2, _ => -1 }
    }
    // SAFETY, for the three below: the kernel checks descriptors, and buffers are slices.
    pub fn read(fd: i32, b: &mut [u8]) -> i32 { result(unsafe { libc::read(fd, b.as_mut_ptr().cast(), b.len()) }) }
    pub fn write(fd: i32, b: &[u8]) -> i32 { result(unsafe { libc::write(fd, b.as_ptr().cast(), b.len()) }) }
    pub fn close(fd: i32) { unsafe { libc::close(fd); } }

    /// Borrows a listener without closing it at the end of the scope.
    fn listener(fd: i32) -> ManuallyDrop<TcpListener> { ManuallyDrop::new(unsafe { TcpListener::from_raw_fd(fd) }) }
    fn ready(s: TcpStream) -> i32 {
        let _ = s.set_nonblocking(true).and_then(|_| s.set_nodelay(true));
        s.into_raw_fd()
    }
    pub fn listen(host: &str, port: u16) -> i32 {
        match TcpListener::bind((host, port)) {
            Ok(l) if l.set_nonblocking(true).is_ok() => l.into_raw_fd(),
            _ => -1,
        }
    }
    pub fn accept(fd: i32) -> i32 {
        match listener(fd).accept() {
            Ok((s, _)) => ready(s),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted | ErrorKind::ConnectionAborted) => -2,
            Err(_) => -1,
        }
    }
    pub fn port(fd: i32) -> i32 { listener(fd).local_addr().map_or(0, |p| p.port() as i32) }
    pub fn connect(host: &str, port: u16) -> i32 {
        match (host, port).to_socket_addrs() {
            Err(_) => -3,
            Ok(addrs) => TcpStream::connect(&addrs.collect::<Vec<_>>()[..]).map_or(-1, ready),
        }
    }
}

/// The page only has a console: everything else fails.
#[cfg(target_family = "wasm")]
mod browser {
    #[link(wasm_import_module = "env")]
    extern "C" { fn out(fd: i32, p: *const u8, n: usize); }

    pub fn print(fd: i32, b: &[u8]) { if !b.is_empty() { unsafe { out(fd, b.as_ptr(), b.len()) } } }
    pub fn open(_: &str, _: i32) -> i32 { -1 }
    pub fn read(_: i32, _: &mut [u8]) -> i32 { -1 }
    pub fn write(_: i32, _: &[u8]) -> i32 { -1 }
    pub fn close(_: i32) {}
    pub fn listen(_: &str, _: u16) -> i32 { -1 }
    pub fn accept(_: i32) -> i32 { -1 }
    pub fn port(_: i32) -> i32 { 0 }
    pub fn connect(_: &str, _: u16) -> i32 { -1 }
}
