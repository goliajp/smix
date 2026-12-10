//! `smix runner down` says a port is closed only when a connection to it
//! is refused.
//!
//! It asked whether `/health` answered and said `port N closed` when it
//! did not, so a listener that takes the connection and says nothing was
//! reported closed while it still held the port. The listeners here are
//! the test's own, on ports of their own, and no ledger names a device.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{smix, text};
use super::host_state_is_read_back::a_workspace;
use std::io::{Read, Write};
use std::process::Output;

fn down(tag: &str, port: u16) -> Output {
    let (m, _) = a_workspace(tag);
    let port_text = port.to_string();
    let mut c = smix(
        &m,
        &["runner", "down", "--runner-port", &port_text, "--json"],
    );
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    c.output().expect("smix runs")
}

#[test]
fn a_port_that_takes_the_connection_and_says_nothing_is_not_reported_closed() {
    // nothing is read or written: the connection waits in the backlog
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let out = down("down-silent-port", port);
    drop(listener);
    let said = text(&out);

    assert!(
        !said.contains(&format!("port {port} closed")),
        "a port that was never refused was called closed:\n{said}"
    );
    assert!(
        said.contains(&format!(
            "runner down: port {port} was not refused after teardown: "
        )),
        "the command does not say the port was not refused:\n{said}"
    );
    // the stop was made; whether it emptied the port was not read
    assert_eq!(out.status.code(), Some(0), "{said}");
    let result = object(&out, "smix runner down --json");
    assert_eq!(result["verb"], "runner down", "{result}");
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verified"], false, "{result}");
    assert_eq!(result["after"]["port"], port, "{result}");
    assert!(result["after"]["answers"].is_null(), "{result}");
}

#[test]
fn a_port_that_still_answers_health_fails_the_stop_and_the_result_says_what_was_read() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    // answers every request the way a runner's /health does, until the
    // listener is closed by the end of the test's process
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = [0u8; 512];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
            );
        }
    });
    let out = down("down-answering-port", port);
    let said = text(&out);

    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(&format!("port {port} still answers /health after teardown")),
        "{said}"
    );
    assert!(!said.contains(&format!("port {port} closed")), "{said}");
    let result = object(&out, "smix runner down --json");
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(result["verified"], false, "{result}");
    assert!(
        result["why"]
            .as_str()
            .is_some_and(|why| why.contains("still answers /health after teardown")),
        "{result}"
    );
    assert_eq!(result["after"]["answers"], true, "{result}");
}
