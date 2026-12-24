use super::bound_runner::{TOUCH, TREE, app_on, app_on_with, count, landed_on, node, screen};
use super::plain_runner::{Answer, Asked};
use serde_json::json;
use smix_input::SwipeDirection;
use smix_mcp::bounded::{self, Failed};
use smix_mcp::timeout::{self, Honouring, Look};
use smix_sdk::{App, Selector, id};
use std::future::Future;
use std::time::{Duration, Instant};

const SHOT: &str = "GET /screenshot";
const FILL: &str = "POST /fill";
const DRAG: &str = "POST /drag-at-norm-coord";
const SWIPE: &str = "POST /swipe-once";
const OCR: &str = "POST /find-text-by-ocr";

fn tree(late: bool) -> Answer {
    let mut children = vec![node("button", Some("first"), 20.0, vec![])];
    if late {
        let mut field = node("textField", Some("late"), 100.0, vec![]);
        field.value = Some("old".into());
        children.push(field);
    }
    let root = node("application", None, 0.0, children);
    Answer::new("200 OK", serde_json::to_string(&root).expect("tree json"))
}

pub(super) fn app_seeing(trees: &[bool]) -> (Asked, App) {
    app_on_with(
        trees.iter().copied().map(tree).collect(),
        landed_on("late"),
        [
            ("/screenshot", Answer::new("200 OK", "png-bytes")),
            (
                "/find-text-by-ocr",
                Answer::new("200 OK", r#"{"ok":true,"found":false}"#),
            ),
            (
                "/fill",
                Answer::new("200 OK", r#"{"ok":true,"tree":null,"stages":null}"#),
            ),
        ],
    )
}

fn look(row: &Honouring, timeout_ms: u64, sel: &Selector) -> Look {
    row.bound(Some(timeout_ms), sel).expect("accept bound")
}

async fn late_target<T: std::fmt::Debug>(
    row: &Honouring,
    action_routes: &[&str],
    run: impl for<'a> AsyncFn(&'a App, &'a Selector, Look) -> Result<T, Failed>,
) {
    let sel = id("late");
    let (asked, app) = app_seeing(&[false, false, true]);
    let missed = run(&app, &sel, look(row, 0, &sel))
        .await
        .expect_err("not there on first look");
    assert_eq!(
        missed.data().expect("lookup information")["lookedOnce"],
        true
    );
    assert_eq!(count(&asked, TREE), 1, "{:?}", asked.methods());
    for route in action_routes {
        assert_eq!(count(&asked, route), 0, "{:?}", asked.methods());
    }

    let (asked, app) = app_seeing(&[false, false, true]);
    run(&app, &sel, look(row, 2000, &sel))
        .await
        .expect("third read sees the target");
    assert!(count(&asked, TREE) >= 3, "{:?}", asked.methods());
    for route in action_routes {
        assert_eq!(count(&asked, route), 1, "{:?}", asked.methods());
    }
}

#[tokio::test]
async fn tap_takes_the_lookup_bound() {
    late_target(&timeout::TAP, &[TOUCH], bounded::tap).await;
}

#[tokio::test]
async fn tap_then_screenshot_takes_the_lookup_bound() {
    late_target(
        &timeout::TAP_THEN_SCREENSHOT,
        &[TOUCH, SHOT],
        bounded::tap_then_screenshot,
    )
    .await;
}

#[tokio::test]
async fn long_press_takes_the_lookup_bound() {
    late_target(&timeout::LONG_PRESS, &[TOUCH], async |app, sel, look| {
        bounded::long_press(app, sel, 500, look).await.map(|_| ())
    })
    .await;
}

#[tokio::test]
async fn double_tap_takes_the_lookup_bound() {
    late_target(&timeout::DOUBLE_TAP, &[TOUCH], async |app, sel, look| {
        bounded::double_tap(app, sel, look).await.map(|_| ())
    })
    .await;
}

#[tokio::test]
async fn fill_takes_the_lookup_bound() {
    late_target(&timeout::FILL, &[TOUCH, FILL], async |app, sel, look| {
        bounded::fill(app, sel, "new", &smix_sdk::TypedAsk::default(), look).await
    })
    .await;
}

#[tokio::test]
async fn drag_takes_the_lookup_bound_for_its_later_end() {
    let from = id("first");
    late_target(&timeout::DRAG, &[DRAG], async |app, to, look| {
        bounded::drag(app, &from, to, (500, 800, 300), look).await
    })
    .await;
}

#[tokio::test]
async fn assert_visible_takes_the_lookup_bound() {
    late_target(&timeout::ASSERT_VISIBLE, &[], bounded::assert_visible).await;
}

#[tokio::test]
async fn assert_not_visible_takes_the_lookup_bound_and_stops_at_first_absence() {
    let target = id("late");
    let longer = look(&timeout::ASSERT_NOT_VISIBLE, 2000, &target);
    let began = Instant::now();
    let (asked, app) = app_seeing(&[false]);
    bounded::assert_not_visible(&app, &target, longer)
        .await
        .expect("always absent");
    assert_eq!(count(&asked, TREE), 1);
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "{:?}",
        began.elapsed()
    );

    let (asked, app) = app_seeing(&[true, true, false]);
    bounded::assert_not_visible(&app, &target, longer)
        .await
        .expect("gone on third read");
    assert_eq!(count(&asked, TREE), 3);

    let (asked, app) = app_seeing(&[true, true, false]);
    let once = look(&timeout::ASSERT_NOT_VISIBLE, 0, &target);
    let failed = bounded::assert_not_visible(&app, &target, once)
        .await
        .expect_err("still there");
    assert_eq!(count(&asked, TREE), 1);
    assert_eq!(failed.data().expect("looking")["lookedOnce"], true);

    let chain = Selector::Fallback {
        fallback: vec![id("absent"), target],
    };
    let (asked, app) = app_seeing(&[true, true, true, true, false]);
    let longer = look(&timeout::ASSERT_NOT_VISIBLE, 2000, &chain);
    bounded::assert_not_visible(&app, &chain, longer)
        .await
        .expect("second layer left");
    assert_eq!(count(&asked, TREE), 6);
}

#[tokio::test]
async fn assert_not_visible_reads_ocr_until_the_words_leave() {
    let target: Selector =
        serde_json::from_value(json!({"ocrText":"Leave"})).expect("ocr selector");
    let yes = Answer::new(
        "200 OK",
        r#"{"ok":true,"found":true,"frame":[0.1,0.2,0.4,0.1]}"#,
    );
    let no = Answer::new("200 OK", r#"{"ok":true,"found":false}"#);
    let (asked, app) = app_on_with(
        vec![screen(&[])],
        landed_on("late"),
        [
            ("/find-text-by-ocr", yes.clone()),
            ("/find-text-by-ocr", yes),
            ("/find-text-by-ocr", no),
        ],
    );
    let longer = look(&timeout::ASSERT_NOT_VISIBLE, 2000, &target);
    bounded::assert_not_visible(&app, &target, longer)
        .await
        .expect("words left");
    assert_eq!((count(&asked, OCR), count(&asked, TREE)), (3, 0));
}

async fn within<T>(limit_secs: u64, run: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(limit_secs), run)
        .await
        .expect("completed within the test deadline")
}

#[tokio::test]
async fn scroll_with_zero_bound_looks_once_and_sends_no_swipe() {
    let partially_in_view = node("cell", Some("late"), 824.0, vec![]);
    let root = node("application", None, 0.0, vec![partially_in_view]);
    let partial = Answer::new(
        "200 OK",
        serde_json::to_string(&root).expect("partial tree"),
    );
    let sel = id("late");
    let once = look(&timeout::SCROLL, 0, &sel);
    for (tree, expected) in [
        (screen(&["late"]), None),
        (partial, Some("saw 50% of it")),
        (screen(&[]), Some("did not see it")),
    ] {
        let (asked, app) = app_on(vec![tree], landed_on("late"));
        let scroll = within(5, bounded::scroll(&app, &sel, SwipeDirection::Down, once)).await;
        assert_eq!(
            (count(&asked, TREE), count(&asked, SWIPE)),
            (1, 0),
            "{:?}",
            asked.methods()
        );
        match expected {
            None => scroll.expect("wholly in view"),
            Some(words) => {
                let failure = scroll.expect_err("not wholly in view");
                assert!(
                    failure.said.contains("ELEMENT_NOT_FOUND"),
                    "{}",
                    failure.said
                );
                assert!(
                    failure.said.contains("looked once and did not swipe"),
                    "{}",
                    failure.said
                );
                assert!(failure.said.contains(words), "{}", failure.said);
            }
        }
    }
}

#[tokio::test]
async fn scroll_takes_a_nonzero_bound_for_looking_and_swiping() {
    let sel = id("late");
    let (asked, app) = app_on(vec![screen(&[])], landed_on("late"));
    let bound = look(&timeout::SCROLL, 400, &sel);
    let began = Instant::now();
    let failed = within(5, bounded::scroll(&app, &sel, SwipeDirection::Down, bound))
        .await
        .expect_err("never appeared");
    assert!(began.elapsed() >= bound.bound());
    assert!(count(&asked, SWIPE) >= 1, "{:?}", asked.methods());
    assert!(!failed.said.contains("did not swipe"), "{}", failed.said);
    let unsaid = timeout::SCROLL
        .bound(None, &sel)
        .expect("usual scroll bound");
    assert_eq!(
        bounded::until_of(unsaid).timeout,
        smix_driver::DEFAULT_SCROLL_TIMEOUT
    );
}
