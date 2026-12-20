//! What `smix_tap` answers once the touch has gone.

use crate::read_back::ReadBack;
use rmcp::model::{CallToolResult, ContentBlock};
use smix_runner_wire::ReadOutcome;
use smix_sdk::looked::{Platform, ReadOnceAt};
use smix_sdk::{ActOutcome, ScreenAtTouch, Selector};

/// The answer of a tool that changed something: its sentence and whether
/// the change was read back, once as text and once as fields
/// (`ok`, `verified`, `why`) for a client that reads the structured result.
pub fn acted(said: impl AsRef<str>, read: &ReadBack) -> CallToolResult {
    match read.read_outcome() {
        ReadOutcome::Matched | ReadOutcome::Unread | ReadOutcome::Differs => {
            let text = read.text(said.as_ref());
            let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
            result.structured_content = Some(read.fields());
            result
        }
    }
}

/// `result`, answered by [`acted`] from `read`, with `readOnce: true` where
/// `read` is verified and the shared table says `at` answers at its first
/// look on a simulator, the one device this server drives.
pub fn read_once(mut result: CallToolResult, read: &ReadBack, at: ReadOnceAt) -> CallToolResult {
    if read.is_verified()
        && at.says_read_once(Platform::Ios)
        && let Some(serde_json::Value::Object(fields)) = &mut result.structured_content
    {
        fields.insert("readOnce".into(), true.into());
    }
    result
}

/// `result` with how the chain ended and how long it was walked added to its
/// structured fields; `ok`, `verified` and `why` stay.
pub fn with_chain(
    mut result: CallToolResult,
    ended: &smix_driver::chain::Ended,
    looked: serde_json::Map<String, serde_json::Value>,
) -> CallToolResult {
    if let Some(serde_json::Value::Object(fields)) = &mut result.structured_content {
        fields.extend(ended.fields());
        fields.extend(looked);
    }
    result
}

/// What the touch landed on, not just that one was sent. This used to
/// answer `tapped: <selector>` — a claim about the selector, made on the
/// evidence that a touch had been synthesised somewhere, which is the
/// reading a consumer found out the hard way was not the same thing.
///
/// The elements are listed even when the verdict passed: the verdict
/// cannot see an element covered by something else and this list can,
/// and an agent deciding whether to retry or to report upward is exactly
/// who needs to know. A touch aimed at a point says what the screen was
/// doing when it went (`screen`), because a screen still arriving drops
/// the touch and answers nothing. Whether the landing was confirmed is the
/// caller's last line, from [`acted`].
pub fn tapped(sel: &Selector, outcome: &ActOutcome, screen: Option<ScreenAtTouch>) -> String {
    let mut report = format!("tapped: {}", smix_selector::describe_selector(sel));
    if !outcome.observed.is_empty() {
        let at: Vec<String> = outcome
            .in_front()
            .map(|e| {
                if !e.identifier.is_empty() {
                    e.identifier.clone()
                } else if !e.label.is_empty() {
                    format!("{:?}", e.label)
                } else {
                    "<unnamed>".to_string()
                }
            })
            .collect();
        report.push_str(&format!("\nthe tapped point is inside: {}", at.join(" < ")));
    }
    if let Some(caveat) = screen.as_ref().and_then(ScreenAtTouch::caveat) {
        report.push_str(&format!("\n{caveat}"));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn point() -> Selector {
        Selector::Point { nx: 0.5, ny: 0.72 }
    }

    #[test]
    fn a_point_touched_on_a_moving_screen_says_so() {
        let r = tapped(
            &point(),
            &ActOutcome::unjudged(),
            Some(ScreenAtTouch::Moving {
                waited: Duration::from_millis(3000),
            }),
        );
        assert!(r.contains("still moving after 3000 ms"), "{r}");
    }

    #[test]
    fn a_point_touched_on_a_still_screen_adds_nothing_about_the_screen() {
        let r = tapped(
            &point(),
            &ActOutcome::unjudged(),
            Some(ScreenAtTouch::Still {
                waited: Duration::from_millis(400),
            }),
        );
        assert!(!r.contains("screen was"), "{r}");
    }

    /// The structured fields `read_once` leaves of an answer from `read`.
    fn once(read: &ReadBack, at: ReadOnceAt) -> serde_json::Value {
        let said = read_once(acted("x", read), read, at);
        said.structured_content.expect("a structured result")
    }

    #[test]
    fn a_verified_launch_or_stop_on_a_simulator_says_read_once() {
        for at in [ReadOnceAt::McpLaunchApp, ReadOnceAt::SimTerminate] {
            let fields = once(&ReadBack::of_launched_app("x", Ok(true)), at);
            assert_eq!(fields["readOnce"], true, "{at:?}: {fields}");
        }
    }

    #[test]
    fn an_unverified_read_or_one_a_simulator_does_not_make_says_nothing() {
        let fields = once(&ReadBack::unread("x"), ReadOnceAt::McpLaunchApp);
        assert!(fields.get("readOnce").is_none(), "{fields}");
        let read = ReadBack::of_launched_app("x", Ok(true));
        let fields = once(&read, ReadOnceAt::SimLaunchWithRunner);
        assert!(fields.get("readOnce").is_none(), "{fields}");
    }
}
