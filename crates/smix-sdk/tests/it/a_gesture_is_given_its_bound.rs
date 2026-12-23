//! Every SDK act and assertion that looks for something takes how long to
//! look, zero being one look: a target that comes at the third read is
//! missed by a call told zero, which sends nothing, and found by one told
//! longer. A fill whose field was never found leaves no ledger record.

use crate::plain_runner::{Answer, Asked};
use crate::tap_then_capture::node;
use smix_screen::{A11yNode, Rect};
use smix_sdk::{App, FailureCode, HttpRunnerClient, IssuedKind, SimctlClient, SimctlDriver};
use smix_selector::{Modifiers, Selector, True};
use std::time::{Duration, Instant};

const ONCE: Duration = Duration::ZERO;
const LONGER: Duration = Duration::from_secs(2);
const TREE: &str = "/tree";
const TOUCH: &str = "/tap-at-norm-coord";
const DRAG: &str = "/drag-at-norm-coord";
const FILL: &str = "/fill";
const OCR: &str = "/find-text-by-ocr";

fn id(id: &str) -> Selector {
    Selector::Id {
        id: id.into(),
        modifiers: Modifiers::default(),
    }
}

fn ocr(text: &str) -> Selector {
    Selector::OcrText {
        ocr_text: text.into(),
        locales: vec![],
        modifiers: Modifiers::default(),
    }
}

fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

/// A screen holding "first", and "late" below it when `late`: a text field
/// with "old" in it.
fn screen(late: bool) -> A11yNode {
    let rect = |x, y, w, h| Rect { x, y, w, h };
    let mut shown = vec![node(
        "button",
        Some("first"),
        rect(10.0, 20.0, 100.0, 40.0),
        vec![],
    )];
    if late {
        let mut field = node(
            "textField",
            Some("late"),
            rect(10.0, 200.0, 300.0, 44.0),
            vec![],
        );
        field.value = Some("old".into());
        shown.push(field);
    }
    node("application", None, rect(0.0, 0.0, 390.0, 844.0), shown)
}

fn json(v: &impl serde::Serialize) -> Answer {
    Answer::new("200 OK", serde_json::to_string(v).expect("json"))
}

/// An app on a runner whose `/tree` gives `trees` and whose text
/// recognition reads the words from the third answer on.
fn app_seeing(trees: [bool; 3]) -> (Asked, App) {
    let landed = serde_json::json!({"ok": true, "chain": [{
        "identifier": "late", "label": "", "frame": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}
    }]});
    let no_text = serde_json::json!({"ok": true, "found": false});
    let text = serde_json::json!({"ok": true, "found": true, "frame": [0.1, 0.2, 0.4, 0.1]});
    let done = serde_json::json!({"ok": true, "tree": null, "stages": null});
    let mut paths: Vec<(&str, Answer)> = trees
        .iter()
        .map(|late| (TREE, json(&screen(*late))))
        .collect();
    paths.extend([
        (OCR, json(&no_text)),
        (OCR, json(&no_text)),
        (OCR, json(&text)),
        (TOUCH, json(&landed)),
        ("/find", json(&serde_json::json!({"found": true}))),
    ]);
    let (port, asked) = crate::plain_runner::runner(&paths, json(&done));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (
        asked,
        App::new(SimctlDriver::new(client), SimctlClient::new()),
    )
}

/// "late" is there from the third read on.
fn late() -> (Asked, App) {
    app_seeing([false, false, true])
}

fn bodies(asked: &Asked, path: &str) -> Vec<serde_json::Value> {
    let log = asked.lock().expect("log");
    log.iter()
        .filter(|(p, _)| p == path)
        .map(|(_, b)| b.clone())
        .collect()
}

fn count(asked: &Asked, path: &str) -> usize {
    bodies(asked, path).len()
}

fn fills_in_ledger(app: &App) -> usize {
    let issued = app.issued_actions();
    issued.iter().filter(|a| a.kind == IssuedKind::Fill).count()
}

