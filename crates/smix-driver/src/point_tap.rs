//! Shared runner reads and dispatch for touches at normalized coordinates.
use crate::{ScreenAtTouch, phases, point_settle, settle};
use smix_runner_client::{HttpRunnerClient, RunnerTransportError};
use smix_runner_wire::TapAtCoordResult;
use smix_screen::A11yNode;
use smix_selector_resolver::failure::ExpectationFailure;

pub(crate) async fn wait<F: Future<Output = Result<A11yNode, ExpectationFailure>>>(
    runner: &HttpRunnerClient,
    point: (f64, f64),
    read: impl FnMut() -> F,
    policy: settle::Settle,
) -> Result<ScreenAtTouch, ExpectationFailure> {
    phases::time(
        "settle",
        point_settle::before_point_touch(
            point.0,
            point.1,
            read,
            || async { runner.screenshot().await.ok() },
            settle::POLL,
            policy,
        ),
    )
    .await
}

pub(crate) async fn tap<F, X>(
    runner: &HttpRunnerClient,
    point: (f64, f64),
    read: impl FnMut() -> F,
    policy: settle::Settle,
    failure: impl FnOnce(RunnerTransportError) -> X,
) -> Result<(ScreenAtTouch, TapAtCoordResult), ExpectationFailure>
where
    F: Future<Output = Result<A11yNode, ExpectationFailure>>,
    X: Future<Output = ExpectationFailure>,
{
    let screen = wait(runner, point, read, policy).await?;
    match runner.tap_at_norm_coord(point.0, point.1).await {
        Ok(hit) => Ok((screen, hit)),
        Err(e) => Err(failure(e).await),
    }
}
