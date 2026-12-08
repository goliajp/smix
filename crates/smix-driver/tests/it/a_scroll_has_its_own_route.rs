//! One step of a bare scroll goes out on `/scroll-screen` from both
//! drivers, and a runner built before that route is called what it is.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver};
use smix_input::SwipeDirection;

const ROUTE: &str = "/scroll-screen";

type Asked = Arc<Mutex<Vec<(String, serde_json::Value)>>>;

/// A runner that gives every request the one answer, and writes down the
/// path and body of each.
fn runner(status: &'static str, reply: &'static str) -> (u16, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let asked = Asked::default();
    let log = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let log = Arc::clone(&log);
            std::thread::spawn(move || serve(stream, &log, status, reply));
        }
    });
    (port, asked)
}

fn serve(stream: std::net::TcpStream, log: &Asked, status: &str, reply: &str) {
    let mut writer = stream.try_clone().expect("clone");
    let mut reader = BufReader::new(stream);
    loop {
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
            return;
        }
        let path = request_line.split_whitespace().nth(1).unwrap_or_default();
        let mut length = 0usize;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).expect("header");
            if header == "\r\n" || header.is_empty() {
                break;
            }
            if let Some(v) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().expect("length");
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).expect("body");
        let body = serde_json::from_slice(&body).expect("a json body");
        log.lock().expect("log").push((path.to_string(), body));
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
            reply.len()
        );
        if writer.write_all(response.as_bytes()).is_err() {
            return;
        }
    }
}

fn drivers(port: u16) -> [(&'static str, Box<dyn Driver>); 2] {
    let client = || HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    [
        ("ios", Box::new(SimctlDriver::new(client()))),
        ("android", Box::new(AndroidDriver::new(client()))),
    ]
}

#[tokio::test]
async fn both_drivers_send_where_the_scroll_looks_and_the_finger_s_path() {
    let (port, asked) = runner("200 OK", r#"{"ok":true}"#);
    for (platform, driver) in drivers(port) {
        let sent = driver
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await;
        assert!(sent.is_ok(), "{platform}: {sent:?}");
    }
    let asked = asked.lock().expect("log").clone();
    let one = (
        ROUTE.to_string(),
        serde_json::json!({
            "direction": "down", "fromNx": 0.5, "fromNy": 0.7, "toNx": 0.5, "toNy": 0.3
        }),
    );
    assert_eq!(asked, vec![one.clone(), one]);
}

/// The Android runner's own answer to a path it does not serve, read from
/// its source: a 501 whose body names the error `not_implemented`.
#[test]
fn the_android_runner_answers_an_unknown_path_with_a_named_501() {
    let read = |rel: &str| {
        std::fs::read_to_string(format!(
            "{}/../../android-runner/app/src/{rel}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("the Android runner's source")
    };
    let server = read("androidTest/kotlin/dev/smix/runner/SmixHttpServer.kt");
    assert_eq!(
        server
            .matches("else -> serveNotImplemented(uri, session.method.name)")
            .count(),
        1
    );
    assert_eq!(server.matches("Response.Status.NOT_IMPLEMENTED").count(), 1);
    let wire = read("main/kotlin/dev/smix/runner/SessionWire.kt");
    assert_eq!(
        wire.matches(r#".put("error", "not_implemented")"#).count(),
        1
    );
}

/// The Apple runner's HTTP server answers a path with no handler with a
/// bare 404; the Android runner's with the 501 the test above reads.
#[tokio::test]
async fn a_runner_built_before_the_route_is_called_older_than_this_smix() {
    let not_implemented = r#"{"error":"not_implemented","route":"/scroll-screen","method":"POST"}"#;
    let mut checked = 0;
    for (platform, status, reply) in [
        ("ios", "404 Not Found", ""),
        ("android", "501 Not Implemented", not_implemented),
    ] {
        let (port, _asked) = runner(status, reply);
        let [ios, android] = drivers(port);
        let (_, driver) = if platform == "ios" { ios } else { android };
        let said = driver
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await
            .expect_err("the runner has no such route")
            .to_prompt();
        for part in [
            "`/scroll-screen`",
            "older than this smix",
            "`smix runner down --device <device>`",
            "`smix runner up --device <device>`",
        ] {
            assert!(said.contains(part), "{platform} wants {part:?}: {said}");
        }
        checked += 1;
    }
    assert_eq!(checked, 2);
}
