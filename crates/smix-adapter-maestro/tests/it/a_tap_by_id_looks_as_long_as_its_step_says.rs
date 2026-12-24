//! A `tapOn` the flow sends as a tap by id tells the runner how long to
//! look: a step alone gives its whole bound, a layer of a fallback chain
//! looks once, and `dispatch: xcui` gives what is left of its bound at each
//! call. A target covered for the whole bound is asked for once, at the
//! last attempt, and nothing touches what covers it.

use std::time::Duration;

use crate::silent_app::{SilentMockApp, Tapped, Touch};
use smix_adapter_maestro::{Adapter, RunError, RunReport, RunStepReport, parse_flow_yaml};
use smix_driver::TargetLook;

/// One id of each kind the flow sends as a tap by id by itself: a modal's
/// dismiss button and a navigation tab.
const BY_ID_KINDS: [&str; 2] = ["v2-modal-sheet-dismiss-btn", "v2-tab-home"];

fn base() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

async fn ran(app: &SilentMockApp, steps: &str) -> Result<RunReport, RunError> {
    let flow = parse_flow_yaml(&format!("appId: com.t.p\n---\n{steps}")).expect("the flow parses");
    Adapter::new(app, base()).run(&flow).await
}

async fn run(app: &SilentMockApp, steps: &str) -> RunStepReport {
    let mut report = ran(app, steps).await.expect("the flow runs");
    assert_eq!(report.steps.len(), 1);
    report.steps.remove(0)
}

fn taps(app: &SilentMockApp) -> Vec<Tapped> {
    app.taps.lock().unwrap().clone()
}

fn touches(app: &SilentMockApp) -> Vec<Touch> {
    app.touches.lock().unwrap().clone()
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
        let steps = format!("- tapOn:\n    fallback:\n      - id: \"{id}\"\n      - id: present\n");
        let app = SilentMockApp {
            screen: Some(crate::screens::a_screen_of(&["present"])),
            ..SilentMockApp::default()
        };
        let began = tokio::time::Instant::now();
        let step = run(&app, &steps).await;
        assert!(matches!(step, RunStepReport::Ok), "{id}: {step:?}");
        // the host saw no such element, so the runner was not asked for it
        let taps = taps(&app);
        assert_eq!(taps.len(), 1, "{id}: {taps:?}");
        assert!(
            !taps[0].by_id && taps[0].target.contains("present"),
            "{taps:?}"
        );
        assert_eq!(taps[0].at, began, "{id}: the chain waited before its hit");

        let app = SilentMockApp {
            screen: Some(crate::screens::a_screen_of(&[id, "present"])),
            ..SilentMockApp::default()
        };
        let step = run(&app, &steps).await;
        assert!(matches!(step, RunStepReport::Ok), "{id}: {step:?}");
        let taps = self::taps(&app);
        assert_eq!(taps.len(), 1, "{id}: {taps:?}");
        assert!(taps[0].by_id && taps[0].target == id, "{id}: {taps:?}");
        assert_eq!(taps[0].look_for, Duration::ZERO, "{id}: one look");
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

/// How long a read of the screen takes: looks 130 ms apart, so none falls on
/// the bound unless the pause before it is cut.
const A_READ: Duration = Duration::from_millis(30);

/// The covering sheet's id and frame.
const SHEET: &str = "promo-sheet";
const SHEET_FRAME: (f64, f64, f64, f64) = (0.0, 400.0, 390.0, 444.0);

/// `pay`, at the bottom of the screen; under a sheet that does not go away
/// when `covered`.
fn pay(covered: bool) -> smix_sdk::A11yNode {
    let (x, y, w, h) = SHEET_FRAME;
    let mut children = vec![serde_json::json!({
        "rawType": "button", "identifier": "pay", "hittable": !covered,
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "bounds": {"x": 20, "y": 700, "w": 350, "h": 44}
    })];
    if covered {
        children.push(serde_json::json!({
            "rawType": "sheet", "identifier": SHEET,
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "bounds": {"x": x, "y": y, "w": w, "h": h}
        }));
    }
    serde_json::from_value(serde_json::json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0, "y": 0, "w": 390, "h": 844},
        "children": children
    }))
    .expect("the tree parses")
}

/// Whether `touch` names the sheet or lands on its frame.
fn on_the_sheet(touch: &Touch) -> bool {
    let (x, y, w, h) = SHEET_FRAME;
    touch.target.contains(SHEET)
        || touch
            .lands
            .is_some_and(|(px, py)| px >= x && px <= x + w && py >= y && py <= y + h)
}

#[tokio::test(start_paused = true)]
async fn a_target_nothing_covers_is_touched_where_it_is() {
    let app = SilentMockApp {
        screen: Some(pay(false)),
        tree_takes: A_READ,
        ..SilentMockApp::default()
    };
    let step = run(&app, XCUI).await;
    assert!(matches!(step, RunStepReport::Ok), "{step:?}");
    let touches = touches(&app);
    assert_eq!(touches.len(), 1, "{touches:?}");
    assert_eq!(touches[0].how, "tap_by_id", "{touches:?}");
    assert_eq!(touches[0].lands, Some((195.0, 722.0)), "{touches:?}");
    // where pay stands is under the sheet when there is one
    assert!(on_the_sheet(&touches[0]), "{touches:?}");
}

#[tokio::test(start_paused = true)]
async fn a_target_covered_for_the_whole_bound_is_asked_for_once_at_the_last_attempt() {
    let app = SilentMockApp {
        screen: Some(pay(true)),
        tree_takes: A_READ,
        ..SilentMockApp::default()
    };
    let began = tokio::time::Instant::now();
    let failed = ran(&app, XCUI).await;
    // a runner does not tap an element no touch reaches
    assert!(
        matches!(&failed, Err(RunError::Sdk(e)) if e.code == smix_sdk::FailureCode::ElementNotFound),
        "{failed:?}"
    );
    let taps = taps(&app);
    // the call at the last attempt is the only one, by the target's id
    assert_eq!(taps.len(), 1, "{taps:?}");
    assert!(taps[0].by_id && taps[0].target == "pay", "{taps:?}");
    assert_eq!(taps[0].look_for, Duration::ZERO, "nothing was left");
    let reads = app.tree_reads.lock().unwrap().clone();
    let looks: Vec<_> = reads.iter().filter(|r| **r < taps[0].at).collect();
    assert!(looks.len() > 1, "{reads:?}");
    // the pause before the last look is cut to what was left, so that look
    // begins at the bound and the call follows its read
    let last = *looks[looks.len() - 1] - began;
    assert_eq!(last, TargetLook::usual(), "the last look began then");
    assert_eq!(taps[0].at - began, TargetLook::usual() + A_READ);
    let touches = touches(&app);
    let mut checked = 0;
    for touch in &touches {
        assert!(!on_the_sheet(touch), "the sheet was touched: {touch:?}");
        checked += 1;
    }
    assert_eq!(checked, touches.len());
    assert_eq!(touches.len(), 0, "{touches:?}");
}
