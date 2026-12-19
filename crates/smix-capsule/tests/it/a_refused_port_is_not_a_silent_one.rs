//! `read_health` keeps apart the ways `/health` can fail to say 200.
//!
//! Only a refused connection says nothing listens on the port. A listener
//! that never answers, or answers another status, is still there, and a
//! caller that takes either for "the runner is gone" reports a runner taken
//! down while it is running.

use smix_capsule::{HealthRead, read_health};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

fn listener() -> (TcpListener, u16) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind a free port");
    let port = listener.local_addr().expect("its address").port();
    (listener, port)
}

/// A server that answers its one connection with `status_line`.
fn answering(status_line: &'static str) -> (std::thread::JoinHandle<()>, u16) {
    let (listener, port) = listener();
    let served = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("one connection");
        let mut request = [0u8; 512];
        let _ = stream.read(&mut request).expect("the request");
        stream
            .write_all(format!("{status_line}\r\nContent-Length: 0\r\n\r\n").as_bytes())
            .expect("the answer");
    });
    (served, port)
}

#[test]
fn a_port_nothing_listens_on_is_refused() {
    // a port a listener gave back can be the next test's: the near end of a
    // connection is held by this one, and nothing listens there
    let (_listener, far) = listener();
    let held = TcpStream::connect(("127.0.0.1", far)).expect("connect");
    let port = held.local_addr().expect("its address").port();
    assert_eq!(read_health(port), HealthRead::Refused);
}

#[test]
fn a_200_answers() {
    let (served, port) = answering("HTTP/1.1 200 OK");
    assert_eq!(read_health(port), HealthRead::Answers);
    served.join().expect("the server thread");
}

#[test]
fn another_status_is_neither_answering_nor_gone() {
    let (served, port) = answering("HTTP/1.1 500 Internal Server Error");
    let read = read_health(port);
    served.join().expect("the server thread");
    let HealthRead::Inconclusive(why) = read else {
        panic!("a 500 was read as {read:?}");
    };
    assert!(why.contains("answered 500"), "{why}");
    assert!(why.contains(&port.to_string()), "{why}");
}

#[test]
fn a_listener_that_never_answers_is_neither_answering_nor_gone() {
    // never accepted: the connection completes in the backlog and no byte comes back
    let (listener, port) = listener();
    let read = read_health(port);
    drop(listener);
    let HealthRead::Inconclusive(why) = read else {
        panic!("a listener that said nothing was read as {read:?}");
    };
    assert!(why.contains("produced no status line"), "{why}");
}
