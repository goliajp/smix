//! The check every device command makes against the scopes: one that acts
//! on a device in a scope somebody else holds is refused.

use super::{HELD, alive};
use smix_lease::scope::{Check, HOLDER_ENV, ScopeDir};
use std::process::ExitCode;

/// Refuse `cmd` when it acts on a device in a scope somebody else holds.
/// `Some(code)` is the exit code to stop with; `None` lets it run.
pub(crate) fn gate(cmd: &crate::Cmd) -> Option<ExitCode> {
    // nothing to read on a machine with no scopes, which is most of them;
    // a directory that cannot be listed is refused by the check below
    if ScopeDir::machine()?.names().is_ok_and(|n| n.is_empty()) {
        return None;
    }
    let _span = smix_timing::span("scope lease gate");
    let devices = match crate::command_devices::devices(cmd) {
        Ok(d) => d,
        Err(why) => {
            let why = format!(
                "which device this command acts on could not be read ({why}), so whether \
                 a scope covers it cannot be told; nothing was run"
            );
            return Some(refused(cmd, &why, 1));
        }
    };
    let me = std::env::var(HOLDER_ENV).ok().filter(|s| !s.is_empty());
    match check(&devices, me.as_deref())? {
        Check::Refused(why) => Some(refused(cmd, &why, HELD)),
        Check::Uncovered => {
            if let (Some(me), false) = (me, devices.is_empty()) {
                eprintln!("{}", uncovered_note(&me, &devices));
            }
            None
        }
        Check::Covered => None,
    }
}

fn refused(cmd: &crate::Cmd, why: &str, code: u8) -> ExitCode {
    crate::cmd::run::refused_before_dispatch(cmd, why);
    // a scope somebody else holds, or a list of devices that did not read:
    // both are the state of this machine
    crate::outcome::failure::say(smix_error::Cause::Host, &format!("error: {why}"));
    ExitCode::from(code)
}

/// Why a command on `devices` would be refused for a scope somebody else
/// holds, under this process's `SMIX_LEASE_HOLDER`; `None` when it would run.
pub(crate) fn refusal(devices: &[String]) -> Option<String> {
    let me = std::env::var(HOLDER_ENV).ok().filter(|s| !s.is_empty());
    match check(devices, me.as_deref())? {
        Check::Refused(why) => Some(why),
        Check::Uncovered | Check::Covered => None,
    }
}

fn check(devices: &[String], me: Option<&str>) -> Option<Check> {
    let dir = ScopeDir::machine()?;
    if dir.names().is_ok_and(|n| n.is_empty()) {
        return None;
    }
    let names = crate::host::host().scope_names(devices.iter().map(String::as_str));
    let ids = |d: &str| names.of(d);
    Some(smix_lease::scope::check(
        &dir,
        &names.targets,
        &ids,
        me,
        &alive,
    ))
}

/// Said when a holder drives a device no scope covers: the command runs,
/// but it renews nothing and keeps nobody else off the device.
fn uncovered_note(me: &str, devices: &[String]) -> String {
    format!(
        "note: {HOLDER_ENV}={me}, but no scope covers {}: this command does not renew \
         {me}'s scope, and a scope released to someone else does not keep them off it. \
         Add it to the scope: smix lease scope <name> --device … (declaring replaces \
         the device list and --require-holder, so give every device again)",
        devices.join(", ")
    )
}
