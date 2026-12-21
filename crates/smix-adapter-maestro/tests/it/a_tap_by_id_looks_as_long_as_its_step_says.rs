//! A `tapOn` the flow sends as a tap by id tells the runner how long to
//! look: a step alone gives its whole bound, a layer of a fallback chain
//! looks once, and `dispatch: xcui` gives what is left of its bound at each
//! call. A target covered for the whole bound is touched once, at the last
//! attempt.

use std::time::Duration;

use crate::silent_app::{SilentMockApp, Tapped};
use smix_adapter_maestro::{Adapter, RunStepReport, parse_flow_yaml};
use smix_driver::TargetLook;

/// One id of each kind the flow sends as a tap by id by itself: a modal's
/// dismiss button and a navigation tab.
const BY_ID_KINDS: [&str; 2] = ["v2-modal-sheet-dismiss-btn", "v2-tab-home"];

fn base() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

async fn run(app: &SilentMockApp, steps: &str) -> RunStepReport {
    let flow = parse_flow_yaml(&format!("appId: com.t.p\n---\n{steps}")).expect("the flow parses");
    let mut report = Adapter::new(app, base())
        .run(&flow)
        .await
        .expect("the flow runs");
    assert_eq!(report.steps.len(), 1);
    report.steps.remove(0)
}

fn taps(app: &SilentMockApp) -> Vec<Tapped> {
    app.taps.lock().unwrap().clone()
}

#[tokio::test(start_paused = true)]
async fn a_tap_by_id_alone_looks_for_the_step_s_whole_bound() {
    let mut checked = 0;
    for id in BY_ID_KINDS {
        let app = SilentMockApp::default();
        let step = run(&app, &format!("- tapOn:\n    id: \"{id}\"\n")).await;
        assert!(matches!(step, RunStepReport::Ok), "{id}: {step:?}");
        let taps = taps(&app);
        assert_eq!(taps.len(), 1, "{id}: {taps:?}");
        assert!(taps[0].by_id && taps[0].target == id, "{id}: {taps:?}");
        assert_eq!(taps[0].look_for, TargetLook::usual(), "{id}");
        checked += 1;
    }
    assert_eq!(checked, BY_ID_KINDS.len());
}

#[tokio::test(start_paused = true)]
async fn a_tap_by_id_in_a_fallback_chain_looks_once_and_the_next_layer_is_tapped_at_the_first_pass()
{
    let mut checked = 0;
    for id in BY_ID_KINDS {
        let app = SilentMockApp {
            by_id_absent: vec![id.to_string()],
            ..SilentMockApp::default()
        };
        let began = tokio::time::Instant::now();
        let step = run(
            &app,
            &format!("- tapOn:\n    fallback:\n      - id: \"{id}\"\n      - id: present\n"),
        )
        .await;
        assert!(matches!(step, RunStepReport::Ok), "{id}: {step:?}");
        let taps = taps(&app);
        assert_eq!(taps.len(), 2, "{id}: the first pass is two taps: {taps:?}");
        assert!(taps[0].by_id && taps[0].target == id, "{id}: {taps:?}");
        assert_eq!(taps[0].look_for, Duration::ZERO, "{id}: one look");
        assert!(
            !taps[1].by_id && taps[1].target.contains("present"),
            "{taps:?}"
        );
        assert_eq!(taps[1].at, began, "{id}: the chain waited before its hit");
        checked += 1;
    }
    assert_eq!(checked, BY_ID_KINDS.len());
}

const XCUI: &str = "- tapOn:\n    id: pay\n    dispatch: xcui\n";

#[tokio::test(start_paused = true)]
async fn a_dispatched_tap_by_id_gives_the_runner_the_whole_bound_when_it_calls_at_once() {
    let app = SilentMockApp::default();
    let step = run(&app, XCUI).await;
    assert!(matches!(step, RunStepReport::Ok), "{step:?}");
    let taps = taps(&app);
    assert_eq!(taps.len(), 1, "{taps:?}");
    assert_eq!(taps[0].look_for, TargetLook::usual());
}

/// `pay`, under a sheet that does not go away.
fn pay_covered() -> smix_sdk::A11yNode {
    serde_json::from_value(serde_json::json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0, "y": 0, "w": 390, "h": 844},
        "children": [
            {
                "rawType": "button", "identifier": "pay", "hittable": false,
                "enabled": true, "selected": false, "hasFocus": false, "visible": true,
                "bounds": {"x": 20, "y": 700, "w": 350, "h": 44}
            },
            {
                "rawType": "sheet", "identifier": "promo-sheet",
                "enabled": true, "selected": false, "hasFocus": false, "visible": true,
                "bounds": {"x": 0, "y": 400, "w": 390, "h": 444}
            }
        ]
    }))
    .expect("the tree parses")
}

#[tokio::test(start_paused = true)]
async fn a_target_covered_for_the_whole_bound_is_touched_once_at_the_last_attempt() {
    let app = SilentMockApp {
        screen: Some(pay_covered()),
        ..SilentMockApp::default()
    };
    let began = tokio::time::Instant::now();
    let step = run(&app, XCUI).await;
    assert!(matches!(step, RunStepReport::Ok), "{step:?}");
    let taps = taps(&app);
    // the call at the last attempt is the only one, by the target's id;
    // nothing touched the covering sheet
    assert_eq!(taps.len(), 1, "{taps:?}");
    assert!(taps[0].by_id && taps[0].target == "pay", "{taps:?}");
    let at = taps[0].at - began;
    assert!(
        at >= TargetLook::usual(),
        "touched at {at:?}, before the bound"
    );
    // the pause before the last attempt is cut to what was left
    assert_eq!(at, TargetLook::usual(), "the last attempt began late");
    assert_eq!(taps[0].look_for, Duration::ZERO, "nothing was left");
}
