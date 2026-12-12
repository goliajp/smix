//! A point in a flow's chain is the last resort: touched only when the bound
//! is spent with no other layer there, and at once when it is the only layer.

use super::chain_walk::{absent, key, run, taps_of};
use super::{MockApp, MockCall, Selector};
use smix_driver::chain::{Ended, Hit};
use std::time::{Duration, Instant};

const A_POINT: &str =
    "appId: x\n---\n- tapOn:\n    fallback:\n      - id: a\n      - point: \"50%,50%\"\n";

fn coordinate_taps(app: &MockApp) -> usize {
    app.calls()
        .iter()
        .filter(|c| matches!(c, MockCall::TapAtCoord(..)))
        .count()
}

fn point_hit(layer: usize, pass: u32) -> Ended {
    Ended::Hit(Hit {
        layer,
        selector: smix_sdk::describe_selector(&Selector::Point { nx: 0.5, ny: 0.5 }),
        pass,
    })
}

#[tokio::test]
async fn a_layer_there_on_the_third_pass_is_tapped_and_the_point_is_not() {
    let app = MockApp::new().with_tap_failure_n_times(
        &key("a"),
        smix_sdk::FailureCode::ElementNotFound,
        2,
    );
    let (r, chains) = run(&app, A_POINT, None).await;
    r.expect("run ok");
    assert_eq!(coordinate_taps(&app), 0);
    assert_eq!(taps_of(&app, "a"), 3);
    assert_eq!(
        chains,
        vec![(
            1,
            Ended::Hit(Hit {
                layer: 0,
                selector: key("a"),
                pass: 3
            })
        )]
    );
}

#[tokio::test]
async fn with_a_zero_bound_the_point_is_touched_after_one_pass() {
    let app = absent(MockApp::new(), "a");
    let (r, chains) = run(&app, A_POINT, Some(Duration::ZERO)).await;
    r.expect("run ok");
    assert_eq!((taps_of(&app, "a"), coordinate_taps(&app)), (1, 1));
    assert_eq!(chains, vec![(1, point_hit(1, 1))]);
}

#[tokio::test]
async fn the_point_is_touched_once_the_whole_bound_is_spent() {
    let bound = Duration::from_millis(400);
    let began = Instant::now();
    let app = absent(MockApp::new(), "a");
    let (r, chains) = run(&app, A_POINT, Some(bound)).await;
    r.expect("run ok");
    assert!(began.elapsed() >= bound, "{:?}", began.elapsed());
    assert_eq!(coordinate_taps(&app), 1);
    let looks = taps_of(&app, "a");
    assert!(looks > 1, "a looked at {looks} times");
    assert_eq!(
        chains,
        vec![(1, point_hit(1, u32::try_from(looks).unwrap()))]
    );
}

#[tokio::test]
async fn a_chain_that_is_one_point_is_touched_at_once() {
    let began = Instant::now();
    let app = MockApp::new();
    let yaml = "appId: x\n---\n- tapOn:\n    fallback:\n      - point: \"50%,50%\"\n";
    let (r, chains) = run(&app, yaml, None).await;
    r.expect("run ok");
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "{:?}",
        began.elapsed()
    );
    let taps = app
        .calls()
        .iter()
        .filter(|c| matches!(c, MockCall::Tap(_)))
        .count();
    assert_eq!((coordinate_taps(&app), taps), (1, 0));
    assert_eq!(chains, vec![(1, point_hit(0, 1))]);
}
