//! A port that refuses connections and is given to nobody else. One only
//! given back can be the next test's a moment later, whose runner then
//! answers on it.

use std::net::{TcpListener, TcpStream};

/// Holds a port for as long as it lives.
pub(super) struct Held(#[allow(dead_code)] TcpStream, #[allow(dead_code)] TcpStream);

/// Keep `listener`'s port from every other listener, also once `listener` is
/// gone. Called before anybody is told the port.
pub(super) fn keep_its_port(listener: &TcpListener) -> Held {
    let near = TcpStream::connect(listener.local_addr().expect("addr")).expect("connect");
    let (far, _) = listener.accept().expect("the connection");
    Held(near, far)
}

/// A port nobody listens on, for as long as the value beside it lives.
pub(super) fn a_closed_port() -> (u16, Held) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let held = keep_its_port(&listener);
    (listener.local_addr().expect("addr").port(), held)
}
