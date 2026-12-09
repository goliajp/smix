//! `smix lease acquire | renew | scope`, `status --scope`, `release --scope`,
//! and the check every device command makes against them.
//!
//! The queue's rules are `smix_lease::scope`'s. This is the command line
//! around them: names to devices, waiting, and the words of a refusal.

mod declare;
mod status;
mod until_arg;

use crate::scope_text::{describe_holder, describe_queue};
use smix_lease::scope::{Check, DEFAULT_IDLE_SECS, Granted, Request, ScopeDir};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use smix_lease::scope::HOLDER_ENV;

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

fn scopes() -> Result<ScopeDir, String> {
    ScopeDir::machine()
        .ok_or_else(|| "no home for this machine's scopes: set XDG_DATA_HOME or HOME".to_string())
}

use smix_lease::scope::holder_alive as alive;

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

fn fail(e: String) -> crate::CliError {
    crate::CliError::Other(e)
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
    let dir = scopes().map_err(fail)?;
    let pid = match args.pid {
        Some(p) => Some(
            smix_lease::holder::identify_checked(p)
                .map_err(|e| fail(format!("--pid {p}: cannot tell whether it is running: {e}")))?
                .ok_or_else(|| fail(format!("--pid {p}: no such process")))?,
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
                s.settle(now(), &alive)?;
                Ok::<_, String>((s.acquire(&req, now())?, s.clone()))
            })
            .map_err(fail)?
            .map_err(fail)?;
        match granted {
            Granted::Held => {
                println!("lease: {} held by {}", args.scope, args.holder);
                return Ok(0);
            }
            Granted::Busy => {
                eprintln!(
                    "lease: {} is held by {}; {} — `--wait` queues for it",
                    args.scope,
                    describe_holder(&scope),
                    describe_queue(&scope)
                );
                return Ok(HELD);
            }
            Granted::Queued(place) if !args.wait => {
                eprintln!(
                    "lease: {} is held by {}; {} is already in its queue, place {place}",
                    args.scope,
                    describe_holder(&scope),
                    args.holder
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
                    eprintln!(
                        "lease: gave up on {} after {max} ms — held by {}; {}",
                        args.scope,
                        describe_holder(&scope),
                        describe_queue(&scope)
                    );
                    return Ok(HELD);
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

fn release(name: &str, holder: &str) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    let was = dir
        .update_declared(name, |s| {
            let was = s.release(holder);
            s.settle(now(), &alive).map(|_| was)
        })
        .map_err(fail)?
        .map_err(fail)?;
    if was {
        println!("lease: {holder} let go of {name}");
    } else {
        println!("lease: {holder} neither held nor waited for {name}");
    }
    Ok(0)
}

fn renew(name: &str, holder: &str, until: Option<&str>) -> Result<u8, crate::CliError> {
    if let Some(code) = until_arg::refused(until, now()) {
        return Ok(code);
    }
    let dir = scopes().map_err(fail)?;
    let (held, scope) = dir
        .update_declared(name, |s| {
            s.settle(now(), &alive)?;
            Ok::<_, String>((s.renew(holder, until, now())?, s.clone()))
        })
        .map_err(fail)?
        .map_err(fail)?;
    if held {
        println!("lease: {holder} renewed {name}");
        Ok(0)
    } else {
        eprintln!(
            "lease: {holder} does not hold {name}; it is held by {}",
            describe_holder(&scope)
        );
        Ok(1)
    }
}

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
    eprintln!("error: {why}");
    crate::cmd::run::refused_before_dispatch(cmd, why);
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
