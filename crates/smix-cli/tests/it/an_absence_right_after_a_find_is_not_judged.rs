//! The pair of looks an Android 37 emulator answered on a compose screen:
//! one that found `compose_input` through the app's probe, and the one
//! right after it, whose `/probe/tree` had no app and whose `/tree` held
//! the status bar alone. The element was on screen; an absence check on
//! the second look passed. It is no answer now.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::plain_runner::stand_in::{Connection, serving};
use std::io::{BufRead, BufReader, Write};
use std::process::Output;

fn recorded(look: &str) -> serde_json::Value {
    let all: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/absence-after-found-android-37.json"
    ))
    .expect("the fixture parses");
    all[look].clone()
}

fn answer(connection: &Connection, look: &serde_json::Value) {
    let mut reader = BufReader::new(&**connection);
    let mut line = String::new();
    reader.read_line(&mut line).expect("a request");
    let target = line.split_whitespace().nth(1).unwrap_or_default();
    let path = target.split('?').next().unwrap_or_default().to_owned();
    while line != "\r\n" && !line.is_empty() {
        line.clear();
        reader.read_line(&mut line).expect("a header");
    }
    let (status, header, body) = match path.as_str() {
        "/tree" => (
            200,
            format!(
                "X-Smix-Probe: {}\r\n",
                look["tree"]["xSmixProbe"].as_str().expect("said")
            ),
            look["tree"]["body"].clone(),
        ),
        "/probe/tree" => (
            look["probeTree"]["status"].as_u64().expect("a status"),
            String::new(),
            look["probeTree"]["body"].clone(),
        ),
        "/display" => (
            200,
            String::new(),
            serde_json::json!({ "width": 1080, "height": 2400, "pixelsPerPoint": 2.625 }),
        ),
        _ => (404, String::new(), serde_json::json!({ "ok": false })),
    };
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nConnection: close\r\n\
         {header}Content-Length: {}\r\n\r\n",
        body.len()
    );
    // the last look can be cut off by the command's own bound
    let _ = (&**connection).write_all([head, body].concat().as_bytes());
}

fn run(tag: &str, look: &str, args: &[&str]) -> Output {
    let look = recorded(look);
    let port = serving(move |incoming| incoming.each_at_once(|c| answer(&c, &look)));
    let m = machine(tag);
    let port = port.to_string();
    let mut all = args.to_vec();
    all.extend(["--platform", "android", "--runner-port", &port]);
    let out = smix(&m, &all)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).unwrap();
    out
}

const ABSENT: &[&str] = &[
    "wait-for",
    "id:compose_input",
    "--absent",
    "--timeout-ms",
    "600",
];

#[test]
fn the_look_after_the_find_answers_no_absence() {
    let out = run("after-find-absent", "absent", ABSENT);
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("gone"),
        "{said}"
    );
    assert!(said.contains("SCREEN_NOT_READ"), "{said}");
    assert!(
        said.contains("only com.android.systemui (system)"),
        "{said}"
    );
}

#[test]
fn the_look_that_found_it_reads_the_app() {
    let found = run(
        "after-find-shown",
        "shown",
        &["wait-for", "id:compose_input", "--timeout-ms", "600"],
    );
    assert!(found.status.success(), "{}", text(&found));
    let absent = run("after-find-shown-absent", "shown", ABSENT);
    let said = text(&absent);
    assert!(!absent.status.success(), "{said}");
    assert!(
        !said.contains("SCREEN_NOT_READ"),
        "the probe's tree read the app: {said}"
    );
    let tree = run("after-find-shown-tree", "shown", &["tree"]);
    assert!(tree.status.success(), "{}", text(&tree));
    assert!(
        !text(&tree).contains("no application window"),
        "{}",
        text(&tree)
    );
}
