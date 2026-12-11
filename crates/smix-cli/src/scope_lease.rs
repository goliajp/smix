//! `smix lease acquire | renew | scope`, `status --scope`, `release --scope`,
//! and the check every device command makes against them.
//!
//! The queue's rules are `smix_lease::scope`'s. This is the command line
//! around them: names to devices, waiting, and the words of a refusal.

mod declare;
mod gate;
mod read_back;
mod status;
mod until_arg;

pub(crate) use gate::{gate, refusal};

use crate::outcome::failure::say;
use crate::scope_text::{describe_holder, describe_queue};
use smix_error::Cause;
use smix_lease::scope::{DEFAULT_IDLE_SECS, Granted, Request, ScopeDir, ScopeError};
use std::time::{Duration, Instant};

// a held scope exits with the code of a held device, so a script that
// stops on one stops on the other
use crate::device_in_use::EXIT_CODE as HELD;

/// `smix lease acquire`.
#[derive(clap::Args, Debug)]
pub struct AcquireArgs {
    /// The scope to take.
    #[arg(long)]
    scope: String,
    /// Who is taking it. Device commands carry the same name in
    /// `SMIX_LEASE_HOLDER`.
    #[arg(long)]
    holder: String,
    /// Queue and return when it is this holder's turn, instead of exiting
    /// 7 at once.
    #[arg(long)]
    wait: bool,
    /// With `--wait`, give up after this many milliseconds: exit 7 naming
    /// who holds it and who is ahead.
    #[arg(long = "max-wait-ms", requires = "wait")]
    max_wait_ms: Option<u64>,
    /// When the holder expects to be done, and what it is doing — shown to
    /// whoever waits. `+45m build` (also `+SECS`, `+Nh`) is turned into a
    /// clock time when the hold is granted, so time spent waiting does not
    /// count; anything else is kept as written.
    #[arg(long, value_name = "WHEN")]
    until: Option<String>,
    /// Milliseconds without a device command or `lease renew` from the
    /// holder before the hold is released.
    #[arg(long = "idle-ms", default_value_t = DEFAULT_IDLE_SECS * 1000)]
    idle_ms: u64,
    /// A process whose exit also ends the hold, for a caller that has one
    /// of its own.
    #[arg(long)]
    pid: Option<u32>,
}

fn scopes() -> Result<ScopeDir, crate::CliError> {
    ScopeDir::machine().ok_or_else(|| {
        crate::CliError::host("no home for this machine's scopes: set XDG_DATA_HOME or HOME")
    })
}

use smix_lease::scope::holder_alive as alive;

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

fn fail(e: ScopeError) -> crate::CliError {
    let cause = match &e {
        // a name the caller typed that is not one, or names no scope
        ScopeError::BadName { .. } | ScopeError::Undeclared { .. } | ScopeError::Absent { .. } => {
            Cause::Flow
        }
        // the scopes' files of this machine
        ScopeError::Io { .. } | ScopeError::Malformed { .. } | ScopeError::Unsettled { .. } => {
            Cause::Host
        }
        ScopeError::Unwritable(_) => Cause::Smix,
    };
    crate::CliError::said(cause, e.to_string())
}

/// A scope's file holds a waiter's `until` that the command that queued
/// it checked and that no longer counts: the file was changed by hand.
fn unsettled(why: String) -> crate::CliError {
    crate::CliError::host(why)
}

/// The caller's `--until`, checked before the scope was read.
fn uncounted(why: String) -> crate::CliError {
    crate::CliError::said(Cause::Flow, why)
}

/// Answer the scope verbs of `smix lease`; anything else comes back for
/// the device ledger's verbs.
pub(crate) async fn run(
    action: crate::lease_cmd::LeaseAction,
) -> Result<Result<u8, crate::lease_cmd::LeaseAction>, crate::CliError> {
    use crate::lease_cmd::LeaseAction as A;
    Ok(Ok(match action {
        A::Status {
            scope: Some(name),
            json,
            ..
        } => status::status(&name, json)?,
        A::Release {
            scope: Some(name),
            holder,
            ..
        } => release(&name, holder.as_deref().unwrap_or_default())?,
        A::Acquire(args) => acquire(args).await?,
        A::Renew {
            scope,
            holder,
            until,
        } => renew(&scope, &holder, until.as_deref())?,
        A::Scope {
            name, remove: true, ..
        } => declare::remove(&name)?,
        A::Scope {
            name,
            devices,
            require_holder,
            remove: false,
        } => declare::declare(&name, devices, require_holder)?,
        other => return Ok(Err(other)),
    }))
}

