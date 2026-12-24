//! A flow's `fallback:` chain is walked within one bound, every layer looked
//! at once a pass, and every walk is listed however it ended.

use super::{Adapter, FailureCode, MockApp, MockCall, RunError, RunStepReport, Selector};
use super::{fixtures_dir, parse_inline};
use smix_driver::chain::{Ended, Hit};
use std::time::{Duration, Instant};

const AB: &str = "appId: x\n---\n- tapOn:\n    fallback:\n      - id: a\n      - id: b\n";

pub(super) fn key(id: &str) -> String {
    smix_sdk::describe_selector(&smix_sdk::id(id))
}

pub(super) fn taps_of(app: &MockApp, id: &str) -> usize {
    app.calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(Selector::Id { id: i, .. }) if i == id))
        .count()
}

pub(super) fn absent(app: MockApp, id: &str) -> MockApp {
    app.with_tap_failure(&key(id), FailureCode::ElementNotFound)
}

/// Run `yaml` against `app`, with the chain bound when one is given.
pub(super) async fn run(
    app: &MockApp,
    yaml: &str,
    bound: Option<Duration>,
) -> (
    Result<smix_adapter_maestro::RunReport, RunError>,
    Vec<(usize, Ended)>,
) {
    let flow = parse_inline(yaml);
    let adapter = Adapter::new(app, fixtures_dir());
    let mut adapter = match bound {
        Some(b) => adapter.with_chain_bound(b),
        None => adapter,
    };
    let result = adapter.run(&flow).await;
    (result, adapter.chains_walked().to_vec())
}

pub(super) fn code_of(r: &Result<smix_adapter_maestro::RunReport, RunError>) -> FailureCode {
    match r {
        Err(RunError::Sdk(f)) => f.code,
        other => panic!("expected an sdk failure, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_chain_no_layer_of_which_is_there_is_walked_for_the_usual_bound() {
    let began = tokio::time::Instant::now();
    let app = absent(absent(MockApp::new(), "a"), "b");
    let (r, chains) = run(&app, AB, None).await;
    assert_eq!(code_of(&r), FailureCode::ElementNotFound);
    let looks = app.tap_look_fors.lock().unwrap().clone();
    assert!(looks.iter().all(Duration::is_zero), "{looks:?}");
    let n = taps_of(&app, "a");
    assert!(n > 1, "a was looked at {n} times");
    assert_eq!(taps_of(&app, "b"), n);
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Missed {
                passes: u32::try_from(n).unwrap()
            }
        )]
    );
    crate::looked_for_the_usual_bound(began);
}

#[tokio::test]
async fn a_zero_bound_is_one_pass_and_the_miss_is_listed_whether_it_fails_or_is_skipped() {
    let began = Instant::now();
    let app = absent(absent(MockApp::new(), "a"), "b");
    let (r, chains) = run(&app, AB, Some(Duration::ZERO)).await;
    assert_eq!(code_of(&r), FailureCode::ElementNotFound);
    assert_eq!(chains, vec![(1, Ended::Missed { passes: 1 })]);

    let optional = "appId: x\n---\n- tapOn:\n    fallback:\n      - id: a\n      - id: b\n    optional: true\n";
    let app = absent(absent(MockApp::new(), "a"), "b");
    let (r, chains) = run(&app, optional, Some(Duration::ZERO)).await;
    let report = r.expect("an optional chain that missed is skipped");
    assert!(
        matches!(&report.steps[0], RunStepReport::Skipped { .. }),
        "{:?}",
        report.steps
    );
    assert_eq!(chains, vec![(1, Ended::Missed { passes: 1 })]);
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
}

#[tokio::test]
async fn a_later_layer_there_on_the_third_pass_is_the_hit_with_no_warning() {
    let app = absent(MockApp::new(), "a").with_tap_failure_n_times(
        &key("b"),
        FailureCode::ElementNotFound,
        2,
    );
    let (r, chains) = run(&app, AB, None).await;
    let report = r.expect("run ok");
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!((taps_of(&app, "a"), taps_of(&app, "b")), (3, 3));
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Hit(Hit {
                layer: 1,
                selector: "{ id=\"b\" }".into(),
                pass: 3
            })
        )]
    );
}

