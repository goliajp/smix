//! What an `/input-text` request is timed by: the budget it carries, and
//! how long the host waits for its answer.

use std::time::Duration;

use smix_runner_wire::typed::{Tapped, TypedAsk};

use crate::paced_fill::ReadBounds;
use crate::typed_answer::AskKeys;
use crate::{REQUEST_TIMEOUT, RunnerTransportError};

/// What each character adds to the budget: about twice the slowest rate
/// measured on an idle-enough emulator, for a machine under load.
const PER_CHARACTER: Duration = Duration::from_millis(250);

/// Kept past the budget for the answer: the runner checks the budget
/// before each `input text` it sends, so one already under way can
/// still be finishing when the budget runs out.
pub(crate) const ANSWER_MARGIN: Duration = Duration::from_secs(15);

/// The budget sent to the runner as `budgetMs` for typing `text`: the
/// plain wait, `focus_bound` (zero unless the request names what was
/// tapped), every character, then `read_bound` for the reads after the keys.
///
/// Counted in characters (code points), which is what the runner cuts
/// its chunks by.
fn input_text_budget(text: &str, read_bound: Duration, focus_bound: Duration) -> Duration {
    let characters = u32::try_from(text.chars().count()).unwrap_or(u32::MAX);
    REQUEST_TIMEOUT
        .saturating_add(focus_bound)
        .saturating_add(PER_CHARACTER.saturating_mul(characters))
        .saturating_add(read_bound)
}

/// The budget one `/input-text` request carries, and how long the host
/// waits for its answer.
#[derive(Debug, PartialEq)]
pub(crate) struct Timed {
    pub(crate) budget: Duration,
    pub(crate) wait: Duration,
}

/// What typing `text` is timed by; refused when no runner would let one
/// request run that long.
pub(crate) fn timed(
    text: &str,
    bounds: &ReadBounds,
    focus_bound: Duration,
) -> Result<Timed, RunnerTransportError> {
    let budget = input_text_budget(text, bounds.read, focus_bound);
    let wait = crate::route_limits::wait_for_request("/input-text", budget, false)?;
    Ok(Timed { budget, wait })
}

/// Whether `text` fits in one `/input-text` request: the error that request
/// is refused with before it is sent, for a caller that empties the field
/// first and must know before the clear goes out.
///
/// `tapped` is what [`crate::HttpRunnerClient::input_text`] will be given;
/// the calls that name a box, and the ones that set the text, wait no longer
/// for a tapped field, so for those it is `None`.
pub fn input_text_fits(
    text: &str,
    bounds: &ReadBounds,
    tapped: Option<&Tapped>,
) -> Result<(), RunnerTransportError> {
    let focus = AskKeys::of(&TypedAsk::default(), tapped, bounds.focus).focus_bound();
    timed(text, bounds, focus).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: Duration = Duration::from_millis(crate::route_limits::TYPED_READ_BOUND_MS);
    const FOCUS: Duration = Duration::from_millis(crate::route_limits::ANDROID_FOCUS_SETTLE_MS);

    #[test]
    fn an_empty_text_gets_the_plain_request_timeout_and_the_reads() {
        assert_eq!(
            input_text_budget("", READ, Duration::ZERO),
            REQUEST_TIMEOUT + READ
        );
        assert_eq!(
            input_text_budget("", READ, FOCUS) - input_text_budget("", READ, Duration::ZERO),
            FOCUS
        );
    }

    #[test]
    fn the_budget_grows_with_every_character() {
        // 120 characters took 11–15 s on an emulator at load 9; the old
        // flat 15 s cut them off.
        let budget = input_text_budget(&"x".repeat(120), READ, Duration::ZERO);
        assert_eq!(budget, REQUEST_TIMEOUT + PER_CHARACTER * 120 + READ);
        assert!(budget >= Duration::from_secs(40), "{budget:?}");
    }

    #[test]
    fn characters_are_counted_not_bytes() {
        // four two-byte characters and one four-byte one
        assert_eq!(
            input_text_budget("éééé😀", READ, FOCUS),
            input_text_budget("abcde", READ, FOCUS)
        );
    }

    #[test]
    fn the_host_waits_past_the_budget_it_sends() {
        use crate::route_limits::{ANDROID_LOOK_MS, XCUI_STALL_MS};
        let text = "x".repeat(120);
        let sent = timed(&text, &ReadBounds::OF_THE_TABLE, FOCUS).expect("fits");
        let without_tap = timed(&text, &ReadBounds::OF_THE_TABLE, Duration::ZERO).expect("fits");
        assert_eq!(sent.budget - without_tap.budget, FOCUS);
        assert_eq!(sent.wait - without_tap.wait, FOCUS);
        assert_eq!(sent.budget, input_text_budget(&text, READ, FOCUS));
        // the slower runner's extra over the budget: iOS's one stall, or
        // Android's one look past each of its three polls
        let extra = Duration::from_millis(XCUI_STALL_MS.max(3 * ANDROID_LOOK_MS));
        assert_eq!(sent.wait, sent.budget + extra + ANSWER_MARGIN);
    }
}
