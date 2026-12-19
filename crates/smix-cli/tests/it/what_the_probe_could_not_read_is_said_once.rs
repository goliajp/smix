//! On Android 13 the probe cannot read the elements a View draws itself, and
//! says so when it is asked whether it is there. A command whose target is
//! one of them would only report it missing: what the probe said is on
//! stderr, once however often the screen was looked at.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::plain_runner::stand_in::{Connection, serving};
use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const UNREAD: &str = "virtual accessibility nodes are not read on API 33; it takes API 34";

/// How the runner answers for the app's probe.
struct Said {
    /// The `X-Smix-Probe` header; `None` for a runner that sends none and is
    /// asked `/probe` instead.
    header: Option<String>,
    probe: serde_json::Value,
}

fn answer(connection: &Connection, said: &Said, looks: &AtomicUsize) {
    let mut reader = BufReader::new(&**connection);
    let mut line = String::new();
    reader.read_line(&mut line).expect("a request");
    let target = line.split_whitespace().nth(1).unwrap_or_default();
    let path = target.split('?').next().unwrap_or_default().to_owned();
    while line != "\r\n" && !line.is_empty() {
        line.clear();
        reader.read_line(&mut line).expect("a header");
    }
    let whole = serde_json::json!({ "x": 0, "y": 0, "w": 1080, "h": 2340 });
    let (status, body) = match path.as_str() {
        "/display" => (
            "200 OK",
            serde_json::json!({ "width": 1080, "height": 2340, "pixelsPerPoint": 2.625 }),
        ),
        "/probe" => ("200 OK", said.probe.clone()),
        "/probe/tree" => (
            "200 OK",
            serde_json::json!({
                "screen": [1080, 2340],
                "roots": [{ "id": 1, "testTag": "chart", "bounds": [0, 0, 1080, 900], "children": [] }],
            }),
        ),
        "/tree" => {
            looks.fetch_add(1, Ordering::SeqCst);
            (
                "200 OK",
                serde_json::json!({
                    "rawType": "android.view.WindowRoot", "bounds": whole, "enabled": true,
                    "selected": false, "hasFocus": false, "visible": true, "children": [],
                }),
            )
        }
        _ => ("404 Not Found", serde_json::json!({ "ok": false })),
    };
    let header = said
        .header
        .as_ref()
        .filter(|_| path == "/tree")
        .map(|h| format!("X-Smix-Probe: {h}\r\n"))
        .unwrap_or_default();
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\n\
         {header}Content-Length: {}\r\n\r\n",
        body.len()
    );
    // the last look can be cut off by the command's own bound
    let _ = (&**connection).write_all([head, body].concat().as_bytes());
}

/// What a wait for a bar that is never there printed, and how often it
/// looked at the screen.
fn waited(tag: &str, said: Said) -> (String, usize) {
    let m = machine(tag);
    let looks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&looks);
    let port = serving(move |incoming| incoming.each_at_once(|c| answer(&c, &said, &counted)));
    let port = port.to_string();
    let out = smix(
        &m,
        &[
            "wait-for",
            "id:bar-1",
            "--timeout-ms",
            "1500",
            "--platform",
            "android",
            "--runner-port",
            &port,
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .output()
    .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    std::fs::remove_dir_all(&m).unwrap();
    (
        String::from_utf8_lossy(&out.stderr).into_owned(),
        looks.load(Ordering::SeqCst),
    )
}

fn probe(library: &str, unread: Option<&str>) -> serde_json::Value {
    let mut said = serde_json::json!({
        "present": true, "app": "jp.example.app", "version": "1", "roots": 1,
        "quietMs": 40, "library": library,
    });
    if let Some(words) = unread {
        said["unread"] = words.into();
    }
    said
}

/// The two ways a runner says it: in the tree's header, and, from a runner
/// that sends none, in the answer to `/probe`.
fn both_ways(tag: &str, library: &str, unread: Option<&str>) -> Vec<String> {
    let words: Vec<&str> = ["present", "jp.example.app", library]
        .into_iter()
        .chain(unread)
        .collect();
    [Some(words.join(" ")), None]
        .into_iter()
        .map(|header| {
            let tag = format!("{tag}-{}", header.is_some());
            let probe = probe(library, unread);
            let (stderr, looks) = waited(&tag, Said { header, probe });
            assert!(looks >= 2, "the screen was looked at {looks} time(s)");
            stderr
        })
        .collect()
}

#[test]
fn what_the_probe_could_not_read_is_said_once_a_run_with_what_to_do() {
    for stderr in both_ways("unread", "99.0.0", Some(UNREAD)) {
        assert_eq!(stderr.matches(UNREAD).count(), 1, "{stderr}");
        assert!(stderr.contains("`smix tree --reader a11y`"), "{stderr}");
        assert!(!stderr.contains("the probe has changed since"), "{stderr}");
    }
}

#[test]
fn an_older_probe_that_could_not_read_them_is_both() {
    for stderr in both_ways("both", "22.0.0", Some(UNREAD)) {
        assert_eq!(stderr.matches(UNREAD).count(), 1, "{stderr}");
        assert_eq!(
            stderr.matches("the probe has changed since").count(),
            1,
            "{stderr}"
        );
    }
}

#[test]
fn a_probe_that_read_everything_or_is_too_old_to_say_has_no_note() {
    for stderr in both_ways("none", "99.0.0", None) {
        assert!(!stderr.contains("smix-probe"), "{stderr}");
    }
}
