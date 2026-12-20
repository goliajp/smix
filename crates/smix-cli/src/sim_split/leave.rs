//! `smix sim split --exit`: back to one app filling the screen.

use smix_adb::{AdbClient, StackTask, Stacks, split_pair};

use super::result::{self, Said};
use super::settle::{LastLooks, arrangement, at, edges, in_words, settle};
use super::{share, stacks};
use crate::CliError;
use crate::outcome::Verified;
use crate::outcome::looked::{self, AtDeadline};
use serde_json::json;
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;

pub(super) async fn leave(
    adb: &AdbClient,
    serial: &str,
    keep: Option<&str>,
) -> Result<Said, CliError> {
    let split = stacks(adb, serial).await?;
    let (a, b) = split_pair(&split)
        .ok_or_else(|| CliError::said(Cause::Device, format!("{serial} is not in split screen")))?;
    let before = result::split(
        &a.package,
        &b.package,
        share(&a.bounds, &split.screen.unwrap_or(a.bounds)),
    );
    let kept: StackTask = match keep {
        None => a,
        Some(pkg) if a.package == pkg => a,
        Some(pkg) if b.package == pkg => b,
        Some(pkg) => {
            // the caller named an app to keep that is not one of the two
            return Err(CliError::said(
                Cause::Flow,
                format!(
                    "{pkg} is not one of the two apps split on {serial} ({} | {})",
                    a.package, b.package
                ),
            ));
        }
    };
    adb.exit_split_screen(serial, kept.task_id)
        .await
        .map_err(CliError::adb)?;
    let filled = |s: &Stacks| {
        split_pair(s).is_none()
            && kept_task(s, kept.task_id).is_some_and(|t| t.visible && Some(t.bounds) == s.screen)
    };
    let pkg = &kept.package;
    let stacks = match settle(adb, serial, filled).await? {
        Ok(stacks) => stacks,
        Err(looks) => {
            println!("split on {serial}: was asked to end with {pkg} filling the screen");
            return Ok(Said::not_split(
                before,
                not_filled(serial, (kept.task_id, pkg), &looks),
            ));
        }
    };
    println!("split ended on {serial}: {pkg} fills the screen");
    Ok(Said {
        before,
        after: Some(result::filled_by(pkg)),
        verified: Verified::read_as_asked(&stacks),
    })
}

fn kept_task(stacks: &Stacks, id: u32) -> Option<&StackTask> {
    stacks.tasks.iter().find(|t| t.task_id == id)
}

/// The split that still stands, or how the kept app sits without one.
fn split_or_kept(stacks: &Stacks, (id, pkg): (u32, &str)) -> ReadValue {
    if split_pair(stacks).is_some() {
        return arrangement(stacks);
    }
    let kept = kept_task(stacks, id);
    ReadValue::of(json!({
        "split": false,
        "app": pkg,
        "visible": kept.is_some_and(|t| t.visible),
        "bounds": kept.map(|t| edges(&t.bounds)),
    }))
}

/// What stands in the way of the kept app filling the screen: two apps
/// still sharing it, or the kept one alone and not over all of it.
fn not_filled(serial: &str, (id, pkg): (u32, &str), looks: &LastLooks) -> Unverified {
    let value = |stacks: &Stacks| split_or_kept(stacks, (id, pkg));
    let words = |stacks: &Stacks| match (split_pair(stacks), kept_task(stacks, id)) {
        (Some(_), _) => format!("still split ({})", in_words(stacks)),
        (None, None) => format!("not split, with no task of {pkg}"),
        (None, Some(t)) if !t.visible => format!("not split, with {} and not visible", at(t)),
        (None, Some(t)) => format!("not split, with {} and not over the whole screen", at(t)),
    };
    Unverified::at_the_deadline(
        (&looks.last, looks.previous.as_ref()),
        Cause::Device,
        value,
        |at| {
            let read = match at {
                AtDeadline::Same | AtDeadline::OneLook => words(&looks.last),
                AtDeadline::Changed(older) => {
                    looked::at_two_looks(words(older), words(&looks.last))
                }
            };
            format!("{pkg} does not fill the screen of {serial}: it is {read}")
        },
        |a, b| value(a) == value(b),
    )
}

#[cfg(test)]
mod tests;
