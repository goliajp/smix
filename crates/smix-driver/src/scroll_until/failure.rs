use super::{Last, Looked, ScrollUntil};
use smix_error::FailureCode;
use smix_input::SwipeDirection;
use smix_screen::ScreenFacts;
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use std::time::Duration;

#[allow(
    clippy::too_many_arguments,
    reason = "The failure reports the selector, observed screen, elapsed time and final scroll state"
)] // one failure, built from everything the loop knew
pub(super) fn not_reached(
    selector: &Selector,
    direction: SwipeDirection,
    until: &ScrollUntil,
    swipes: u32,
    spent: Duration,
    looked: Looked,
    last: Last,
    visible: ScreenFacts,
) -> ExpectationFailure {
    let last = match last {
        // In place, and not where the look before found it: the content
        // had not stopped, and a tap into it would be spent stopping it.
        Last::Moving => {
            "it was in view and still moving: the last two looks found it in different places".to_string()
        }
        Last::SeenOnce => {
            "the last look saw it in view once, after the limit, with no time left to look again and see it had stopped"
                .to_string()
        }
        Last::Short(share) => format!(
            "the last look saw {:.0}% of it, and {:.0}% was asked for",
            share * 100.0,
            until.reach.visibility * 100.0
        ),
        Last::NotSeen => "the last look did not see it".to_string(),
    };
    let attempt = if until.timeout.is_zero() {
        "looked once and did not swipe (timeout 0)".to_string()
    } else {
        let each = looked.total.as_secs_f64() / f64::from(looked.count.max(1));
        format!(
            "not reached after {swipes} swipes in {:.1} s (limit {:.1} s; {} looks at the screen, {each:.1} s each)",
            spent.as_secs_f64(),
            until.timeout.as_secs_f64(),
            looked.count,
        )
    };
    let target = crate::miss_target::asked(selector);
    let suggestions =
        smix_selector_resolver::failure::suggestions_for(target.as_ref(), &visible.elements);
    ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: format!(
                "scroll({}, '{}'): {attempt}; {last}",
                describe_selector(selector),
                direction,
            ),
            selector: Some(selector.clone()),
            suggestions,
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }
        .with_screen(visible),
    )
}
