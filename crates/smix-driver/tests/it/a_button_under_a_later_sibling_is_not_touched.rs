//! An Android touch at an element a view of the same window, drawn after
//! it, lies wholly over: the tree says which was drawn later and which one
//! acts on a touch, so the host refuses before any touch is sent, whatever
//! the act. A cover that goes away within the look is waited out.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient};
use smix_error::FailureCode;
use smix_selector::{Modifiers, Selector};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::plain_runner::{Answer, Asked, runner_that};

pub(crate) const TOUCHES: [&str; 3] = [
    "/tap-at-norm-coord",
    "/double-tap-at-norm-coord",
    "/long-press-at-norm-coord",
];

pub(crate) fn node(raw: &str, id: &str, [x, y, w, h]: [i32; 4], children: &[Value]) -> Value {
    json!({
        "rawType": raw, "identifier": id,
        "bounds": {"x": x, "y": y, "w": w, "h": h},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": children,
    })
}

/// What lies over the button, if anything.
#[derive(Clone, Copy, PartialEq)]
enum Over {
    Sheet,
    LayerThatTakesNothing,
    SheetOfAnOlderRunner,
    Nothing,
}

const DISPLAY: [i32; 4] = [0, 0, 1080, 2340];

/// `/tree` of a display whose one window, an app's, holds `children`.
pub(crate) fn app_window(children: &[Value]) -> String {
    let mut window = node("android.widget.FrameLayout", "content", DISPLAY, children);
    window["window"] = json!({
        "package": "jp.example.app", "kind": "application", "focused": true, "layer": 1
    });
    node("android.view.WindowRoot", "", DISPLAY, &[window]).to_string()
}

fn screen(over: Over) -> String {
    let mut button = node(
        "android.widget.Button",
        "btn_go",
        [440, 1100, 200, 140],
        &[],
    );
    let mut sheet = node(
        "android.widget.FrameLayout",
        "sheet",
        [0, 900, 1080, 1440],
        &[],
    );
    if over != Over::SheetOfAnOlderRunner {
        button["drawingOrder"] = json!(1);
        sheet["drawingOrder"] = json!(2);
    }
    if over != Over::LayerThatTakesNothing {
        sheet["takesTouches"] = json!(true);
    }
    let children = match over {
        Over::Nothing => vec![button],
        Over::Sheet | Over::LayerThatTakesNothing | Over::SheetOfAnOlderRunner => {
            vec![button, sheet]
        }
    };
    app_window(&children)
}

/// A touch whose point is inside one element, of this identifier.
fn landed(identifier: &str) -> Answer {
    let touched = json!({
        "ok": true, "complete": true, "reader": "accessibility", "x": 540, "y": 1170,
        "chain": [{"identifier": identifier, "label": "",
                   "frame": {"x": 440, "y": 1100, "w": 200, "h": 140}}],
    });
    Answer::new("200 OK", touched.to_string())
}

/// A runner with no probe whose `/tree` is what `over` says at each look.
fn runner(over: impl Fn(usize) -> Over + Send + Sync + 'static) -> (AndroidDriver, Asked) {
    runner_showing(move |look| screen(over(look)), "btn_go")
}

/// A runner whose `/tree` is what `shows` says at each look, and whose
/// touches reach the element of the identifier `lands_in`.
pub(crate) fn runner_showing(
    shows: impl Fn(usize) -> String + Send + Sync + 'static,
    lands_in: &'static str,
) -> (AndroidDriver, Asked) {
    let (port, asked) = runner_that(move |path, _, earlier| match path {
        "/tree" => Answer::new("200 OK", shows(earlier)),
        "/display" => Answer::new(
            "200 OK",
            r#"{"width":1080,"height":2340,"pixelsPerPoint":2.625}"#,
        ),
        p if TOUCHES.contains(&p) => landed(lands_in),
        _ => Answer::new("404 Not Found", r#"{"ok":false}"#),
    });
    (AndroidDriver::new(HttpRunnerClient::new(port)), asked)
}

fn button() -> Selector {
    Selector::Id {
        id: "btn_go".into(),
        modifiers: Modifiers::default(),
    }
}

pub(crate) fn touches(asked: &Asked) -> usize {
    let asked = asked.lock().expect("log");
    asked
        .iter()
        .filter(|(p, _)| TOUCHES.contains(&p.as_str()))
        .count()
}

fn refused(e: &ExpectationFailure) {
    assert_eq!(e.code, FailureCode::NotVisible, "{}", e.message);
    assert!(
        e.message.contains(r#"id="sheet" (440,1100 200×140)"#)
            && e.message.contains("nothing was touched"),
        "{}",
        e.message
    );
}

#[tokio::test]
async fn no_touch_is_sent_at_a_button_a_later_sibling_lies_over() {
    let now = Duration::ZERO;
    let hold = Duration::from_millis(500);

    let (driver, asked) = runner(|_| Over::Sheet);
    let tapped = driver.tap_for(&button(), None, now).await;
    refused(&tapped.expect_err("a tap on a covered button passed"));
    assert_eq!(touches(&asked), 0, "{:?}", asked.methods());

    let (driver, asked) = runner(|_| Over::Sheet);
    let tapped = driver.double_tap(&button(), None, now).await;
    refused(&tapped.expect_err("a double tap on a covered button passed"));
    assert_eq!(touches(&asked), 0, "{:?}", asked.methods());

    let (driver, asked) = runner(|_| Over::Sheet);
    let pressed = driver.long_press_for(&button(), hold, None, now).await;
    refused(&pressed.expect_err("a long press on a covered button passed"));
    assert_eq!(touches(&asked), 0, "{:?}", asked.methods());
}

#[tokio::test]
async fn a_layer_that_takes_no_touch_and_an_older_runner_s_tree_are_touched_through() {
    for over in [
        Over::LayerThatTakesNothing,
        Over::SheetOfAnOlderRunner,
        Over::Nothing,
    ] {
        let (driver, asked) = runner(move |_| over);
        driver
            .tap_for(&button(), None, Duration::ZERO)
            .await
            .unwrap_or_else(|e| panic!("{}", e.message));
        assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
    }
}

#[tokio::test(start_paused = true)]
async fn a_sheet_that_goes_away_within_the_look_is_waited_out() {
    crate::time_runs_faster::time_runs_faster();
    // over the button at the first three looks, and again at the fifth: once
    // before the aim and once while it settles
    let (driver, asked) = runner(|look| match look {
        0..=2 | 4 => Over::Sheet,
        _ => Over::Nothing,
    });
    driver
        .tap(&button(), None)
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
}

#[tokio::test(start_paused = true)]
async fn a_sheet_that_stays_is_refused_at_the_bound() {
    crate::time_runs_faster::time_runs_faster();
    let (driver, asked) = runner(|_| Over::Sheet);
    refused(&driver.tap(&button(), None).await.expect_err("covered"));
    assert_eq!(touches(&asked), 0, "{:?}", asked.methods());
    let looks = asked.methods().iter().filter(|m| *m == "GET /tree").count();
    assert!(looks > 1, "{looks} look at a sheet that could have left");
}
