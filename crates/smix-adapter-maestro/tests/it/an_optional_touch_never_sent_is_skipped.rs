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
#[derive(Debug)]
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

/// A screen with every element [`TOUCHES`] names, at rest and in reach.
fn buttons() -> A11yNode {
    let ids = ["go", "v2-tab-home", "v2-modal-sheet-a-dismiss-btn"];
    let children: Vec<Value> = (0..)
        .zip(ids)
        .map(|(i, id)| {
            json!({
                "rawType": "button", "identifier": id, "enabled": true, "selected": false,
                "hasFocus": false, "visible": true,
                "bounds": {"x": 100, "y": 100 + 100 * i, "w": 100, "h": 40}, "children": []
            })
        })
        .collect();
    serde_json::from_value(json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0, "y": 0, "w": 390, "h": 844}, "children": children
    }))
    .expect("a tree")
}

fn refusing(failure: ExpectationFailure) -> SilentMockApp {
    SilentMockApp {
        screen: Some(buttons()),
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
    // one that looks its own bound out on such a screen is not doubled
    let app = SilentMockApp {
        looks_it_out: true,
        ..refusing(a_screen_without_the_app())
    };
    for (bound, longest) in [(2000, 3000), (5000, 5000)] {
        let began = tokio::time::Instant::now();
        let step = TOUCHES[0].replace("timeout: 0", &format!("timeout: {bound}"));
        let _ = run(&app, &step).await;
        let took = began.elapsed().as_millis();
        assert!((bound..=longest + 100).contains(&took), "{bound}: {took}");
    }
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
    // the place beside it is off the screen, or the anchor itself is
    let mut below = anchor.clone();
    below["children"][0]["bounds"]["y"] = json!(900);
    let mut checked = 0;
    for (verb, anchor) in ["tapOn", "doubleTapOn", "longPressOn"]
        .into_iter()
        .flat_map(|v| [(v, &anchor), (v, &below)])
    {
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
        // a step that is not optional fails saying the same
        let failed = run(&app, &step.replace(", optional: true", "")).await;
        let Err(RunError::Sdk(e)) = &failed else {
            panic!("{verb}: {failed:?}");
        };
        // the other two verbs' words are the stand-in's own
        assert!(
            verb != "tapOn" || !e.message.contains("not found"),
            "{}",
            e.message
        );
        checked += 1;
    }
    assert_eq!(checked, 6);
}

/// The first tap went in and showed nothing, and a sheet keeps the second
/// off: the step waited for something that never came, and says so.
#[tokio::test(start_paused = true)]
async fn an_effect_that_never_came_is_not_skipped_for_its_covered_retry() {
    let covered = failure(FailureCode::NotVisible).sent_no_touch(Untouched::covered_by("a sheet"));
    let step = "tapOn: { id: go, timeout: 0, optional: true, until: { visible: { id: menu } } }";
    let app = SilentMockApp {
        refuses_after: 1,
        asserts_fail: true,
        ..refusing(covered.clone())
    };
    let ran = run(&app, step).await;
    assert_eq!(app.touches.lock().unwrap().len(), 1);
    assert!(app.taps.lock().unwrap().len() > 1, "it was not tried again");
    assert!(ran.is_err(), "{:?}", ran.map(|r| r.steps));
    // the very first tap kept off is still a step with nothing to do
    let report = run(&refusing(covered), step).await.expect("skipped");
    assert!(matches!(report.steps[0], RunStepReport::Skipped { .. }));
}

/// A double tap and a long press take the first layer that is there, as a
/// tap does, and a last point when none is.
#[tokio::test(start_paused = true)]
async fn every_touch_walks_a_chain() {
    let absent = failure(FailureCode::ElementNotFound).sent_no_touch(WhyUntouched::NotThere);
    let mut checked = 0;
    for (verb, layer, place) in [
        ("tapOn", "tap", "tap_at_coord"),
        ("doubleTapOn", "double_tap", "double_tap_at_coord"),
        ("longPressOn", "long_press", "long_press_at_coord"),
    ] {
        let chain =
            |last: &str| format!("{verb}: {{ fallback: [{{ id: a }}, {last}], timeout: 0 }}");
        let app = SilentMockApp::default();
        run(&app, &chain("{ id: b }")).await.expect(verb);
        let touches = app.touches.lock().unwrap().clone();
        assert_eq!(touches.len(), 1, "{verb}: {touches:?}");
        assert_eq!(touches[0].target, "{ id=\"a\" }", "{verb}");
        assert_eq!(touches[0].how, layer, "{verb}");

        let app = refusing(absent.clone());
        run(&app, &chain("{ point: '50%,50%' }")).await.expect(verb);
        let touches = app.touches.lock().unwrap().clone();
        assert_eq!(touches.len(), 1, "{verb}: {touches:?}");
        assert_eq!(touches[0].how, place, "{verb}");

        let missed = run(&refusing(absent.clone()), &chain("{ id: b }")).await;
        assert!(
            matches!(&missed, Err(RunError::Sdk(e)) if e.code == FailureCode::ElementNotFound
                && e.message.contains(&format!("{verb} fallback chain"))),
            "{verb}: {missed:?}"
        );
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[test]
fn frames_of_a_press_need_an_element_of_the_tree() {
    let press = |target: &str| {
        parse_flow_yaml(&format!(
            "appId: com.t.p\n---\n- longPressOn: {{ {target}, duration: 1200, captureDuring: true }}\n"
        ))
    };
    press("fallback: [{ id: a }, { text: B }]").expect("both are in the tree");
    for (target, named) in [
        ("point: '50%,50%'", "a point"),
        ("ocrText: Go", "ocrText"),
        (
            "anchored: { anchor: { id: a }, dx: 0, dy: 0.5 }",
            "anchored",
        ),
        ("fallback: [{ id: a }, { ocrText: Go }]", "ocrText"),
    ] {
        let said = press(target).expect_err(target).to_string();
        assert!(
            said.contains(named) && said.contains("no element"),
            "{said}"
        );
    }
}
