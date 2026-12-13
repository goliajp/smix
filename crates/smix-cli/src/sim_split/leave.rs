//! `smix sim split --exit`: back to one app filling the screen.

use smix_adb::{AdbClient, StackTask, Stacks, split_pair};

use super::result::{self, Said};
use super::{settle, share, stacks};
use crate::CliError;
use crate::outcome::Verified;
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
            && s.tasks
                .iter()
                .any(|t| t.task_id == kept.task_id && t.visible && Some(t.bounds) == s.screen)
    };
    let pkg = &kept.package;
    let Some(stacks) = settle(adb, serial, filled).await? else {
        println!("split on {serial}: was asked to end with {pkg} filling the screen");
        return Ok(Said::not_split(before, still_split(serial, pkg)));
    };
    println!("split ended on {serial}: {pkg} fills the screen");
    Ok(Said {
        before,
        after: Some(result::filled_by(pkg)),
        verified: Verified::read_as_asked(&stacks),
    })
}

fn still_split(serial: &str, pkg: &str) -> Unverified {
    Unverified::differs(
        Cause::Device,
        ReadValue::flag(true),
        format!("{serial} is still split, {pkg} not filling it"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failing_to_leave_split_keeps_that_the_screen_is_split() {
        let cases = [(still_split("serial", "app.a"), ReadValue::flag(true))];
        let mut checked = 0;
        for (not, read) in cases {
            assert_eq!(not.read(), Some(&read), "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 1);
    }
}
