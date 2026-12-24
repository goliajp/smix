//! `optional: true` on a tap, a double tap or a long press skips the step
//! when the screen was read and no touch was sent, saying what kept it off
//! in the report and in the JSON; anything else fails it.

use std::time::Duration;

use crate::silent_app::SilentMockApp;
use serde_json::{Value, json};
use smix_adapter_maestro::{Adapter, RunError, RunStepReport, parse_flow_yaml};
use smix_driver::absence::{Look, not_read_failure};
use smix_sdk::{A11yNode, ExpectationFailure, FailureCode, FailureInit, Untouched, WhyUntouched};

/// What a flow of one step came to, and that step in the JSON.
struct Ran {
    steps: Vec<RunStepReport>,
    wire: Value,
}

async fn run(app: &SilentMockApp, step: &str) -> Result<Ran, RunError> {
    let flow = parse_flow_yaml(&format!("appId: com.t.p\n---\n- {step}\n")).expect("it parses");
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut adapter = Adapter::new(app, base);
    let report = adapter.run(&flow).await?;
    Ok(Ran {
        steps: report.steps,
        wire: adapter.step_timings()[0].to_json(),
    })
}

fn failure(code: FailureCode) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(code),
        message: format!("the stand-in's {}", code.as_str()),
        ..FailureInit::caused_by(code.usual_cause())
    })
}

fn refusing(failure: ExpectationFailure) -> SilentMockApp {
    SilentMockApp {
        refuses: Some(failure),
        ..SilentMockApp::default()
    }
}

/// Every way a flow writes an optional touch on an element the tree holds.
const TOUCHES: [&str; 9] = [
    "tapOn: { id: go, timeout: 0, optional: true }",
    "tapOn: { text: Go, timeout: 0, optional: true }",
    "tapOn: { id: v2-tab-home, timeout: 0, optional: true }",
    "tapOn: { id: v2-modal-sheet-a-dismiss-btn, timeout: 0, optional: true }",
    "tapOn: { id: go, dispatch: xcui, timeout: 0, optional: true }",
    "tapOn: { id: go, dispatch: daemonProxy, timeout: 0, optional: true }",
    "doubleTapOn: { id: go, timeout: 0, optional: true }",
    "longPressOn: { id: go, timeout: 0, optional: true }",
    "longPressOn: { id: go, duration: 1200, captureDuring: true, timeout: 0, optional: true }",
];

/// Each reason a driver gives for a touch it did not send, under the code it
/// fails with, and the words and the JSON a skipped step says it in.
fn reasons() -> Vec<(ExpectationFailure, &'static str, Value)> {
    use FailureCode::{DriverError, ElementNotFound, NotVisible, Timeout};
    vec![
        (
            failure(ElementNotFound).sent_no_touch(WhyUntouched::NotThere),
            "element not found",
            json!({ "why": "notThere" }),
        ),
        (
            failure(ElementNotFound).sent_no_touch(WhyUntouched::OffScreen),
            "element off the screen",
            json!({ "why": "offScreen" }),
        ),
        (
            failure(DriverError).sent_no_touch(WhyUntouched::OffScreen),
            "element off the screen",
            json!({ "why": "offScreen" }),
        ),
        (
            failure(NotVisible).sent_no_touch(Untouched::covered_by("a sheet")),
            "element covered by a sheet",
            json!({ "why": "covered", "by": "a sheet" }),
        ),
        (
            failure(Timeout).sent_no_touch(WhyUntouched::StillMoving),
            "element still moving",
            json!({ "why": "stillMoving" }),
        ),
        (
            failure(NotVisible).sent_no_touch(WhyUntouched::OutOfReach),
            "no touch reaches the element",
            json!({ "why": "outOfReach" }),
        ),
    ]
}

#[tokio::test(start_paused = true)]
async fn a_touch_that_was_never_sent_is_skipped_and_says_why() {
    let mut checked = 0;
    for step in TOUCHES {
        for (failure, words, wire) in reasons() {
            let app = refusing(failure);
            let report = run(&app, step)
                .await
                .unwrap_or_else(|e| panic!("{step}: {e:?}"));
            let RunStepReport::Skipped {
                reason, untouched, ..
            } = &report.steps[0]
            else {
                panic!("{step}: {:?}", report.steps[0])
            };
            assert!(reason.contains(words), "{step}: {reason}");
            assert_eq!(untouched.len(), 1, "{step}");
            let mut said = report.wire["untouched"][0].clone();
            let named = said.as_object_mut().expect("an entry").remove("selector");
            assert!(named.is_some_and(|n| n.is_string()), "{step}");
            assert_eq!(said, wire, "{step}");
            assert!(app.touches.lock().unwrap().is_empty(), "{step}");
            checked += 1;
        }
    }
    assert_eq!(checked, 54);
}

