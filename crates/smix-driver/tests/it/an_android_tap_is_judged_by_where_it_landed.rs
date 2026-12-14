//! An Android tap tells the runner which element it is aimed at, so the
//! runner can refuse a touch whose target has left the point before the
//! touch went in. Without the target the runner touches whatever is there
//! now, and the tap is a miss reported after the fact.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient};
use smix_error::FailureCode;
use smix_selector::Selector;

type Log = Arc<Mutex<Vec<(String, String)>>>;

fn node(raw: &str, id: Option<&str>, bounds: serde_json::Value) -> serde_json::Value {
    let mut n = serde_json::json!({
        "rawType": raw,
        "bounds": bounds,
        "enabled": true,
        "selected": false,
        "hasFocus": false,
        "visible": true,
    });
    if let Some(id) = id {
        n["identifier"] = id.into();
    }
    n
}

/// One app window holding one button.
fn screen_with_the_button() -> String {
    let screen = serde_json::json!({"x": 0, "y": 0, "w": 1080, "h": 2340});
    let mut window = node("android.widget.FrameLayout", None, screen.clone());
    window["window"] =
        serde_json::json!({"package": "jp.example.app", "kind": "application", "focused": true});
    window["children"] = serde_json::json!([node(
        "android.widget.Button",
        Some("btn_go"),
        serde_json::json!({"x": 440, "y": 1100, "w": 200, "h": 140}),
    )]);
    let mut root = node("hierarchy", None, screen);
    root["children"] = serde_json::json!([window]);
    root.to_string()
}

/// What `/tap-at-norm-coord` answers. The button has left the point by the
/// time the touch would go in: told the target, the runner refuses and
/// touches nothing; told nothing, it touches the overlay now under the point.
fn tap_reply(body: &str) -> (&'static str, String) {
    let req: serde_json::Value = serde_json::from_str(body).expect("tap body is json");
    if req.get("aimedAt").is_some() {
        let refused = serde_json::json!({
            "ok": false,
            "error": "target_gone_before_touch",
            "saw": "id=player_overlay",
        });
        return ("409 Conflict", refused.to_string());
    }
    let touched = serde_json::json!({
        "ok": true,
        "chain": [{
            "identifier": "player_overlay",
            "label": "",
            "frame": {"x": 0, "y": 900, "w": 1080, "h": 600},
        }],
        "complete": true,
        "reader": "accessibility",
        "x": 540,
        "y": 1170,
    });
    ("200 OK", touched.to_string())
}

/// A runner with no probe, whose screen holds the button, and which writes
/// down every request with its body.
fn runner_whose_button_leaves() -> (u16, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let asked: Log = Arc::new(Mutex::new(Vec::new()));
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

fn serve(stream: std::net::TcpStream, log: &Mutex<Vec<(String, String)>>) {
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
        let body = String::from_utf8(body).expect("utf-8 body");
        let (status, reply) = match path.as_str() {
            "/tree" => ("200 OK", screen_with_the_button()),
            "/display" => (
                "200 OK",
                r#"{"width":1080,"height":2340,"pixelsPerPoint":2.625}"#.to_string(),
            ),
            "/tap-at-norm-coord" => tap_reply(&body),
            _ => ("404 Not Found", r#"{"ok":false}"#.to_string()),
        };
        log.lock().expect("log").push((path, body));
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
            reply.len()
        );
        if writer.write_all(response.as_bytes()).is_err() {
            return;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_tap_names_its_target_and_a_target_gone_from_the_point_is_not_touched() {
    crate::time_runs_faster::time_runs_faster();
    let (port, asked) = runner_whose_button_leaves();
    let driver = AndroidDriver::new(HttpRunnerClient::new(port));
    let selector = Selector::Id {
        id: "btn_go".into(),
        modifiers: Default::default(),
    };

    let outcome = driver.tap(&selector, None).await;

    let taps: Vec<serde_json::Value> = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(path, _)| path == "/tap-at-norm-coord")
        .map(|(_, body)| serde_json::from_str(body).expect("tap body is json"))
        .collect();
    assert!(!taps.is_empty(), "the tap never reached the runner");
    for tap in &taps {
        assert_eq!(
            tap["aimedAt"]["identifier"], "btn_go",
            "the runner was not told which element the touch was aimed at: {tap}"
        );
        assert_eq!(
            tap["aimedAt"]["frame"],
            serde_json::json!({"x": 440.0, "y": 1100.0, "w": 200.0, "h": 140.0}),
            "the target's frame is not the one the tree gave: {tap}"
        );
    }
    let e = outcome.expect_err("a touch refused every time was reported as a tap");
    assert_eq!(
        e.code,
        FailureCode::ElementNotFound,
        "a target gone from the point was touched anyway: {}",
        e.message
    );
    assert!(
        e.message.contains("nothing was touched") && e.message.contains("player_overlay"),
        "{}",
        e.message
    );
}
