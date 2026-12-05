//! An Android wait gives up early when the app under test has no window
//! on screen: past the few seconds a notification or a returning app
//! needs, nothing is bringing it back, and the answer is
//! `APP_NOT_IN_FOREGROUND` rather than a not-found at the end of the
//! whole timeout.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient};
use smix_error::FailureCode;
use smix_selector::Selector;

const APP: &str = "jp.example.app";

/// The launcher in front and nothing of the app's anywhere.
fn launcher_in_front() -> String {
    let screen = serde_json::json!({"x": 0, "y": 0, "w": 1080, "h": 2340});
    serde_json::json!({
        "rawType": "hierarchy",
        "bounds": screen,
        "enabled": true,
        "selected": false,
        "hasFocus": false,
        "visible": true,
        "children": [{
            "rawType": "android.widget.FrameLayout",
            "bounds": screen,
            "enabled": true,
            "selected": false,
            "hasFocus": false,
            "visible": true,
            "window": {"package": "com.android.launcher", "kind": "application", "focused": true},
            "children": [{
                "rawType": "android.widget.TextView",
                "text": "Phone",
                "bounds": {"x": 100, "y": 2000, "w": 200, "h": 200},
                "enabled": true,
                "selected": false,
                "hasFocus": false,
                "visible": true
            }]
        }]
    })
    .to_string()
}

/// A runner with no probe in any app: `/tree` answers, every probe route
/// is not there.
fn runner_showing_the_launcher() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let log = Arc::clone(&log);
            std::thread::spawn(move || serve(stream, &log));
        }
    });
    (port, asked)
}

fn serve(stream: std::net::TcpStream, log: &Mutex<Vec<String>>) {
    let mut writer = stream.try_clone().expect("clone");
    let mut reader = BufReader::new(stream);
    loop {
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
            return;
        }
        let path = request_line
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .split('?')
            .next()
            .unwrap_or_default()
            .to_string();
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
        log.lock().expect("log").push(path.clone());
        let (status, reply) = if path == "/tree" {
            ("200 OK", launcher_in_front())
        } else {
            ("404 Not Found", r#"{"ok":false}"#.to_string())
        };
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
            reply.len()
        );
        if writer.write_all(response.as_bytes()).is_err() {
            return;
        }
    }
}

#[tokio::test]
async fn a_wait_for_an_app_with_no_window_ends_before_its_timeout() {
    let (port, asked) = runner_showing_the_launcher();
    let driver = AndroidDriver::new(HttpRunnerClient::new(port).with_target_bundle_id(APP));
    let selector = Selector::Id {
        id: "btn_go".into(),
        modifiers: Default::default(),
    };
    let timeout = Duration::from_secs(10);

    let began = Instant::now();
    let e = driver
        .wait_for(&selector, timeout, None)
        .await
        .expect_err("an element on no screen was found");
    let took = began.elapsed();

    assert!(
        asked.lock().expect("log").iter().any(|p| p == "/tree"),
        "the wait never read the screen"
    );
    assert_eq!(
        e.code,
        FailureCode::AppNotInForeground,
        "a wait whose app had no window on screen kept looking until {:?}: {}",
        took,
        e.message
    );
    assert!(
        e.message.contains(APP) && e.message.contains("com.android.launcher"),
        "the failure does not name the app and what is in front: {}",
        e.message
    );
    assert!(
        took < Duration::from_secs(8),
        "gave up after {took:?}, not a few seconds after the app was seen gone"
    );
}