#[tokio::test]
async fn a_tap_on_text_read_by_ocr_reads_the_screen_for_its_bound() {
    let (asked, app) = late();
    let e = app.tap_by_text_ocr("Go", &[], ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert_eq!(e.message, "tap_by_text_ocr: OCR found no match for \"Go\"");
    assert_eq!((count(&asked, OCR), count(&asked, TOUCH)), (1, 0));

    let (asked, app) = late();
    app.tap_by_text_ocr("Go", &[], LONGER).await.expect("read");
    assert_eq!((count(&asked, OCR), count(&asked, TOUCH)), (3, 1));
}

#[tokio::test]
async fn a_long_press_looks_for_its_bound() {
    let held = Duration::from_millis(800);
    let (asked, app) = late();
    let e = app.long_press(&id("late"), held, ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{}", e.message);
    assert_eq!((count(&asked, TREE), count(&asked, TOUCH)), (1, 0));

    let (asked, app) = late();
    app.long_press(&id("late"), held, LONGER)
        .await
        .expect("there from the third read");
    let pressed = bodies(&asked, TOUCH);
    assert_eq!(pressed.len(), 1, "{pressed:?}");
    assert_eq!(pressed[0]["holdMs"], 800, "{pressed:?}");
}

#[tokio::test]
async fn a_fill_looks_for_its_bound_clears_the_field_it_names_and_records_what_it_typed() {
    let (asked, app) = late();
    let e = app.fill(&id("late"), "new", ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{}", e.message);
    assert_eq!((count(&asked, TREE), count(&asked, FILL)), (1, 0));
    assert_eq!(fills_in_ledger(&app), 0, "{:?}", app.issued_actions());

    let (asked, app) = late();
    app.fill(&id("late"), "new", LONGER)
        .await
        .expect("there from the third read");
    let typed = bodies(&asked, FILL);
    assert_eq!(typed.len(), 1, "{typed:?}");
    assert_eq!(typed[0]["clearFirst"], true, "{typed:?}");
    assert_eq!(count(&asked, TOUCH), 1);
    assert_eq!(fills_in_ledger(&app), 1, "{:?}", app.issued_actions());

    let (asked, app) = late();
    app.fill(&focused(), "new", ONCE).await.expect("typed");
    let typed = bodies(&asked, FILL);
    assert_eq!(typed.len(), 1, "{typed:?}");
    assert_eq!(typed[0]["clearFirst"], false, "{typed:?}");
    assert_eq!(count(&asked, TREE), 0);
    assert_eq!(fills_in_ledger(&app), 1, "{:?}", app.issued_actions());
}

#[tokio::test]
async fn a_place_and_a_drags_two_ends_are_looked_for_for_their_bound() {
    let (asked, app) = late();
    let e = app.locate(&id("late"), ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{}", e.message);
    assert_eq!(count(&asked, TREE), 1);
    let (asked, app) = late();
    app.locate(&id("late"), LONGER).await.expect("located");
    assert_eq!(count(&asked, TREE), 3);

    let (from, to) = (id("first"), id("late"));
    let (asked, app) = late();
    let e = app
        .drag_between(&from, &to, 500, 800, 300, ONCE)
        .await
        .unwrap_err();
    assert!(e.message.starts_with("drag to"), "{}", e.message);
    assert_eq!((count(&asked, TREE), count(&asked, DRAG)), (1, 0));
    let (asked, app) = late();
    app.drag_between(&from, &to, 500, 800, 300, LONGER)
        .await
        .expect("both there from the third read");
    assert_eq!((count(&asked, TREE), count(&asked, DRAG)), (3, 1));
}

#[tokio::test]
async fn an_assertion_of_presence_looks_for_its_bound_and_reads_ocr_text_off_the_pixels() {
    let (asked, app) = late();
    let e = app.assert_visible(&id("late"), ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::NotVisible);
    assert!(
        e.message.starts_with("expect.toBeVisible: not visible"),
        "{}",
        e.message
    );
    assert_eq!(count(&asked, TREE), 1);
    let (asked, app) = late();
    app.assert_visible(&id("late"), LONGER)
        .await
        .expect("there from the third read");
    assert_eq!(count(&asked, TREE), 3);

    let (asked, app) = late();
    let e = app.assert_visible(&ocr("Go"), ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::NotVisible, "{}", e.message);
    assert_eq!((count(&asked, OCR), count(&asked, TREE)), (1, 0));
    let (asked, app) = late();
    app.assert_visible(&ocr("Go"), LONGER).await.expect("read");
    assert_eq!((count(&asked, OCR), count(&asked, TREE)), (3, 0));
}

#[tokio::test]
async fn an_assertion_of_absence_passes_at_the_first_look_that_finds_nothing() {
    let began = Instant::now();
    let (asked, app) = app_seeing([false, false, false]);
    app.assert_not_visible(&id("late"), LONGER)
        .await
        .expect("never there");
    assert_eq!(count(&asked, TREE), 1);
    assert!(began.elapsed() < Duration::from_secs(1));

    let (asked, app) = app_seeing([true, true, false]);
    app.assert_not_visible(&id("late"), LONGER)
        .await
        .expect("gone by the third read");
    assert_eq!(count(&asked, TREE), 3);

    let (asked, app) = app_seeing([true, true, true]);
    let e = app.assert_not_visible(&id("late"), ONCE).await.unwrap_err();
    assert_eq!(e.code, FailureCode::AssertionFailed);
    assert_eq!(
        e.message,
        "expect.toNotBeVisible: element is visible — { id=\"late\" } (looked once)"
    );
    assert_eq!(count(&asked, TREE), 1);

    let (_, app) = app_seeing([true, true, true]);
    let bound = Duration::from_millis(400);
    let began = Instant::now();
    let e = app
        .assert_not_visible(&id("late"), bound)
        .await
        .unwrap_err();
    assert!(began.elapsed() >= bound, "{:?}", began.elapsed());
    assert!(
        e.message.ends_with(" (looked for up to 400 ms)"),
        "{}",
        e.message
    );
}
