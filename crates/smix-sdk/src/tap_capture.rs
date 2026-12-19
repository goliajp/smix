use super::*;
use smix_driver::{Platform, bring_up};

/// Tap, then take one frame — the one implementation of that order.
///
/// A free function rather than a method because the two surfaces that
/// need it reach different things: the MCP server holds an [`App`], and
/// the CLI's `tap` holds a bare driver. Written twice, the copies drift,
/// and what drifts first is the ordering — which is the entire point.
///
/// The frame comes from the runner on both platforms — the hand that
/// tapped. A driver with no runner at all, and a runner too old to
/// serve the route, are each a named failure rather than a frame taken
/// by some other hand: a picture of the screen from a different process
/// arriving under the same field is how a caller ends up comparing two
/// things it believes are one (§9 #1 ③).
pub async fn tap_then_capture_with(
    driver: &dyn smix_driver::Driver,
    selector: &Selector,
    look_for: std::time::Duration,
) -> Result<(ActOutcome, CapturedAfterTap), ExpectationFailure> {
    // Tap first, and let a failed tap end it here. A frame taken after a
    // tap that did not land is the most misleading thing in this kind of
    // debugging: it looks like evidence, and it is a picture of the
    // screen nothing happened on.
    let outcome = driver.tap_for(selector, None, look_for).await?;
    let tapped_at = std::time::Instant::now();
    let runner = driver.runner_client().ok_or_else(|| {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "tap-then-capture: this driver has no runner, so there is \
                      nothing here that can photograph the screen it just touched"
                .into(),
            ..FailureInit::caused_by(smix_error::Cause::Flow)
        })
    })?;
    let png = runner.screenshot().await.map_err(|e| {
        if screenshot_route_absent(&e) {
            return ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!(
                    "tap-then-capture: the tap landed and the runner answered \
                     `{e}`. That runner predates the /screenshot route."
                ),
                hint: Some(format!(
                    "bring up the runner this smix ships: {}",
                    match driver.platform() {
                        Platform::Ios => bring_up::REPLACE_RUNNER_IOS,
                        Platform::Android => bring_up::REPLACE_RUNNER_ANDROID,
                    }
                )),
                ..FailureInit::caused_by(smix_driver::transport_cause(&e))
            });
        }
        smix_driver::transport_to_failure(e)
    })?;
    Ok((
        outcome,
        CapturedAfterTap {
            png,
            via: "runner",
            gap_ms: u64::try_from(tapped_at.elapsed().as_millis()).unwrap_or(u64::MAX),
        },
    ))
}

/// Whether this failure means the runner has no `/screenshot` at all.
///
/// Not the same question as "the screenshot failed", and the two must
/// not share an answer: a 503 is the runner saying it captured nothing,
/// which is a device to look at, while a 404 or a 501 is a runner from
/// before the route existed, which is a reinstall. Telling someone with
/// a black screen to reinstall the runner sends them to the wrong half
/// of the problem.
pub(crate) fn screenshot_route_absent(err: &smix_runner_client::RunnerTransportError) -> bool {
    matches!(
        err,
        smix_runner_client::RunnerTransportError::NonSuccessStatus { endpoint, status, .. }
            if endpoint == "/screenshot" && matches!(status, 404 | 501)
    )
}
