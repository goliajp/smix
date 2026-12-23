//! `find`, `find_one`, `find_all` and `find_norm_coord` say "not there"
//! only about a screen that held the app. Right after a launch an Android
//! tree can hold the status bar alone; a selector misses on it whether or
//! not the element is on screen. Such a screen is looked at again for up
//! to 3 s and then answered with `SCREEN_NOT_READ`; a read screen costs
//! one `/tree`, as before.

use crate::plain_runner::{Answer, Asked, runner};
use smix_sdk::{App, ExpectationFailure, FailureCode, HttpRunnerClient, Selector};
use std::time::{Duration, Instant};

const STATUS_BAR_ONLY: &str = r#"{"rawType":"android.view.WindowRoot","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout","bounds":{"x":0,"y":0,"w":1080,"h":132},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"window":{"kind":"system","package":"com.android.systemui"},"children":[]}]}"#;

/// The app's window over the status bar, with the input or without it.
fn the_app(with_input: bool) -> String {
    let input = serde_json::json!({
        "rawType": "android.widget.EditText", "identifier": "compose_input",
        "bounds": {"x": 0, "y": 300, "w": 1080, "h": 120},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    });
    let window = serde_json::json!({
        "rawType": "android.widget.FrameLayout",
        "bounds": {"x": 0, "y": 0, "w": 1080, "h": 2400},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "window": {"kind": "application", "package": "dev.smix.fixture", "focused": true},
        "children": if with_input { vec![input] } else { vec![] },
    });
    let mut root: serde_json::Value = serde_json::from_str(STATUS_BAR_ONLY).expect("a tree");
    root["children"]
        .as_array_mut()
        .expect("children")
        .push(window);
    root.to_string()
}

fn input() -> Selector {
    smix_sdk::id("compose_input")
}

/// An app on an Android runner whose `/tree` answers `trees` in order, the
/// last one from then on.
fn app_over(trees: &[String]) -> (App, Asked) {
    let listed: Vec<(&str, Answer)> = trees
        .iter()
        .map(|t| ("/tree", Answer::new("200 OK", t.clone())))
        .collect();
    let (port, asked) = runner(&listed, Answer::new("404 Not Found", ""));
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let app = App::new_with(
        Box::new(smix_driver::AndroidDriver::new(client)),
        Box::new(smix_sdk::AndroidDeviceControl::new()),
    );
    (app, asked)
}

fn trees_read(asked: &Asked) -> usize {
    asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == "/tree")
        .count()
}

/// The code `answered` failed with, after more than one look.
fn not_read<T: std::fmt::Debug>(
    verb: &str,
    answered: Result<T, ExpectationFailure>,
    asked: &Asked,
) {
    let e = answered.expect_err(verb);
    assert_eq!(e.code, FailureCode::ScreenNotRead, "{verb}: {}", e.message);
    assert!(
        e.message.contains("no application window"),
        "{verb}: {}",
        e.message
    );
    let looks = trees_read(asked);
    assert!(looks >= 2, "{verb} looked {looks} times");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_find_on_a_screen_never_read_is_no_answer() {
    let only = [STATUS_BAR_ONLY.to_string()];
    let (find, find_asked) = app_over(&only);
    let (one, one_asked) = app_over(&only);
    let (all, all_asked) = app_over(&only);
    let (coord, coord_asked) = app_over(&only);
    let (enabled, enabled_asked) = app_over(&only);
    let sel = input();
    let began = Instant::now();
    let (f, o, a, c, e) = tokio::join!(
        find.find(&sel),
        one.find_one(&sel),
        all.find_all(&sel),
        coord.find_norm_coord(&sel),
        enabled.assert_enabled(&sel),
    );
    assert!(
        began.elapsed() >= Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
    not_read("find", f, &find_asked);
    not_read("find_one", o, &one_asked);
    not_read("find_all", a, &all_asked);
    not_read("find_norm_coord", c, &coord_asked);
    not_read("assert_enabled", e, &enabled_asked);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_screen_is_one_look() {
    let sel = input();
    let with = [the_app(true)];
    let (app, asked) = app_over(&with);
    assert!(app.find(&sel).await.expect("find"));
    assert_eq!(trees_read(&asked), 1);
    let (app, asked) = app_over(&with);
    assert!(app.find_one(&sel).await.expect("find_one").is_some());
    assert_eq!(trees_read(&asked), 1);
    let (app, asked) = app_over(&with);
    assert_eq!(app.find_all(&sel).await.expect("find_all").len(), 1);
    assert_eq!(trees_read(&asked), 1);
    let (app, asked) = app_over(&with);
    let (nx, ny) = app
        .find_norm_coord(&sel)
        .await
        .expect("find_norm_coord")
        .expect("a place");
    assert!(
        (nx - 0.5).abs() < 1e-9 && (ny - 0.15).abs() < 1e-9,
        "{nx},{ny}"
    );
    assert_eq!(trees_read(&asked), 1);

    // the app read without the input is a no, at once
    let without = [the_app(false)];
    let (app, asked) = app_over(&without);
    assert!(!app.find(&sel).await.expect("find"));
    assert!(app.find_one(&sel).await.expect("find_one").is_none());
    assert!(app.find_all(&sel).await.expect("find_all").is_empty());
    assert_eq!(
        app.find_norm_coord(&sel).await.expect("find_norm_coord"),
        None
    );
    assert_eq!(trees_read(&asked), 4, "one tree for each");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answer_is_the_first_read_screen_s() {
    let sel = input();
    let trees = [STATUS_BAR_ONLY.to_string(), the_app(true)];
    let (app, asked) = app_over(&trees);
    assert!(app.find(&sel).await.expect("find"));
    assert_eq!(trees_read(&asked), 2);
    let (app, asked) = app_over(&trees);
    assert_eq!(app.find_all(&sel).await.expect("find_all").len(), 1);
    assert_eq!(trees_read(&asked), 2);
    let (app, asked) = app_over(&trees);
    assert!(
        app.find_norm_coord(&sel)
            .await
            .expect("find_norm_coord")
            .is_some()
    );
    assert_eq!(trees_read(&asked), 2);
    let (app, asked) = app_over(&[STATUS_BAR_ONLY.to_string(), the_app(false)]);
    assert!(app.find_one(&sel).await.expect("find_one").is_none());
    assert_eq!(trees_read(&asked), 2);
}
