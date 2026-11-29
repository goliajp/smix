//! `smix lease acquire | renew | scope`, `status --scope`, `release --scope`,
//! and the check every device command makes against them.
//!
//! The queue's rules are `smix_lease::scope`'s. This is the command line
//! around them: names to devices, waiting, and the words of a refusal.

mod status;

use smix_lease::scope::{Check, DEFAULT_IDLE_SECS, Granted, Request, Scope, ScopeDir};
use std::collections::BTreeSet;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use smix_lease::scope::HOLDER_ENV;

/// Held by somebody else, or waited too long: bench-lock's code for the same.
const BUSY: u8 = 75;
/// A refusal, the same code the lifecycle fence uses.
const REFUSED: u8 = 3;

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
    /// 75 at once.
    #[arg(long)]
    wait: bool,
    /// With `--wait`, give up after this many seconds: exit 75 naming who
    /// holds it and who is ahead.
    #[arg(long, value_name = "SECS", requires = "wait")]
    max_wait: Option<u64>,
    /// When the holder expects to be done, and what it is doing — shown to
    /// whoever waits. `+45m build` (also `+SECS`, `+Nh`) is turned into a
    /// clock time when the hold is granted, so time spent waiting does not
    /// count; anything else is kept as written.
    #[arg(long, value_name = "WHEN")]
    until: Option<String>,
    /// Minutes without a device command or `lease renew` from the holder
    /// before the hold is released.
    #[arg(long, value_name = "MINUTES", default_value_t = DEFAULT_IDLE_SECS / 60)]
    idle: u64,
    /// A process whose exit also ends the hold, for a caller that has one
    /// of its own.
    #[arg(long)]
    pid: Option<u32>,
}

fn scopes() -> Result<ScopeDir, String> {
    ScopeDir::machine()
        .ok_or_else(|| "no home for this machine's scopes: set XDG_DATA_HOME or HOME".to_string())
}

fn alive(p: &smix_lease::ProcIdentity) -> bool {
    smix_lease::store::probe(p).identity_matches
}

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

fn fail(e: String) -> crate::CliError {
    crate::CliError::Other(e)
}

use smix_lease::scope::shown;

fn describe_holder(scope: &Scope) -> String {
    match &scope.holder {
        None => "nobody".into(),
        Some(h) => {
            let until = h
                .until
                .as_deref()
                .map(|u| format!(", until {u}"))
                .unwrap_or_default();
            format!("{} (since {}{until})", h.holder, shown(&h.since))
        }
    }
}

fn describe_queue(scope: &Scope) -> String {
    if scope.queue.is_empty() {
        return "nobody waiting".into();
    }
    let names: Vec<String> = scope
        .queue
        .iter()
        .enumerate()
        .map(|(i, w)| format!("{}. {} (since {})", i + 1, w.holder, shown(&w.since)))
        .collect();
    format!("waiting: {}", names.join(", "))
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
        } => remove(&name)?,
        A::Scope {
            name,
            devices,
            require_holder,
            remove: false,
        } => declare(&name, devices, require_holder)?,
        other => return Ok(Err(other)),
    }))
}

async fn acquire(args: AcquireArgs) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    let pid = match args.pid {
        Some(p) => Some(
            smix_lease::store::identify(p)
                .ok_or_else(|| fail(format!("--pid {p}: no such process")))?,
        ),
        None => None,
    };
    let req = Request {
        holder: args.holder.clone(),
        wait: args.wait,
        idle_secs: args.idle * 60,
        until: args.until.clone(),
        pid,
        asking: smix_lease::store::identify_self(),
    };
    let started = Instant::now();
    let mut said_place = None;
    loop {
        let (granted, scope) = dir
            .update_declared(&args.scope, |s| {
                s.settle(now(), &alive);
                (s.acquire(&req, now()), s.clone())
            })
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
                return Ok(BUSY);
            }
            Granted::Queued(place) if !args.wait => {
                eprintln!(
                    "lease: {} is held by {}; {} is already in its queue, place {place}",
                    args.scope,
                    describe_holder(&scope),
                    args.holder
                );
                return Ok(BUSY);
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
                if let Some(max) = args.max_wait
                    && started.elapsed() >= Duration::from_secs(max)
                {
                    dir.update(&args.scope, |s| s.give_up(&args.holder, &req.asking))
                        .map_err(fail)?;
                    eprintln!(
                        "lease: gave up on {} after {max} s — held by {}; {}",
                        args.scope,
                        describe_holder(&scope),
                        describe_queue(&scope)
                    );
                    return Ok(BUSY);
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
            s.settle(now(), &alive);
            was
        })
        .map_err(fail)?;
    if was {
        println!("lease: {holder} let go of {name}");
    } else {
        println!("lease: {holder} neither held nor waited for {name}");
    }
    Ok(0)
}