async fn acquire(args: AcquireArgs) -> Result<u8, crate::CliError> {
    if let Some(code) = until_arg::refused(args.until.as_deref(), now()) {
        return Ok(code);
    }
    let dir = scopes()?;
    let pid = match args.pid {
        Some(p) => Some(
            smix_lease::holder::identify_checked(p)
                .map_err(|e| {
                    // the process table of this machine did not answer
                    crate::CliError::host(format!(
                        "--pid {p}: cannot tell whether it is running: {e}"
                    ))
                })?
                // a process the caller named that is not running
                .ok_or_else(|| {
                    crate::CliError::said(Cause::Flow, format!("--pid {p}: no such process"))
                })?,
        ),
        None => None,
    };
    let req = Request {
        holder: args.holder.clone(),
        wait: args.wait,
        idle_secs: args.idle_ms.div_ceil(1000),
        until: args.until.clone(),
        pid,
        asking: smix_lease::store::identify_self(),
    };
    let started = Instant::now();
    let mut said_place = None;
    loop {
        let (granted, scope) = dir
            .update_declared(&args.scope, |s| {
                s.settle(now(), &alive).map_err(unsettled)?;
                Ok::<_, crate::CliError>((s.acquire(&req, now()).map_err(uncounted)?, s.clone()))
            })
            .map_err(fail)??;
        match granted {
            Granted::Held => {
                println!("lease: {} held by {}", args.scope, args.holder);
                read_back::acquired(&dir, &args.scope, &args.holder);
                return Ok(0);
            }
            Granted::Busy => {
                say(
                    Cause::Host,
                    &format!(
                        "lease: {} is held by {}; {} — `--wait` queues for it",
                        args.scope,
                        describe_holder(&scope),
                        describe_queue(&scope)
                    ),
                );
                return Ok(HELD);
            }
            Granted::Queued(place) if !args.wait => {
                say(
                    Cause::Host,
                    &format!(
                        "lease: {} is held by {}; {} is already in its queue, place {place}",
                        args.scope,
                        describe_holder(&scope),
                        args.holder
                    ),
                );
                return Ok(HELD);
            }
            Granted::Queued(place) => {
                if said_place != Some(place) {
                    eprintln!(
                        "lease: waiting for {} — held by {}, place {place} in the queue",
                        args.scope,
                        describe_holder(&scope)
                    );
                    said_place = Some(place);
                }
                if let Some(max) = args.max_wait_ms
                    && started.elapsed() >= Duration::from_millis(max)
                {
                    dir.update(&args.scope, |s| s.give_up(&args.holder, &req.asking))
                        .map_err(fail)?;
                    say(
                        Cause::Host,
                        &format!(
                            "lease: gave up on {} after {max} ms — held by {}; {}",
                            args.scope,
                            describe_holder(&scope),
                            describe_queue(&scope)
                        ),
                    );
                    return Ok(HELD);
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

fn release(name: &str, holder: &str) -> Result<u8, crate::CliError> {
    let dir = scopes()?;
    let was = dir
        .update_declared(name, |s| {
            let was = s.release(holder);
            s.settle(now(), &alive).map(|_| was).map_err(unsettled)
        })
        .map_err(fail)??;
    if was {
        println!("lease: {holder} let go of {name}");
    } else {
        println!("lease: {holder} neither held nor waited for {name}");
    }
    read_back::released(&dir, name, holder);
    Ok(0)
}

fn renew(name: &str, holder: &str, until: Option<&str>) -> Result<u8, crate::CliError> {
    if let Some(code) = until_arg::refused(until, now()) {
        return Ok(code);
    }
    let dir = scopes()?;
    let (held, scope) = dir
        .update_declared(name, |s| {
            s.settle(now(), &alive).map_err(unsettled)?;
            Ok::<_, crate::CliError>((s.renew(holder, until, now()).map_err(uncounted)?, s.clone()))
        })
        .map_err(fail)??;
    match scope.holder.as_ref().filter(|_| held) {
        Some(wrote) => {
            println!("lease: {holder} renewed {name}");
            read_back::renewed(&dir, name, wrote, until.is_some());
            Ok(0)
        }
        None => {
            // the caller renews what it does not hold
            say(
                Cause::Flow,
                &format!(
                    "lease: {holder} does not hold {name}; it is held by {}",
                    describe_holder(&scope)
                ),
            );
            Ok(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fail, uncounted, unsettled};
    use smix_error::Cause;
    use smix_lease::scope::ScopeError;

    /// The failures no command line reaches: a scope that does not turn
    /// into text, a waiter's `until` changed by hand, a `--until` that
    /// passed its check and then did not count.
    #[test]
    fn a_scope_failure_no_command_reaches_is_judged() {
        let text = serde_json::from_str::<serde_json::Value>("{").expect_err("not JSON");
        let said = text.to_string();
        let unwritable = fail(ScopeError::Unwritable(text));
        assert_eq!(
            (unwritable.whose(), unwritable.to_string()),
            (Cause::Smix, said)
        );
        assert_eq!(unsettled("too far ahead".into()).whose(), Cause::Host);
        assert_eq!(uncounted("too far ahead".into()).whose(), Cause::Flow);
    }
}