#[tokio::test(start_paused = true)]
async fn without_the_key_each_of_them_fails_under_its_own_code() {
    let mut checked = 0;
    for step in TOUCHES {
        let step = step.replace(", optional: true", "");
        for (failure, _, _) in reasons() {
            let code = failure.code;
            let failed = run(&refusing(failure), &step).await;
            assert!(
                matches!(&failed, Err(RunError::Sdk(e)) if e.code == code),
                "{step}: {failed:?}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 54);
}

fn a_screen_without_the_app() -> ExpectationFailure {
    let tree: A11yNode = serde_json::from_value(json!({
        "rawType": "android.view.WindowRoot", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true, "unreadableWindows": 0,
        "bounds": {"x": 0, "y": 0, "w": 1080, "h": 2400}, "children": []
    }))
    .expect("a tree");
    let Look::Unread(unread) = Look::missing_from(&tree) else {
        panic!("a window stack without the app is not read")
    };
    let mut failure = not_read_failure(&smix_sdk::id("go"), &unread, 1, 0);
    failure.unread_looks = Some(1);
    failure
}

#[tokio::test(start_paused = true)]
async fn a_screen_not_read_a_broken_runner_and_a_touch_that_went_in_fail_the_step() {
    let mut checked = 0;
    for step in TOUCHES {
        for failure in [
            failure(FailureCode::ScreenNotRead),
            a_screen_without_the_app(),
            failure(FailureCode::DriverError),
            failure(FailureCode::Timeout),
            failure(FailureCode::TapMissed),
            failure(FailureCode::AppNotInForeground),
            failure(FailureCode::CoordinateSpaceMismatch),
            failure(FailureCode::Ambiguous),
        ] {
            let code = failure.code;
            let failed = run(&refusing(failure), step).await;
            assert!(
                matches!(&failed, Err(RunError::Sdk(e)) if e.code == code),
                "{step}: {failed:?}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 72);
}

/// A look that read no app is no answer, so a step told to look once looks
/// again for as long as a condition does; any other failure is said at once.
#[tokio::test(start_paused = true)]
async fn a_screen_without_the_app_is_looked_at_again() {
    let took = async |failure| {
        let began = tokio::time::Instant::now();
        let _ = run(&refusing(failure), TOUCHES[0]).await;
        began.elapsed()
    };
    let again = took(a_screen_without_the_app()).await;
    assert!(
        again >= Duration::from_secs(3) && again < Duration::from_secs(4),
        "{again:?}"
    );
    let at_once = took(failure(FailureCode::ScreenNotRead)).await;
    assert!(at_once < Duration::from_millis(200), "{at_once:?}");
}

#[tokio::test(start_paused = true)]
async fn a_chain_says_what_kept_each_layer_untouched() {
    let step = "tapOn: { fallback: [{ id: a }, { text: B }], timeout: 0, optional: true }";
    let app =
        refusing(failure(FailureCode::NotVisible).sent_no_touch(Untouched::covered_by("a sheet")));
    let report = run(&app, step).await.expect("skipped");
    let said = report.wire["untouched"].clone();
    let said = said.as_array().expect("a list");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said.iter()
            .all(|l| l["why"] == "covered" && l["by"] == "a sheet"),
        "{said:?}"
    );
    let required = run(&app, &step.replace(", optional: true", "")).await;
    assert!(
        matches!(&required, Err(RunError::Sdk(e)) if e.code == FailureCode::ElementNotFound
            && e.hint.as_deref().is_some_and(|h| h.contains("covered by a sheet"))),
        "{required:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_chain_on_a_screen_without_the_app_is_not_skipped() {
    let step = "tapOn: { fallback: [{ id: a }, { ocrText: B }], timeout: 0, optional: true }";
    let failed = run(&refusing(a_screen_without_the_app()), step).await;
    assert!(
        matches!(&failed, Err(RunError::Sdk(e)) if e.code == FailureCode::ScreenNotRead),
        "{failed:?}"
    );
}

/// A runner that taps by id says only that no touch reaches the element;
/// the tree says whether something lies over it, and what.
#[tokio::test(start_paused = true)]
async fn a_tap_by_id_that_reaches_nothing_is_said_by_the_tree() {
    let node = |raw: &str, id: &str, y: i32, h: i32, children: Vec<Value>| {
        json!({
            "rawType": raw, "identifier": id, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0, "y": y, "w": 390, "h": h}, "children": children
        })
    };
    let screen = |button_at: i32| {
        let mut go = node("button", "go", button_at, 40, vec![]);
        go["hittable"] = json!(false);
        let page = node("other", "page", 0, 844, vec![go]);
        let sheet = node("other", "pay-sheet", 400, 444, vec![]);
        let window = node("window", "", 0, 844, vec![page, sheet]);
        serde_json::from_value::<A11yNode>(node("application", "", 0, 844, vec![window]))
            .expect("a tree")
    };
    for (at, why, by) in [(600, "covered", "pay-sheet"), (900, "offScreen", "")] {
        let app = SilentMockApp {
            screen: Some(screen(at)),
            ..refusing(failure(FailureCode::NotVisible).sent_no_touch(WhyUntouched::OutOfReach))
        };
        let step = "tapOn: { id: go, dispatch: xcui, timeout: 0, optional: true }";
        let report = run(&app, step).await.expect("skipped");
        let said = report.wire["untouched"][0].clone();
        assert_eq!(said["why"], why, "{said}");
        assert!(
            said["by"].as_str().unwrap_or_default().contains(by),
            "{said}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn an_anchored_point_off_the_screen_is_skipped() {
    let anchor = json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0, "y": 0, "w": 390, "h": 844},
        "children": [{
            "rawType": "button", "identifier": "a", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 100, "y": 780, "w": 100, "h": 40}, "children": []
        }]
    });
    let mut checked = 0;
    for verb in ["tapOn", "doubleTapOn", "longPressOn"] {
        let app = SilentMockApp {
            screen: Some(serde_json::from_value(anchor.clone()).expect("a tree")),
            ..SilentMockApp::default()
        };
        let step = format!(
            "{verb}: {{ anchored: {{ anchor: {{ id: a }}, dx: 0, dy: 0.5 }}, timeout: 0, optional: true }}"
        );
        let report = run(&app, &step).await.expect(verb);
        let said = report.wire["untouched"][0]["why"].clone();
        assert_eq!(said, "offScreen", "{verb}");
        assert!(app.touches.lock().unwrap().is_empty(), "{verb}");
        checked += 1;
    }
    assert_eq!(checked, 3);
}
