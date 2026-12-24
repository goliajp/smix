//! `dispatch:` presses without looking at what lies over the element or
//! whether it holds still, so for an `optional` step the host looks first
//! and does not press an element no touch would have reached.

use crate::silent_app::SilentMockApp;
use serde_json::{Value, json};
use smix_adapter_maestro::{Adapter, RunStepReport, parse_flow_yaml};
use smix_sdk::{A11yNode, Cause, ExpectationFailure, FailureCode, FailureInit, WhyUntouched};

fn node(raw: &str, id: &str, y: i32, h: i32, children: &[Value]) -> Value {
    json!({
        "rawType": raw, "identifier": id, "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0, "y": y, "w": 390, "h": h}, "children": children
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shows {
    Button,
    UnderASheet,
    BelowTheScreen,
    Moving,
}

fn app(android: bool, shows: Shows) -> SilentMockApp {
    let at = if shows == Shows::BelowTheScreen {
        900
    } else {
        600
    };
    let mut go = node("button", "go", at, 40, &[]);
    go["drawingOrder"] = json!(1);
    let mut window = vec![];
    if shows == Shows::UnderASheet {
        go["hittable"] = json!(false);
        let mut sheet = node("other", "pay-sheet", 400, 444, &[]);
        sheet["drawingOrder"] = json!(2);
        sheet["takesTouches"] = json!(true);
        window.push(sheet);
    }
    if shows == Shows::BelowTheScreen {
        go["hittable"] = json!(false);
    }
    window.insert(0, go);
    let screen = if android {
        let mut content = node("android.widget.FrameLayout", "content", 0, 844, &window);
        content["window"] =
            json!({"package": "com.t.p", "kind": "application", "focused": true, "layer": 1});
        node("android.view.WindowRoot", "", 0, 844, &[content])
    } else {
        node("application", "", 0, 844, &window)
    };
    let screen: A11yNode = serde_json::from_value(screen).expect("a tree");
    SilentMockApp {
        android,
        screen: Some(screen),
        slides: if shows == Shows::Moving { 1.0 } else { 0.0 },
        ..SilentMockApp::default()
    }
}

async fn run(app: &SilentMockApp, dispatch: &str, optional: bool) -> Option<Value> {
    let step =
        format!("tapOn: {{ id: go, dispatch: {dispatch}, timeout: 0, optional: {optional} }}");
    let flow = parse_flow_yaml(&format!("appId: com.t.p\n---\n- {step}\n")).expect("it parses");
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut adapter = Adapter::new(app, base);
    let report = adapter.run(&flow).await.ok()?;
    matches!(report.steps[0], RunStepReport::Skipped { .. })
        .then(|| adapter.step_timings()[0].to_json()["untouched"][0].clone())
}

#[tokio::test(start_paused = true)]
async fn an_optional_tap_is_not_pressed_where_none_would_reach() {
    let mut checked = 0;
    for (android, dispatch) in [(false, "xcui"), (false, "daemonProxy"), (true, "xcui")] {
        {
            for (shows, why) in [
                (Shows::UnderASheet, "covered"),
                (Shows::BelowTheScreen, "offScreen"),
                (Shows::Moving, "stillMoving"),
            ] {
                let at = format!("android={android} {dispatch} {shows:?}");
                let app = app(android, shows);
                let said = run(&app, dispatch, true).await.expect(&at);
                assert!(app.touches.lock().unwrap().is_empty(), "{at}");
                assert_eq!(said["why"], why, "{at}: {said}");
                let by = said["by"].as_str().unwrap_or_default();
                assert_eq!(by.contains("pay-sheet"), why == "covered", "{at}: {said}");
                // the iOS runner scrolls and judges the reach by itself
                let asked = !app.taps.lock().unwrap().is_empty();
                let runner_judges = !android && dispatch == "xcui" && shows != Shows::Moving;
                assert_eq!(asked, runner_judges, "{at}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 9);
}

#[tokio::test(start_paused = true)]
async fn one_in_reach_is_pressed_whether_or_not_it_is_optional() {
    for android in [false, true] {
        for dispatch in ["xcui", "daemonProxy"] {
            for optional in [false, true] {
                let app = app(android, Shows::Button);
                assert_eq!(run(&app, dispatch, optional).await, None);
                let touches = app.touches.lock().unwrap().len();
                assert_eq!(touches, 1, "android={android} {dispatch} {optional}");
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn without_optional_it_is_pressed_as_the_author_wrote_it() {
    for (dispatch, shows) in [
        ("xcui", Shows::Moving),
        ("daemonProxy", Shows::Moving),
        ("daemonProxy", Shows::UnderASheet),
    ] {
        let app = app(false, shows);
        assert_eq!(run(&app, dispatch, false).await, None);
        assert_eq!(app.touches.lock().unwrap().len(), 1, "{dispatch} {shows:?}");
    }
}

/// The element comes, or the screen is read, only after the host's look: the
/// runner is not sent at something nobody has judged.
#[tokio::test(start_paused = true)]
async fn an_optional_tap_is_not_handed_on_unjudged() {
    let mut checked = 0;
    for (android, dispatch) in [(false, "xcui"), (false, "daemonProxy"), (true, "xcui")] {
        let at = format!("android={android} {dispatch}");
        // not there yet
        let mut absent = app(android, Shows::Button);
        let screen = absent.screen.as_mut().expect("a screen");
        let holder = if android {
            &mut screen.children[0]
        } else {
            screen
        };
        holder.children.clear();
        let said = run(&absent, dispatch, true).await.expect(&at);
        assert_eq!(said["why"], "notThere", "{at}");
        // not read at all: the step fails, and nothing is pressed
        let unread = SilentMockApp {
            screen: None,
            ..app(android, Shows::Button)
        };
        assert_eq!(run(&unread, dispatch, true).await, None, "{at}");
        for app in [absent, unread] {
            assert!(app.taps.lock().unwrap().is_empty(), "{at}");
            assert!(app.looks.lock().unwrap().is_empty(), "{at}");
            assert!(app.touches.lock().unwrap().is_empty(), "{at}");
        }
        checked += 1;
    }
    assert_eq!(checked, 3);
}

/// The runner's one look raised, or saw the element go: nothing was sent, and
/// the step has time left to look again.
#[tokio::test(start_paused = true)]
async fn an_optional_tap_the_runner_did_not_send_is_asked_for_again() {
    let failed = |code| {
        ExpectationFailure::new(FailureInit {
            code: Some(code),
            message: "nothing was sent".into(),
            ..FailureInit::caused_by(Cause::Unknown)
        })
    };
    let mut look_raised = failed(FailureCode::DriverError);
    look_raised.unread_looks = Some(1);
    let gone = failed(FailureCode::NotVisible).sent_no_touch(WhyUntouched::OutOfReach);
    let device_error = failed(FailureCode::DriverError);
    let mut checked = 0;
    for (android, dispatch) in [(false, "xcui"), (false, "daemonProxy"), (true, "xcui")] {
        for (refusal, touched) in [(&look_raised, 1), (&gone, 1), (&device_error, 0)] {
            let app = app(android, Shows::Button);
            *app.refuses_once.lock().unwrap() = Some(refusal.clone());
            let step = format!("tapOn: {{ id: go, dispatch: {dispatch}, optional: true }}");
            let flow =
                parse_flow_yaml(&format!("appId: com.t.p\n---\n- {step}\n")).expect("it parses");
            let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let ran = Adapter::new(&app, base).run(&flow).await;
            assert_eq!(ran.is_ok(), touched == 1, "{android} {dispatch}: {ran:?}");
            assert_eq!(app.touches.lock().unwrap().len(), touched, "{dispatch}");
            checked += 1;
        }
    }
    assert_eq!(checked, 9);
}

/// The iOS runner was given the whole bound and looked until its end: it is
/// not asked to look, and to swipe, all over again. One that failed at the
/// end of it has not looked after the bound, and is.
#[tokio::test(start_paused = true)]
async fn a_runner_that_looked_until_the_bound_is_asked_once() {
    let failed = |code| {
        ExpectationFailure::new(FailureInit {
            code: Some(code),
            message: "nothing pressed".into(),
            ..FailureInit::caused_by(Cause::Unknown)
        })
    };
    let covered = failed(FailureCode::NotVisible).sent_no_touch(WhyUntouched::OutOfReach);
    let mut not_placed = failed(FailureCode::DriverError);
    not_placed.unread_looks = Some(1);
    for (refusal, times) in [(&covered, 1), (&not_placed, 2)] {
        for optional in [false, true] {
            let app = SilentMockApp {
                refuses: Some(refusal.clone()),
                looks_it_out: true,
                ..app(false, Shows::Button)
            };
            let step =
                format!("tapOn: {{ id: go, dispatch: xcui, timeout: 5000, optional: {optional} }}");
            let flow =
                parse_flow_yaml(&format!("appId: com.t.p\n---\n- {step}\n")).expect("it parses");
            let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let ran = Adapter::new(&app, base).run(&flow).await;
            assert_eq!(ran.is_ok(), optional && times == 1, "{ran:?}");
            let asked = app.taps.lock().unwrap().len();
            assert_eq!(asked, times, "optional={optional} {refusal:?}");
        }
    }
}
