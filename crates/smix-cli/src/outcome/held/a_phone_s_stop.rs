//! A physical iPhone's stop goes through its runner, which reads the
//! app's state back. A state read as running is the SDK's failure, and the
//! command's failure built from it prints the five keys.
//!
//! The runner is a stand-in on a local port; the phone is the devicectl
//! backend with a made-up identifier, which is never asked.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{App, Cause, HttpRunnerClient, SimctlDriver};

use crate::outcome::Failure;
use crate::outcome::failure::Printed;
use crate::outcome::held::fails_on_what_it_read;

const PHONE: &str = "00008110-000A1B2C3D4E5F61";
const APP: &str = "com.example.stopped";

/// A runner that answers one request with `body`, and sends back the
/// request line it was asked.
fn runner_answering(body: &'static str) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let (asked, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a request");
        let mut reader = BufReader::new(stream.try_clone().expect("the stream"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("a request line");
        let mut length = 0;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).expect("a header");
            if header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().expect("a length");
            }
        }
        let mut sent = vec![0; length];
        reader.read_exact(&mut sent).expect("the body");
        asked.send(line.trim().to_owned()).expect("the test waits");
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
        .expect("answer");
    });
    (port, lines)
}

#[tokio::test]
async fn a_phone_s_app_read_back_running_fails_the_stop_with_what_it_read() {
    let (port, asked) = runner_answering(
        r#"{"ok":true,"wallMs":40,"terminalState":4,"terminatedCooperatively":false}"#,
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = App::new_with(
        Box::new(SimctlDriver::new(client)),
        Box::new(DevicectlClient::new(PHONE)),
    )
    .with_udid(PHONE)
    .with_bundle_id(APP);
    let failed = app.terminate(APP).await.expect_err("still in front");
    assert_eq!(
        asked.recv().expect("the runner was asked"),
        "POST /session/terminate-app HTTP/1.1"
    );
    assert_eq!(failed.cause, Cause::Device, "{}", failed.message);
    let failure = Failure::from(failed);
    // the verb is this test's: no command of the line stops an app this way
    let printed = serde_json::to_value(Printed {
        verb: Some("stopApp"),
        device: None,
        failure: &failure,
    })
    .expect("a failure serializes");
    fails_on_what_it_read(&printed, "stopApp");
    assert_eq!(printed["read"], "runningForeground", "{printed}");
    assert_eq!(printed["cause"], "device", "{printed}");
    let why = printed["why"].as_str().expect("a reason");
    assert!(why.contains("not notRunning"), "{printed}");
}
