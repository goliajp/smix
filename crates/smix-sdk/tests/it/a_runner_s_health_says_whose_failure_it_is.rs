//! Connecting to a runner reads `GET /health` once. Whose failure that read
//! is comes from the one translation of a runner error, as for every other
//! read: a port nothing listens on is the machine's, a runner that answered
//! with a status nobody named is smix not understanding its own runner.

use std::io::{Read, Write};
use std::net::TcpListener;

use smix_sdk::{App, Cause};

/// A port that answered `/health` with a bare 500.
fn answers_500() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut chunk = [0u8; 4096];
            let _ = s.read(&mut chunk);
            let _ =
                s.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\n\r\nboom");
        }
    });
    port
}

#[tokio::test]
async fn a_health_answered_500_is_smix_s() {
    let port = answers_500();
    let failed = App::connect_to_runner(port, None)
        .await
        .err()
        .expect("a 500 is not a runner that is up");
    assert_eq!(failed.cause, Cause::Smix, "{}", failed.message);
    let failed = App::connect_to_runner_android(port, None)
        .await
        .err()
        .expect("a 500 is not a runner that is up");
    assert_eq!(failed.cause, Cause::Smix, "{}", failed.message);
}

#[tokio::test]
async fn a_health_nothing_answered_is_the_host_s() {
    // a port given back by the system: nothing listens there any more
    let port = TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("addr")
        .port();
    let failed = App::connect_to_runner(port, None)
        .await
        .err()
        .expect("nothing listens there");
    assert_eq!(failed.cause, Cause::Host, "{}", failed.message);
}