fn renew(name: &str, holder: &str, until: Option<&str>) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    let (held, scope) = dir
        .update_declared(name, |s| {
            s.settle(now(), &alive);
            (s.renew(holder, until, now()), s.clone())
        })
        .map_err(fail)?;
    if held {
        println!("lease: {holder} renewed {name}");
        Ok(0)
    } else {
        eprintln!(
            "lease: {holder} does not hold {name}; it is held by {}",
            describe_holder(&scope)
        );
        Ok(REFUSED)
    }
}

fn declare(name: &str, devices: Vec<String>, require_holder: bool) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    dir.update(name, |s| {
        s.devices.clone_from(&devices);
        s.require_holder = require_holder;
    })
    .map_err(fail)?;
    println!(
        "lease: {name} covers {}; while nobody holds it, {}",
        devices.join(", "),
        if require_holder {
            "nobody may drive them"
        } else {
            "anyone may drive them"
        }
    );
    Ok(0)
}

fn remove(name: &str) -> Result<u8, crate::CliError> {
    let dir = scopes().map_err(fail)?;
    if let Err(scope) = dir.remove(name, now(), &alive).map_err(fail)? {
        eprintln!(
            "lease: {name} is not removed — held by {}; {}",
            describe_holder(&scope),
            describe_queue(&scope)
        );
        return Ok(REFUSED);
    }
    println!("lease: {name} removed");
    Ok(0)
}

/// The names devices are known by, read against one look at the registry
/// and, when an emulator is asked about, one look at what adb has running.
///
/// A scope lists a dozen devices and each is matched against every
/// target; reading the registry and asking adb (`devices`, then
/// `emu avd name` per running emulator) for each made the check cost
/// more than most commands it guarded.
pub(crate) struct Names {
    view: smix_simctl::registry::MergedRegistry,
    live: std::cell::OnceCell<Vec<(String, String)>>,
    known: std::cell::RefCell<std::collections::HashMap<String, BTreeSet<String>>>,
}

impl Names {
    pub(crate) fn new() -> Self {
        Self {
            view: crate::load_registry(),
            live: std::cell::OnceCell::new(),
            known: Default::default(),
        }
    }

    /// Every name `device` is known by: as written, upper-cased (a UDID),
    /// and through the registry, the UDID, device name and — for an
    /// emulator that is running — the serial it runs as.
    pub(crate) fn of(&self, device: &str) -> BTreeSet<String> {
        if let Some(hit) = self.known.borrow().get(device) {
            return hit.clone();
        }
        let mut ids = BTreeSet::from([device.to_string(), device.to_ascii_uppercase()]);
        if let Some(sim) = self.view.registry.lookup(device) {
            ids.insert(sim.udid.clone());
            ids.insert(sim.udid.to_ascii_uppercase());
            ids.insert(sim.device_name.clone());
            if sim.kind == smix_simctl::registry::DeviceKind::Emulator {
                use smix_simctl::registry::EmulatorAddress;
                let live = self
                    .live
                    .get_or_init(|| smix_adb::AdbClient::new().live_emulators());
                if let EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } =
                    smix_simctl::registry::emulator_address(sim.avd_name(), &sim.udid, live)
                {
                    ids.insert(serial);
                }
            }
        }
        self.known
            .borrow_mut()
            .insert(device.to_owned(), ids.clone());
        ids
    }
}

/// Refuse `cmd` when it acts on a device in a scope somebody else holds.
/// `Some(code)` is the exit code to stop with; `None` lets it run.
pub(crate) fn gate(cmd: &crate::Cmd) -> Option<ExitCode> {
    // nothing to read on a machine with no scopes, which is most of them
    if ScopeDir::machine()?.names().is_empty() {
        return None;
    }
    let _span = smix_timing::span("scope lease gate");
    let devices = crate::command_devices::devices(cmd);
    let me = std::env::var(HOLDER_ENV).ok().filter(|s| !s.is_empty());
    let names = Names::new();
    let ids = |d: &str| names.of(d);
    let targets: BTreeSet<String> = devices.iter().flat_map(|d| ids(d)).collect();
    let check =
        smix_lease::scope::check(&ScopeDir::machine()?, &targets, &ids, me.as_deref(), &alive);
    match check {
        Check::Refused(why) => {
            eprintln!("error: {why}");
            Some(ExitCode::from(REFUSED))
        }
        Check::Uncovered => {
            if let (Some(me), false) = (me, devices.is_empty()) {
                eprintln!("{}", uncovered_note(&me, &devices));
            }
            None
        }
        Check::Covered => None,
    }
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
