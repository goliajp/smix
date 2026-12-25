use super::a_bound_reaches_the_device::app_seeing;
use super::bound_runner::{
    TOUCH, TREE, android_app_on_with, android_window, count, landed_on, node,
};
use super::plain_runner::Answer;
use serde_json::json;
use smix_driver::chain::{Ended, FIELD};
use smix_mcp::bounded;
use smix_mcp::read_back::ReadBack;
use smix_mcp::tap_report;
use smix_mcp::timeout::TAP_THEN_SCREENSHOT;
use smix_sdk::{Selector, id, target_looked};
use std::time::Duration;

const SHOT: &str = "GET /screenshot";

fn chain() -> Selector {
    Selector::Fallback {
        fallback: vec![id("absent"), id("late")],
    }
}

#[tokio::test]
async fn a_later_layer_is_tapped_and_captured_on_the_third_pass() {
    // each of the first two passes reads the tree once per layer
    let (asked, app) = app_seeing(&[false, false, false, false, true]);
    let sel = chain();
    let look = TAP_THEN_SCREENSHOT.bound(Some(2000), &sel).expect("bound");
    let (outcome, captured, seen) = bounded::tap_then_screenshot(&app, &sel, look)
        .await
        .expect("late arrives on the third pass");

    let methods = asked.methods();
    let actions: Vec<_> = methods
        .iter()
        .map(String::as_str)
        .filter(|method| matches!(*method, TOUCH | SHOT))
        .collect();
    assert_eq!(actions, [TOUCH, SHOT], "{methods:?}");
    assert_eq!(captured.png.as_slice(), b"png-bytes");

    let seen = seen.expect("chain hit");
    let report = tap_report::with_chain(
        tap_report::acted(
            "smix_tap_then_screenshot",
            "tapped",
            &ReadBack::of_touch(&outcome.verdict),
        )
        .expect("an answer"),
        &Ended::Hit(seen.hit),
        target_looked::fields(look.bound(), seen.spent),
    );
    let fields = report.structured_content.expect("structured hit");
    assert_eq!(
        fields[FIELD],
        json!({"layer":1,"selector":"{ id=\"late\" }","pass":3,"outcome":"hit"})
    );
    assert_eq!(fields["lookedOnce"], false);
}

#[tokio::test]
async fn a_zero_bound_chain_miss_returns_data_without_a_touch_or_screenshot() {
    let (asked, app) = app_seeing(&[false]);
    let sel = chain();
    let look = TAP_THEN_SCREENSHOT.bound(Some(0), &sel).expect("bound");
    let error = tokio::time::timeout(
        Duration::from_secs(3),
        bounded::tap_then_screenshot(&app, &sel, look),
    )
    .await
    .expect("the caller's zero bound was used")
    .expect_err("neither layer is there")
    .into_error();

    assert_eq!(
        (
            count(&asked, TREE),
            count(&asked, TOUCH),
            count(&asked, SHOT)
        ),
        (2, 0, 0),
        "{:?}",
        asked.methods()
    );
    assert_eq!(error.message, "all 2 fallback layers missed (looked once)");
    let data = error.data.expect("structured miss");
    assert_eq!(
        data[FIELD],
        json!({"layer":null,"selector":null,"pass":1,"outcome":"missed"})
    );
    assert_eq!(data["lookedOnce"], true);
    assert!(data["lookedMs"].is_u64(), "{data}");
}

/// A pass on a screen without the app is walked again here too, and a walk
/// that ends there says the screen was not read, not that every layer missed.
#[tokio::test(flavor = "multi_thread")]
async fn a_screen_without_the_app_is_looked_at_again_and_is_no_miss() {
    let without = || android_window("system", vec![]);
    let with_late = android_window(
        "application",
        vec![node("button", Some("late"), 20.0, vec![])],
    );
    let shot = || [("/screenshot", Answer::new("200 OK", "png-bytes"))];
    let sel = chain();
    let mut trees = vec![without(); 4];
    trees.push(with_late);
    let (asked, app) = android_app_on_with(trees, landed_on("late"), shot());
    let look = TAP_THEN_SCREENSHOT
        .bound(Some(10_000), &sel)
        .expect("bound");
    let (_, _, seen) = bounded::tap_then_screenshot(&app, &sel, look)
        .await
        .expect("late comes with the app");
    assert_eq!(seen.expect("chain hit").hit.layer, 1);
    assert_eq!((count(&asked, TOUCH), count(&asked, SHOT)), (1, 1));

    let (asked, app) = android_app_on_with(vec![without()], landed_on("late"), shot());
    let look = TAP_THEN_SCREENSHOT.bound(Some(400), &sel).expect("bound");
    let failed = bounded::tap_then_screenshot(&app, &sel, look)
        .await
        .expect_err("the app never came");
    assert_eq!((count(&asked, TOUCH), count(&asked, SHOT)), (0, 0));
    assert!(!failed.said.contains("layers missed"), "{}", failed.said);
    assert!(
        matches!(failed.chain, Some(Ended::Failed { layer: 0, pass, .. }) if pass >= 2),
        "{:?}",
        failed.chain
    );
}
