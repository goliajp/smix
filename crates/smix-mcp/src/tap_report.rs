//! What `smix_tap` answers once the touch has gone.

use crate::read_back::{ReadBack, differs_data};
use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, ContentBlock};
use smix_runner_wire::ReadOutcome;
use smix_sdk::looked::{Platform, ReadOnceAt};
use smix_sdk::{ActOutcome, ScreenAtTouch, Selector};

/// The answer of `verb`, a tool that changed something: its sentence and
/// whether the change was read back, once as text and once as fields
/// (`ok`, `verified`, `why`) for a client that reads the structured result.
/// A reading that differs from what was asked is an error, unless a switch
/// accepted it.
pub fn acted(
    verb: &str,
    said: impl AsRef<str>,
    read: &ReadBack,
) -> Result<CallToolResult, McpError> {
    if read.fails()
        && let Some(why) = read.why()
    {
        return Err(McpError::internal_error(
            format!("{}\n{why}", said.as_ref()),
            differs_data(verb, read),
        ));
    }
    match read.read_outcome() {
        ReadOutcome::Matched | ReadOutcome::Unread | ReadOutcome::Differs => {
            let text = read.text(said.as_ref());
            let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
            result.structured_content = Some(read.fields());
            Ok(result)
        }
    }
}

/// `result`, answered by [`acted`] from `read`, with `readOnce: true` where
/// `read` is verified and the shared table says `at` answers at its first
/// look on `platform`, the one the app drives.
pub fn read_once(
    mut result: CallToolResult,
    read: &ReadBack,
    at: ReadOnceAt,
    platform: Platform,
) -> CallToolResult {
    if read.is_verified()
        && at.says_read_once(platform)
        && let Some(serde_json::Value::Object(fields)) = &mut result.structured_content
    {
        fields.insert("readOnce".into(), true.into());
    }
    result
}

/// `result` with `after`, what a read told, added to its structured fields
/// when it told anything.
pub fn with_after(
    mut result: CallToolResult,
    after: serde_json::Map<String, serde_json::Value>,
) -> CallToolResult {
    if !after.is_empty()
        && let Some(serde_json::Value::Object(fields)) = &mut result.structured_content
    {
        fields.insert("after".into(), after.into());
    }
    result
}

