//! `App::tap` and `App::tap_then_capture` look for their target for the
//! bound they are given, zero being one look; a tap whose target was never
//! found sent no touch and leaves nothing in the issued-action ledger. The
//! words that say how long it looked are written in one place.

use crate::plain_runner::{Answer, Asked};
use crate::tap_then_capture::{landed_on_submit, node, submit, tree_with_submit};
use smix_screen::Rect;
use smix_sdk::{App, FailureCode, HttpRunnerClient, IssuedKind, SimctlClient, SimctlDriver};
use std::time::Duration;

const TREE: &str = "GET /tree";
const TOUCH: &str = "POST /tap-at-norm-coord";
const SHOT: &str = "GET /screenshot";

fn json(v: &impl serde::Serialize) -> Answer {
    Answer::new("200 OK", serde_json::to_string(v).expect("json"))
}

/// A runner whose screen is empty for two reads and holds the target from
/// the third on, and an app driving it.
fn target_at_third_read() -> (Asked, App) {
    let empty = node(
        "application",
        None,
        Rect {
            x: 0.0,
            y: 0.0,
            w: 390.0,
            h: 844.0,
        },
        vec![],
    );
    let paths = [
        ("/tree", json(&empty)),
        ("/tree", json(&empty)),
        ("/tree", json(&tree_with_submit())),
        ("/tap-at-norm-coord", json(&landed_on_submit())),
        ("/screenshot", Answer::new("200 OK", "png-bytes")),
    ];
    let (port, asked) =
        crate::plain_runner::runner(&paths, Answer::new("200 OK", r#"{"ok":true}"#));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (
        asked,
        App::new(SimctlDriver::new(client), SimctlClient::new()),
    )
}

fn count(asked: &Asked, what: &str) -> usize {
    asked.methods().iter().filter(|m| *m == what).count()
}

fn taps_in_ledger(app: &App) -> usize {
    app.issued_actions()
        .iter()
        .filter(|a| a.kind == IssuedKind::Tap)
        .count()
}

#[tokio::test]
async fn a_tap_told_zero_looks_once_and_a_tap_told_longer_finds_a_late_target() {
    let (asked, app) = target_at_third_read();
    let e = app.tap(&submit(), Duration::ZERO).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{}", e.message);
    assert_eq!(count(&asked, TREE), 1, "{:?}", asked.methods());
    assert_eq!(count(&asked, TOUCH), 0, "{:?}", asked.methods());
    assert_eq!(taps_in_ledger(&app), 0, "{:?}", app.issued_actions());

    let (asked, app) = target_at_third_read();
    app.tap(&submit(), Duration::from_secs(2))
        .await
        .expect("the target comes at the third read");
    assert_eq!(count(&asked, TOUCH), 1, "{:?}", asked.methods());
    assert_eq!(taps_in_ledger(&app), 1, "{:?}", app.issued_actions());
}

#[tokio::test]
async fn a_tap_then_capture_takes_the_bound_it_is_given() {
    let (asked, app) = target_at_third_read();
    let e = app
        .tap_then_capture(&submit(), Duration::ZERO)
        .await
        .unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{}", e.message);
    assert_eq!(count(&asked, TREE), 1, "{:?}", asked.methods());
    assert_eq!(count(&asked, TOUCH), 0, "{:?}", asked.methods());
    assert_eq!(count(&asked, SHOT), 0, "{:?}", asked.methods());

    let (asked, app) = target_at_third_read();
    app.tap_then_capture(&submit(), Duration::from_secs(2))
        .await
        .expect("the target comes at the third read");
    assert_eq!(count(&asked, TOUCH), 1, "{:?}", asked.methods());
    assert_eq!(count(&asked, SHOT), 1, "{:?}", asked.methods());
}

/// Production text of `file`: the trailing test module and `//` comments
/// left out.
fn production(text: &str) -> String {
    let text = text
        .split("#[cfg(test)]\nmod tests {")
        .next()
        .unwrap_or(text);
    text.lines()
        .map(|l| l.split("//").next().unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && path.file_name().is_some_and(|n| n != "tests.rs")
        {
            out.push(path);
        }
    }
}

/// "looked for up to" is said by one function; a second copy of the
/// sentence on any surface drifts from it.
#[test]
fn the_looking_is_said_in_one_place() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for krate in std::fs::read_dir(&crates).expect("the crates directory") {
        let src = krate.expect("an entry").path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    assert!(files.len() > 500, "{} source files read", files.len());
    let saying: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).expect("a readable source");
            let n = production(&text).matches("looked for up to").count();
            std::iter::repeat_n(f.display().to_string(), n)
        })
        .collect();
    assert_eq!(saying.len(), 1, "{saying:?}");
    assert!(saying[0].ends_with("target_looked.rs"), "{saying:?}");
}
