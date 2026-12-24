use super::*;
use std::io::{Read, Write};

fn always() -> Arc<MayReach> {
    Arc::new(|| Ok(()))
}

/// A local TCP server standing in for the device.
struct EchoDevice {
    port: u16,
    opens: Arc<Mutex<usize>>,
}

impl EchoDevice {
    fn start(prefix: &'static str) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind echo");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(mut s) = s else { continue };
                std::thread::spawn(move || {
                    let mut buf = [0u8; 1024];
                    while let Ok(n) = s.read(&mut buf) {
                        if n == 0 {
                            return;
                        }
                        let mut out = prefix.as_bytes().to_vec();
                        out.extend_from_slice(&buf[..n]);
                        if s.write_all(&out).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Self {
            port,
            opens: Arc::new(Mutex::new(0)),
        }
    }

    fn connector(&self) -> Arc<dyn Connector> {
        Arc::new(EchoConnector {
            port: self.port,
            opens: Arc::clone(&self.opens),
        })
    }
}

struct EchoConnector {
    port: u16,
    opens: Arc<Mutex<usize>>,
}

impl Connector for EchoConnector {
    fn open(&self) -> Result<Box<dyn ReadWrite>, UsbmuxError> {
        *self.opens.lock().unwrap() += 1;
        Ok(Box::new(
            TcpStream::connect(("127.0.0.1", self.port)).map_err(UsbmuxError::Io)?,
        ))
    }
}

/// A connector that always refuses, like a device with nothing on
/// that port.
struct RefusingConnector;

impl Connector for RefusingConnector {
    fn open(&self) -> Result<Box<dyn ReadWrite>, UsbmuxError> {
        Err(UsbmuxError::Refused {
            number: 3,
            detail: "nothing is listening".into(),
        })
    }
}

fn round_trip(port: u16, msg: &[u8]) -> Vec<u8> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect forwarder");
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    s.write_all(msg).unwrap();
    s.shutdown(std::net::Shutdown::Write).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    out
}

#[test]
fn the_reported_port_is_the_one_actually_bound() {
    // Asking for 0 means the kernel chooses; a caller that assumed
    // it got 0 would dial the wrong number.
    let dev = EchoDevice::start("");
    let f = forward_with(dev.connector(), 0, always()).expect("forward");
    assert_ne!(f.local_port(), 0);
}

#[test]
fn bytes_travel_both_ways() {
    let dev = EchoDevice::start("echo:");
    let f = forward_with(dev.connector(), 0, always()).expect("forward");
    let out = round_trip(f.local_port(), b"hello");
    assert_eq!(out, b"echo:hello");
}

#[test]
fn two_connections_do_not_share_a_tunnel() {
    // usbmux's Connect socket is a pipe to one port; sharing it would
    // interleave two conversations into nonsense. Each connection
    // must open its own.
    let dev = EchoDevice::start("x:");
    let opens = Arc::clone(&dev.opens);
    let f = forward_with(dev.connector(), 0, always()).expect("forward");
    let a = round_trip(f.local_port(), b"one");
    let b = round_trip(f.local_port(), b"two");
    assert_eq!(a, b"x:one");
    assert_eq!(b, b"x:two");
    assert_eq!(*opens.lock().unwrap(), 2, "one tunnel per connection");
}

#[test]
fn a_refusing_device_closes_the_local_connection_rather_than_hanging() {
    // A socket left open with nothing behind it reads as a timeout,
    // and a timeout calls for a different response than a refusal.
    let f = forward_with(Arc::new(RefusingConnector), 0, always()).expect("forward");
    let mut s = TcpStream::connect(("127.0.0.1", f.local_port())).expect("connect");
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let _ = s.write_all(b"anything");
    let mut buf = Vec::new();
    let n = s.read_to_end(&mut buf).unwrap_or(0);
    assert_eq!(n, 0, "expected an immediate EOF, got {buf:?}");
}

/// A device-side server shaped like the runner's: it keeps every
/// connection open for the next request until it reads end of stream,
/// and counts the connections it still holds a descriptor for.
struct KeepAliveDevice {
    port: u16,
    accepted: Arc<Mutex<usize>>,
    held: Arc<Mutex<usize>>,
}

impl KeepAliveDevice {
    fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind device");
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(Mutex::new(0));
        let held = Arc::new(Mutex::new(0));
        let (a, h) = (Arc::clone(&accepted), Arc::clone(&held));
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(s) = s else { continue };
                *a.lock().unwrap() += 1;
                *h.lock().unwrap() += 1;
                let h = Arc::clone(&h);
                std::thread::spawn(move || {
                    serve_until_end_of_stream(s);
                    *h.lock().unwrap() -= 1;
                });
            }
        });
        Self {
            port,
            accepted,
            held,
        }
    }
}

fn serve_until_end_of_stream(mut s: TcpStream) {
    let mut buf = [0u8; 1024];
    while let Ok(n) = s.read(&mut buf) {
        if n == 0 {
            return;
        }
        let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
        if s.write_all(reply).is_err() {
            return;
        }
    }
}