/// `result` of a `smix_use` that let another device go first, with what was
/// read of that device's runner under `released`. A runner that still answers
/// fails the call, as it fails `smix_release`.
pub fn with_released(
    result: Result<CallToolResult, McpError>,
    released: Option<&ReadBack>,
) -> Result<CallToolResult, McpError> {
    let Some(released) = released else {
        return result;
    };
    let mut result = result?;
    if released.fails() {
        let why = released.why().unwrap_or_default();
        return Err(McpError::internal_error(
            format!("the runner released first still answers\n{why}"),
            differs_data("smix_use", released),
        ));
    }
    if let Some(serde_json::Value::Object(fields)) = &mut result.structured_content {
        fields.insert("released".into(), released.fields());
    }
    Ok(result)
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
    fn a_device_let_go_whose_runner_still_answers_fails_the_use_of_the_next() {
        let gone = ReadBack::of_runner(1, false, &smix_capsule::HealthRead::Refused);
        let used = || acted("smix_use", "driving B", &gone);
        let plain = with_released(used(), None).expect("nothing was let go");
        let fields = plain.structured_content.expect("fields");
        assert!(fields.get("released").is_none(), "{fields}");

        let moved = with_released(used(), Some(&gone)).expect("it is gone");
        let fields = moved.structured_content.expect("fields");
        assert_eq!(fields["released"]["verified"], true, "{fields}");

        let there = ReadBack::differs(
            smix_sdk::Cause::Smix,
            smix_runner_wire::ReadValue::flag(true),
            "it answers",
        );
        let e = with_released(used(), Some(&there)).expect_err("it still answers");
        assert!(e.message.contains("still answers"), "{e:?}");
        assert_eq!(e.data.expect("data")["verb"], "smix_use");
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
    fn once(read: &ReadBack, at: ReadOnceAt, on: Platform) -> serde_json::Value {
        let said = read_once(acted("x", "x", read).expect("an answer"), read, at, on);
        said.structured_content.expect("a structured result")
    }

    #[test]
    fn a_verified_launch_or_stop_says_read_once_on_either_platform() {
        for at in [ReadOnceAt::McpLaunchApp, ReadOnceAt::SimTerminate] {
            for on in [Platform::Ios, Platform::Android] {
                let fields = once(&ReadBack::from_verdict(Ok(())), at, on);
                assert_eq!(fields["readOnce"], true, "{at:?} on {on:?}: {fields}");
            }
        }
    }

    #[test]
    fn an_unverified_read_or_one_the_platform_does_not_make_says_nothing() {
        let fields = once(
            &ReadBack::unread("x"),
            ReadOnceAt::McpLaunchApp,
            Platform::Ios,
        );
        assert!(fields.get("readOnce").is_none(), "{fields}");
        let read = ReadBack::from_verdict(Ok(()));
        let fields = once(&read, ReadOnceAt::WindowSize, Platform::Ios);
        assert!(fields.get("readOnce").is_none(), "{fields}");
        let fields = once(&read, ReadOnceAt::WindowSize, Platform::Android);
        assert_eq!(fields["readOnce"], true, "WindowSize on Android: {fields}");
        let fields = once(&read, ReadOnceAt::PressKeyFocus, Platform::Android);
        assert!(fields.get("readOnce").is_none(), "{fields}");
    }

    fn flag(read: bool) -> smix_runner_wire::ReadValue {
        smix_runner_wire::ReadValue::flag(read)
    }

    #[test]
    fn a_reading_that_differs_is_an_error_with_the_value_read() {
        let read = ReadBack::differs(smix_sdk::Cause::Host, flag(true), "a runner still answers");
        let error = acted("smix_release", "released", &read).expect_err("a differing read fails");
        assert_eq!(error.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
        assert_eq!(error.message, "released\na runner still answers");
        let data = error.data.expect("data");
        let keys: Vec<&str> = data
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            ["cause", "ok", "read", "readOutcome", "verb", "why"],
            "{data}"
        );
        assert_eq!(data["ok"], false, "{data}");
        assert_eq!(data["cause"], "host", "{data}");
        assert_eq!(data["readOutcome"], "differs", "{data}");
        assert_eq!(data["verb"], "smix_release", "{data}");
        assert_eq!(data["read"], true, "{data}");
        assert_eq!(data["why"], "a runner still answers", "{data}");
    }

    #[test]
    fn a_reading_a_switch_accepted_answers_with_what_was_read_and_the_switch() {
        let read = ReadBack::from(smix_sdk::looked::Unverified::differs_allowed_by(
            "SMIX_TAP_HIT_MISMATCH=warn",
            smix_sdk::Cause::App,
            flag(false),
            "the touch missed",
        ));
        let result = acted("smix_tap", "tapped", &read).expect("an answer");
        let fields = result.structured_content.expect("fields");
        assert_eq!(fields["ok"], true, "{fields}");
        assert_eq!(fields["verified"], false, "{fields}");
        assert_eq!(fields["readOutcome"], "differs", "{fields}");
        assert_eq!(fields["read"], false, "{fields}");
        assert_eq!(
            fields["allowedBy"], "SMIX_TAP_HIT_MISMATCH=warn",
            "{fields}"
        );
        assert!(fields.get("lastReads").is_none(), "{fields}");
    }

    #[test]
    fn an_unread_answers_unverified_and_only_a_reading_still_changing_has_last_reads() {
        let fields = acted("smix_stop_app", "stopped", &ReadBack::unread("not read"))
            .expect("an answer")
            .structured_content
            .expect("fields");
        assert_eq!(fields["ok"], true, "{fields}");
        assert_eq!(fields["verified"], false, "{fields}");
        assert_eq!(fields["readOutcome"], "unread", "{fields}");
        for key in ["read", "allowedBy", "lastReads"] {
            assert!(fields.get(key).is_none(), "{key}: {fields}");
        }
        let changing = ReadBack::from(smix_sdk::looked::Unverified::still_changing(
            "still changing",
            flag(true),
            flag(false),
        ));
        let fields = acted("smix_stop_app", "stopped", &changing)
            .expect("an answer")
            .structured_content
            .expect("fields");
        assert_eq!(fields["readOutcome"], "unread", "{fields}");
        assert_eq!(
            fields["lastReads"],
            serde_json::json!([true, false]),
            "{fields}"
        );
        assert!(fields.get("read").is_none(), "{fields}");
    }
}
