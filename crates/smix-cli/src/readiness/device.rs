//! Doctor's `device` check: is there a simulator to register and drive.

use super::{Check, Status};

/// The check for how many simulators are `available`, or why simctl did not
/// list them; and with a check that stands in the way, the command to run
/// next and what it gets.
pub(super) fn check(
    available: &Result<usize, String>,
) -> (Check, Option<(&'static str, &'static str)>) {
    let (status, detail, next) = match available {
        Ok(0) => (
            Status::Blocked,
            "no available simulator — a runtime is installed but no device uses it".to_string(),
            Some((
                "xcrun simctl create smix-dev 'iPhone 17 Pro' <runtime-id>",
                "creates a simulator for smix to register and drive",
            )),
        ),
        Ok(n) => (Status::Ok, format!("{n} simulators available"), None),
        Err(why) => (
            Status::Skipped,
            format!("which simulators there are was not read: simctl could not list them: {why}"),
            Some((
                "xcrun simctl list devices",
                "lists the simulators, or says why simctl cannot",
            )),
        ),
    };
    let id = "device";
    (Check { id, status, detail }, next)
}
