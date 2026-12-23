use super::a_bound_reaches_the_device::app_seeing;
use super::bound_runner::{TOUCH, TREE, count};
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
