//! A port nobody listens on, kept that way for as long as the value lives.
//!
//! A port taken from the system and given back is free for the next
//! `bind` to port 0, and the fake runners of the tests running beside this
//! one bind exactly that way: a test that was promised a refused
//! connection then finds a runner answering. The port here stays bound to
//! a socket that never listens, so a connection to it is refused and the
//! system hands it to nobody else.

use std::ffi::OsStr;
use std::os::fd::{FromRawFd, OwnedFd};

pub(crate) struct NobodyListens {
    _bound: Option<OwnedFd>,
    port: u16,
    text: String,
}

/// A loopback port bound and not listened on.
pub(crate) fn nobody_listens() -> NobodyListens {
    let (bound, port) = bound_to(0);
    NobodyListens {
        _bound: held(bound),
        port,
        text: port.to_string(),
    }
}

/// A socket bound to loopback `port` (0 for one the system picks), and the
/// port it got. On Linux it is bound with `SO_REUSEPORT`, so a listener of
/// this process can share the port while the socket keeps it from everyone
/// else.
fn bound_to(port: u16) -> (OwnedFd, u16) {
    let size = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
    // SAFETY: `sockaddr_in` is plain data, valid when zeroed, and the calls
    // read or fill exactly `size` bytes of it
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
        let bound = OwnedFd::from_raw_fd(fd);
        // a smix the test starts would otherwise inherit the socket, and a
        // listener it inherited keeps taking connections after the test
        // closed its own
        assert_eq!(
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC),
            0,
            "FD_CLOEXEC: {}",
            std::io::Error::last_os_error()
        );
        shared(fd);
        let mut addr: libc::sockaddr_in = std::mem::zeroed();
        addr.sin_family = libc::AF_INET as libc::sa_family_t;
        addr.sin_addr.s_addr = u32::from(std::net::Ipv4Addr::LOCALHOST).to_be();
        addr.sin_port = port.to_be();
        let at = std::ptr::addr_of_mut!(addr).cast::<libc::sockaddr>();
        assert_eq!(
            libc::bind(fd, at, size),
            0,
            "bind: {}",
            std::io::Error::last_os_error()
        );
        let mut len = size;
        assert_eq!(
            libc::getsockname(fd, at, &mut len),
            0,
            "getsockname: {}",
            std::io::Error::last_os_error()
        );
        (bound, u16::from_be(addr.sin_port))
    }
}

/// Lets a second socket of this process bind the port of `fd`.
#[cfg(target_os = "linux")]
fn shared(fd: std::os::fd::RawFd) {
    let on: libc::c_int = 1;
    // SAFETY: the option is one `c_int`, read for exactly its size
    let set = unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEPORT,
            std::ptr::addr_of!(on).cast::<libc::c_void>(),
            std::mem::size_of::<libc::c_int>() as libc::socklen_t,
        )
    };
    assert_eq!(set, 0, "SO_REUSEPORT: {}", std::io::Error::last_os_error());
}

/// A Mac gives the port back (below), so a listener binds it alone.
#[cfg(not(target_os = "linux"))]
fn shared(_fd: std::os::fd::RawFd) {}

/// Linux refuses a connection to a socket that is bound and does not
/// listen, so the port is kept.
#[cfg(target_os = "linux")]
fn held(bound: OwnedFd) -> Option<OwnedFd> {
    Some(bound)
}

/// A Mac lets such a connection time out, so there the port is given
/// back, as it was everywhere before: the red this guards against was
/// read on Linux, and how soon a Mac gives a port again is not measured.
#[cfg(not(target_os = "linux"))]
fn held(bound: OwnedFd) -> Option<OwnedFd> {
    drop(bound);
    None
}

impl NobodyListens {
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// A listener on the port, until it is dropped. Once it is, a
    /// connection to the port is refused again: the port stays held, so no
    /// other test's listener can be given it in between.
    pub(crate) fn listener(&self) -> std::net::TcpListener {
        let (bound, _) = bound_to(self.port);
        // SAFETY: `bound` is an open socket this call owns
        let listening = unsafe { libc::listen(std::os::fd::AsRawFd::as_raw_fd(&bound), 16) };
        assert_eq!(listening, 0, "listen: {}", std::io::Error::last_os_error());
        std::net::TcpListener::from(bound)
    }
}

impl std::ops::Deref for NobodyListens {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl AsRef<OsStr> for NobodyListens {
    fn as_ref(&self) -> &OsStr {
        self.text.as_ref()
    }
}

impl PartialEq for NobodyListens {
    fn eq(&self, other: &Self) -> bool {
        self.port == other.port
    }
}

impl std::fmt::Debug for NobodyListens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl serde::Serialize for NobodyListens {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_u16(self.port)
    }
}

impl std::fmt::Display for NobodyListens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

#[test]
fn a_connection_to_the_port_is_refused() {
    let nobody = nobody_listens();
    let refused =
        std::net::TcpStream::connect(("127.0.0.1", nobody.port())).expect_err("nobody listens");
    assert_eq!(
        refused.kind(),
        std::io::ErrorKind::ConnectionRefused,
        "{refused}"
    );
}

/// Linux draws the port of a `bind` to port 0 at random from a few
/// thousand, so this many draws meet a port that was given back.
#[cfg(target_os = "linux")]
#[test]
fn no_listener_bound_to_port_zero_is_given_the_port() {
    const BINDS: usize = 100_000;
    let nobody = nobody_listens();
    let mut bound = 0;
    for _ in 0..BINDS {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let given = listener.local_addr().expect("addr").port();
        assert_ne!(
            given,
            nobody.port(),
            "bind number {bound} was given the port held"
        );
        bound += 1;
    }
    assert_eq!(bound, BINDS);
}
