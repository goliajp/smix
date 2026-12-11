//! A port nobody listens on, kept that way for as long as the value lives.
//!
//! A port taken from the system and given back is free for the next
//! `bind` to port 0, and the fake runners of the tests running beside this
//! one bind exactly that way: a test that was promised a refused
//! connection then finds a runner answering. The port here stays bound to
//! a socket that is connected to a peer of its own, on Linux and on a Mac
//! alike: no listening socket owns the port, so a connection to it is
//! refused, and the bound socket keeps the system from handing the port to
//! anyone else. A socket that is only bound would keep the port too, but a
//! Mac lets a connection to it time out instead of refusing it.

use std::ffi::OsStr;
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

pub(crate) struct NobodyListens {
    _bound: OwnedFd,
    _peer: TcpStream,
    port: u16,
    text: String,
}

/// A loopback port held by a connected socket and listened on by nobody.
pub(crate) fn nobody_listens() -> NobodyListens {
    let peer = TcpListener::bind("127.0.0.1:0").expect("a peer for the holding socket");
    let (bound, port) = bound_to(0);
    let at = peer.local_addr().expect("the peer's address").port();
    let connected = connect(bound.as_raw_fd(), at);
    assert_eq!(connected, 0, "connect: {}", std::io::Error::last_os_error());
    let (accepted, _) = peer.accept().expect("the holding socket's connection");
    NobodyListens {
        _bound: bound,
        _peer: accepted,
        port,
        text: port.to_string(),
    }
}

/// A loopback address with `port`, and its size.
fn loopback(port: u16) -> (libc::sockaddr_in, libc::socklen_t) {
    // SAFETY: `sockaddr_in` is plain data, valid when zeroed
    let mut addr: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    addr.sin_family = libc::AF_INET as libc::sa_family_t;
    addr.sin_addr.s_addr = u32::from(std::net::Ipv4Addr::LOCALHOST).to_be();
    addr.sin_port = port.to_be();
    (
        addr,
        std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
    )
}

fn connect(fd: RawFd, port: u16) -> libc::c_int {
    let (addr, size) = loopback(port);
    // SAFETY: the call reads exactly `size` bytes of `addr`
    unsafe { libc::connect(fd, std::ptr::addr_of!(addr).cast::<libc::sockaddr>(), size) }
}

/// A socket bound to loopback `port` (0 for one the system picks), and the
/// port it got. It is bound with `SO_REUSEPORT`, so a listener of this
/// process can share the port while the holding socket keeps it from
/// everyone else.
fn bound_to(port: u16) -> (OwnedFd, u16) {
    let bound = unshared_socket();
    let fd = bound.as_raw_fd();
    shared(fd);
    let (mut addr, size) = loopback(port);
    let at = std::ptr::addr_of_mut!(addr).cast::<libc::sockaddr>();
    // SAFETY: the calls read or fill exactly `size` bytes of `addr`
    unsafe {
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
    }
    (bound, u16::from_be(addr.sin_port))
}

/// A TCP socket a smix the test starts does not inherit: a listener it
/// inherited would keep taking connections after the test closed its own.
/// Linux sets the flag in the same call, so no fork of another thread sees
/// the socket without it.
#[cfg(target_os = "linux")]
fn unshared_socket() -> OwnedFd {
    // SAFETY: a new socket, owned by the returned value alone
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
        assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
        OwnedFd::from_raw_fd(fd)
    }
}

/// A Mac has no `SOCK_CLOEXEC`, so the flag is set right after the socket
/// is made, as the standard library does there: a process another thread
/// forks in between still inherits the socket.
#[cfg(not(target_os = "linux"))]
fn unshared_socket() -> OwnedFd {
    // SAFETY: a new socket, owned by the returned value alone
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
        let owned = OwnedFd::from_raw_fd(fd);
        assert_eq!(
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC),
            0,
            "FD_CLOEXEC: {}",
            std::io::Error::last_os_error()
        );
        owned
    }
}

/// Lets a second socket of this process bind the port of `fd`.
fn shared(fd: RawFd) {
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

impl NobodyListens {
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// A listener on the port, until it is dropped. Once it is, a
    /// connection to the port is refused again: the holding socket keeps
    /// the port, so no other test's listener can be given it in between.
    pub(crate) fn listener(&self) -> TcpListener {
        let (bound, _) = bound_to(self.port);
        // SAFETY: `bound` is an open socket this call owns
        let listening = unsafe { libc::listen(bound.as_raw_fd(), 16) };
        assert_eq!(listening, 0, "listen: {}", std::io::Error::last_os_error());
        TcpListener::from(bound)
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
/// thousand and a Mac walks its sixteen thousand in turn, so this many
/// draws meet a port that was given back.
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
