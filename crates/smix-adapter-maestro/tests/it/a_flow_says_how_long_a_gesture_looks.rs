//! `timeout:` on a gesture says how long its element is looked for, in every
//! way a flow has to touch one; zero is one look, and without the key the
//! bound is the usual one.

use std::time::Duration;

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, RunStepReport, parse_flow_yaml};
use smix_driver::TargetLook;
use smix_sdk::FailureCode;

async fn run(app: &SilentMockApp, step: &str) -> Result<RunStepReport, RunError> {
    let flow = parse_flow_yaml(&format!("appId: com.t.p\n---\n- {step}\n")).expect("it parses");
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut report = Adapter::new(app, base).run(&flow).await?;
    assert_eq!(report.steps.len(), 1);
    Ok(report.steps.remove(0))
}

/// How long the one gesture of `step` was told to look.
async fn looked(step: &str) -> Duration {
    let app = SilentMockApp::default();
    let done = run(&app, step).await;
    assert!(matches!(done, Ok(RunStepReport::Ok)), "{step}: {done:?}");
    let taps = app
        .taps
        .lock()
        .unwrap()
        .iter()
        .map(|t| t.look_for)
        .collect::<Vec<_>>();
    let others = app
        .looks
        .lock()
        .unwrap()
        .iter()
        .map(|l| l.1)
        .collect::<Vec<_>>();
    let all = [taps, others].concat();
    assert_eq!(all.len(), 1, "{step}: {all:?}");
    all[0]
}

/// Every way a flow touches an element once found, `@` where the key goes.
const GESTURES: [&str; 9] = [
    "tapOn: { id: go@ }",
    "tapOn: { id: go, optional: true@ }",
    "tapOn: { id: v2-tab-home@ }",
    "tapOn: { id: go, dispatch: xcui@ }",
    "tapOn: { id: go, dispatch: daemonProxy@ }",
    "tapOn: { id: go, repeat: 3@ }",
    "doubleTapOn: { id: go@ }",
    "repeatTap: { id: go, times: 2@ }",
    "longPressOn: { id: go@ }",
];

#[tokio::test(start_paused = true)]
async fn a_gesture_looks_as_long_as_its_step_says() {
    let mut checked = 0;
    for gesture in GESTURES {
        for ms in [0, 700, 20_000] {
            let step = gesture.replace('@', &format!(", timeout: {ms}"));
            assert_eq!(looked(&step).await, Duration::from_millis(ms), "{step}");
        }
        let step = gesture.replace('@', "");
        assert_eq!(looked(&step).await, TargetLook::usual(), "{step}");
        checked += 1;
    }
    assert_eq!(checked, GESTURES.len());
}

#[tokio::test(start_paused = true)]
async fn a_press_with_frames_looks_as_long_as_its_step_says() {
    let app = SilentMockApp::default();
    let step = "longPressOn: { id: go, duration: 1200, captureDuring: true, timeout: 700 }";
    // where the frames go is another test's
    let _ = run(&app, step).await;
    let looks = app.looks.lock().unwrap().clone();
    assert_eq!(
        looks,
        [("long_press_capturing", Duration::from_millis(700))]
    );
}

/// How long a chain none of whose layers is there is walked.
async fn chain_took(key: &str) -> Duration {
    let app = SilentMockApp {
        by_id_absent: vec!["v2-tab-home".into(), "v2-tab-more".into()],
        ..SilentMockApp::default()
    };
    let began = tokio::time::Instant::now();
    let step = format!(
        "tapOn: {{ fallback: [{{ id: v2-tab-home }}, {{ id: v2-tab-more }}], optional: true{key} }}"
    );
    let done = run(&app, &step).await;
    assert!(
        matches!(done, Ok(RunStepReport::Skipped { .. })),
        "{done:?}"
    );
    began.elapsed()
}

#[tokio::test(start_paused = true)]
async fn a_fallback_chain_is_walked_for_as_long_as_its_step_says() {
    let one_pass = chain_took(", timeout: 0").await;
    assert!(one_pass < Duration::from_millis(100), "{one_pass:?}");
    let short = chain_took(", timeout: 700").await;
    assert!(
        short >= Duration::from_millis(700) && short < Duration::from_secs(2),
        "{short:?}"
    );
    assert!(chain_took("").await >= smix_driver::chain::usual());
}

/// What the key is for: a button that is not there, looked for once.
#[tokio::test(start_paused = true)]
async fn an_optional_tap_by_id_with_no_wait_is_skipped_at_once() {
    let app = SilentMockApp {
        by_id_absent: vec!["back".into()],
        ..SilentMockApp::default()
    };
    let began = tokio::time::Instant::now();
    let step = "tapOn: { id: back, dispatch: xcui, timeout: 0 }";
    let failed = run(&app, step).await;
    assert!(
        matches!(&failed, Err(RunError::Sdk(e)) if e.code == FailureCode::ElementNotFound),
        "{failed:?}"
    );
    let done = run(&app, &step.replace(" }", ", optional: true }")).await;
    assert!(
        matches!(done, Ok(RunStepReport::Skipped { .. })),
        "{done:?}"
    );
    assert_eq!(app.taps.lock().unwrap().len(), 2, "one look each");
    assert!(
        began.elapsed() < Duration::from_millis(100),
        "{:?}",
        began.elapsed()
    );
}

#[test]
fn a_timeout_that_says_nothing_is_refused_by_name() {
    let mut refused = 0;
    for (step, field) in [
        ("tapOn: { id: go, timeout: soon }", "tapOn.timeout"),
        (
            "doubleTapOn: { id: go, timeout: -1 }",
            "doubleTapOn.timeout",
        ),
        (
            "longPressOn: { id: go, timeout: 1.5 }",
            "longPressOn.timeout",
        ),
        (
            "repeatTap: { id: go, times: 2, timeout: null }",
            "repeatTap.timeout",
        ),
        // a point is touched where it is: there is nothing to look for
        ("tapOn: { point: '50%,50%', timeout: 0 }", "timeout"),
        ("longPressOn: { point: '50%,50%', timeout: 0 }", "timeout"),
    ] {
        let said = parse_flow_yaml(&format!("appId: com.t.p\n---\n- {step}\n"))
            .expect_err(step)
            .to_string();
        assert!(said.contains(field), "{step}: {said}");
        refused += 1;
    }
    assert_eq!(refused, 6);
}
