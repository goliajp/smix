//! Waiting until a selector resolves to nothing, the same poll over
//! `find` on either platform.

use crate::Driver;
use smix_error::FailureCode;
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use std::time::Duration;

/// Look with `driver` until `selector` finds nothing or `timeout` has
/// passed.
pub(super) async fn wait<D: Driver + ?Sized>(
    driver: &D,
    selector: &Selector,
    timeout: Duration,
) -> Result<(), ExpectationFailure> {
    let budget = crate::poll::Budget::new(timeout);
    loop {
        let look = budget.look();
        if !driver.find(selector, None).await? {
            return Ok(());
        }
        if budget.spent_by(look) {
            return Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::AssertionFailed),
                message: format!(
                    "wait_for_not_visible: element still visible after {}ms — {}",
                    timeout.as_millis(),
                    smix_selector::describe_selector(selector)
                ),
                selector: Some(selector.clone()),
                ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
            }));
        }
        tokio::time::sleep(budget.pause()).await;
    }
}
