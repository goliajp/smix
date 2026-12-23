//! Reading the tasks until the screen is as asked or has come to rest, and
//! what the last two reads are worth where it is not.

use std::future::Future;
use std::time::{Duration, Instant};

use serde_json::json;
use smix_adb::{AdbClient, Bounds, StackTask, Stacks, split_pair};
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;

use crate::CliError;
use crate::outcome::looked::{self, AtDeadline};

pub(super) const SETTLE_WITHIN: Duration = Duration::from_secs(10);
pub(super) const POLL: Duration = Duration::from_millis(300);

/// What was read last when the time was up, and at the look before it.
#[derive(Debug)]
pub(super) struct LastLooks {
    pub(super) last: Stacks,
    pub(super) previous: Option<Stacks>,
}

impl LastLooks {
    /// What two looks at how the apps share the screen came to.
    pub(super) fn judged(&self, words: impl Fn(AtDeadline<'_, Stacks>) -> String) -> Unverified {
        Unverified::at_the_deadline(
            (&self.last, self.previous.as_ref()),
            Cause::Device,
            arrangement,
            words,
            |a, b| arrangement(a) == arrangement(b),
        )
    }
}

pub(super) fn edges(b: &Bounds) -> [i32; 4] {
    [b.left, b.top, b.right, b.bottom]
}

/// The two apps on the screen and where each is, or that it is not split:
/// what is compared is what is printed.
pub(super) fn arrangement(stacks: &Stacks) -> ReadValue {
    ReadValue::of(match split_pair(stacks) {
        Some((a, b)) => json!({
            "split": true,
            "primary": a.package,
            "secondary": b.package,
            "primaryBounds": edges(&a.bounds),
            "secondaryBounds": edges(&b.bounds),
        }),
        None => json!({ "split": false }),
    })
}

pub(super) fn at(task: &StackTask) -> String {
    let [left, top, right, bottom] = edges(&task.bounds);
    format!("{} at [{left},{top}][{right},{bottom}]", task.package)
}

pub(super) fn in_words(stacks: &Stacks) -> String {
    match split_pair(stacks) {
        Some((a, b)) => format!("{} | {}", at(&a), at(&b)),
        None => "not split".into(),
    }
}

/// Read the tasks until `done` holds; the last two reads when it does not
/// within [`SETTLE_WITHIN`].
pub(super) async fn settle(
    adb: &AdbClient,
    serial: &str,
    done: impl Fn(&Stacks) -> bool,
) -> Result<Result<Stacks, LastLooks>, CliError> {
    settle_within(|| super::stacks(adb, serial), done, SETTLE_WITHIN).await
}

async fn settle_within<Fut>(
    read: impl Fn() -> Fut,
    done: impl Fn(&Stacks) -> bool,
    within: Duration,
) -> Result<Result<Stacks, LastLooks>, CliError>
where
    Fut: Future<Output = Result<Stacks, CliError>>,
{
    let started = Instant::now();
    let mut previous = None;
    loop {
        let last = read().await?;
        if done(&last) {
            return Ok(Ok(last));
        }
        if started.elapsed() >= within {
            return Ok(Err(LastLooks { last, previous }));
        }
        previous = Some(last);
        tokio::time::sleep(POLL).await;
    }
}

/// Read the tasks until two looks in a row read the same, from `last` on:
/// a divider that was let go moves to where the device lets it stop.
pub(super) async fn came_to_rest<Fut>(
    serial: &str,
    mut last: Stacks,
    read: impl Fn() -> Fut,
    within: Duration,
) -> Result<Result<Stacks, Unverified>, CliError>
where
    Fut: Future<Output = Result<Stacks, CliError>>,
{
    let started = Instant::now();
    loop {
        tokio::time::sleep(POLL).await;
        let next = read().await?;
        if arrangement(&next) == arrangement(&last) {
            return Ok(Ok(next));
        }
        if started.elapsed() >= within {
            return Ok(Err(Unverified::still_changing(
                format!(
                    "the divider on {serial} was still moving {}s after the drag: it reads {}",
                    within.as_secs(),
                    looked::at_two_looks(in_words(&last), in_words(&next))
                ),
                arrangement(&last),
                arrangement(&next),
            )));
        }
        last = next;
    }
}

#[cfg(test)]
pub(super) mod tests;