/// One request on a fresh connection, answer read, connection closed:
/// what the runner client does for every request.
fn one_request(port: u16) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect forwarder");
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    s.write_all(b"GET /health HTTP/1.1\r\nHost: runner\r\n\r\n")
        .unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 256];
    while !got.ends_with(b"ok") {
        let n = s.read(&mut buf).expect("read answer");
        assert_ne!(n, 0, "the device closed before answering");
        got.extend_from_slice(&buf[..n]);
    }
}

#[test]
fn a_connection_the_host_closes_is_closed_on_the_device_too() {
    // A server that keeps connections alive holds one descriptor per
    // connection until it reads end of stream. When the host's close
    // stopped at the forwarder, the phone's runner kept every
    // connection it was ever sent and died on "Too many open files".
    const REQUESTS: usize = 40;
    let dev = KeepAliveDevice::start();
    let connector: Arc<dyn Connector> = Arc::new(EchoConnector {
        port: dev.port,
        opens: Arc::new(Mutex::new(0)),
    });
    let f = forward_with(connector, 0, always()).expect("forward");
    for _ in 0..REQUESTS {
        one_request(f.local_port());
    }
    let began = std::time::Instant::now();
    while *dev.held.lock().unwrap() != 0 && began.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        *dev.accepted.lock().unwrap(),
        REQUESTS,
        "connections the device accepted"
    );
    assert_eq!(
        *dev.held.lock().unwrap(),
        0,
        "connections the device still holds open after the host closed all {REQUESTS}"
    );
}

#[test]
fn stopping_closes_the_door() {
    let dev = EchoDevice::start("");
    let f = forward_with(dev.connector(), 0, always()).expect("forward");
    let port = f.local_port();
    assert_eq!(round_trip(port, b"before"), b"before");
    f.stop();
    std::thread::sleep(std::time::Duration::from_millis(100));
    // Either the connect fails or it yields nothing; both mean the
    // forwarder is no longer serving.
    let served = TcpStream::connect(("127.0.0.1", port))
        .ok()
        .and_then(|mut s| {
            s.set_read_timeout(Some(std::time::Duration::from_millis(500)))
                .ok()?;
            s.write_all(b"after").ok()?;
            let mut buf = Vec::new();
            let n = s.read_to_end(&mut buf).ok()?;
            (n > 0).then_some(buf)
        });
    assert!(served.is_none(), "forwarder still served after stop");
}

/// Allowed until it is taken back, and how often it was asked.
fn until_taken_back() -> (Arc<MayReach>, Arc<AtomicBool>) {
    let taken = Arc::new(AtomicBool::new(false));
    let asked = Arc::clone(&taken);
    let may = move || {
        if asked.load(Ordering::SeqCst) {
            Err("it was taken back".to_string())
        } else {
            Ok(())
        }
    };
    (Arc::new(may), taken)
}

fn refuses(port: u16) -> bool {
    // the accept loop drops the listener on its own thread
    (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        TcpStream::connect(("127.0.0.1", port)).is_err()
    })
}

#[test]
fn a_connection_after_it_was_taken_back_never_reaches_the_device() {
    let dev = EchoDevice::start("x:");
    let opens = Arc::clone(&dev.opens);
    let (may, taken) = until_taken_back();
    let f = forward_with(dev.connector(), 0, may).expect("forward");
    let port = f.local_port();
    assert_eq!(round_trip(port, b"one"), b"x:one");
    taken.store(true, Ordering::SeqCst);
    assert_eq!(round_trip(port, b"two"), b"");
    // no connection is open: the refusal of the one just made ends it
    assert_eq!(
        f.until_refused(Duration::from_secs(3600)),
        "it was taken back"
    );
    assert_eq!(*opens.lock().unwrap(), 1);
    assert!(refuses(port), "the port is still open");
}

#[test]
fn a_connection_open_when_it_is_taken_back_is_cut_on_both_sides() {
    let dev = KeepAliveDevice::start();
    let (may, taken) = until_taken_back();
    let connector: Arc<dyn Connector> = Arc::new(EchoConnector {
        port: dev.port,
        opens: Arc::new(Mutex::new(0)),
    });
    let f = forward_with(connector, 0, may).expect("forward");
    let mut s = TcpStream::connect(("127.0.0.1", f.local_port())).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(b"GET /health HTTP/1.1\r\n\r\n").unwrap();
    let mut buf = [0u8; 256];
    assert_ne!(s.read(&mut buf).expect("an answer"), 0);
    taken.store(true, Ordering::SeqCst);
    assert_eq!(
        f.until_refused(Duration::from_millis(20)),
        "it was taken back"
    );
    // end of stream, or a reset where bytes were still unread
    let mut rest = Vec::new();
    let read = s.read_to_end(&mut rest);
    assert!(
        !matches!(&read, Err(e) if e.kind() == io::ErrorKind::WouldBlock),
        "the connection is still open: {read:?}"
    );
    let gone = (0..500).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        *dev.held.lock().unwrap() == 0
    });
    assert!(gone, "the device still holds the connection");
}