#[tokio::test]
async fn a_first_layer_hit_is_listed_too() {
    let app = MockApp::new();
    let (r, chains) = run(&app, AB, None).await;
    r.expect("run ok");
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Hit(Hit {
                layer: 0,
                selector: key("a"),
                pass: 1
            })
        )]
    );
}

#[tokio::test]
async fn a_covered_layer_is_passed_over_for_the_next() {
    let app = MockApp::new().with_tap_failure(&key("a"), FailureCode::NotVisible);
    let (r, chains) = run(&app, AB, None).await;
    r.expect("run ok");
    assert_eq!((taps_of(&app, "a"), taps_of(&app, "b")), (1, 1));
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Hit(Hit {
                layer: 1,
                selector: key("b"),
                pass: 1
            })
        )]
    );
}

#[tokio::test]
async fn a_layer_s_failure_ends_the_chain_and_is_listed() {
    let app = MockApp::new().with_tap_failure(&key("a"), FailureCode::TapMissed);
    let (r, chains) = run(&app, AB, None).await;
    assert_eq!(code_of(&r), FailureCode::TapMissed);
    assert_eq!(taps_of(&app, "b"), 0);
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Failed {
                layer: 0,
                selector: key("a"),
                pass: 1
            }
        )]
    );
}

#[tokio::test]
async fn a_last_resort_touch_that_fails_is_listed() {
    let yaml =
        "appId: x\n---\n- tapOn:\n    fallback:\n      - id: a\n      - point: \"50%,50%\"\n";
    let app = absent(MockApp::new(), "a").with_tap_at_coord_failure(FailureCode::DriverError);
    let (r, chains) = run(&app, yaml, Some(Duration::ZERO)).await;
    assert_eq!(code_of(&r), FailureCode::DriverError);
    let point = smix_sdk::describe_selector(&Selector::Point { nx: 0.5, ny: 0.5 });
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Failed {
                layer: 1,
                selector: point,
                pass: 1
            }
        )]
    );
}

#[tokio::test]
async fn an_optional_tap_outside_a_chain_that_is_covered_is_skipped() {
    let yaml = "appId: x\n---\n- tapOn:\n    id: a\n    optional: true\n";
    let app = MockApp::new().with_tap_failure(&key("a"), FailureCode::NotVisible);
    let (r, chains) = run(&app, yaml, None).await;
    let report = r.expect("nothing was touched, so there is nothing to fail");
    assert!(
        matches!(&report.steps[0], RunStepReport::Skipped { .. }),
        "{:?}",
        report.steps
    );
    assert!(chains.is_empty(), "{chains:?}");
}

#[tokio::test]
async fn a_chain_in_a_block_after_a_subflow_is_listed_under_the_block() {
    let dir = tempfile::tempdir().expect("a directory of the test's own");
    std::fs::write(
        dir.path().join("sub.yaml"),
        "appId: x\n---\n- tapOn:\n    id: plain\n",
    )
    .expect("the subflow is written");
    let flow = parse_inline(
        "appId: x\n---\n- repeat:\n    times: 1\n    commands:\n      - runFlow: sub.yaml\n      \
         - tapOn:\n          fallback:\n            - id: a\n",
    );
    let app = MockApp::new();
    let out = dir.path().join("steps");
    let mut adapter = Adapter::new(&app, dir.path().to_path_buf()).with_debug_output(out.clone());
    adapter.run(&flow).await.expect("run ok");
    assert_eq!(
        (taps_of(&app, "plain"), taps_of(&app, "a")),
        (1, 1),
        "the subflow ran before the chain"
    );
    let chains = adapter.chains_walked().to_vec();
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Hit(Hit {
                layer: 0,
                selector: key("a"),
                pass: 1
            })
        )]
    );
    let steps_with_a_chain: Vec<u64> = std::fs::read_dir(&out)
        .expect("the step records")
        .filter_map(|f| std::fs::read_to_string(f.expect("an entry").path()).ok())
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter(|v| v.get("chainHit").is_some())
        .map(|v| {
            v["index"]
                .as_u64()
                .unwrap_or_else(|| panic!("no index in {v}"))
        })
        .collect();
    assert_eq!(steps_with_a_chain, [1]);
}
