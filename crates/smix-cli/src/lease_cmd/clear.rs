//! `smix lease clear`: a person takes away what this machine has recorded
//! for a device, once nothing the record names still runs.

use super::*;
use crate::outcome::failure;
use crate::running_devices::{Running, Runs};
use smix_error::Cause;
use smix_lease::holder::{device_flag, probe_checked};
use smix_lease::{Lease, ProcIdentity, Resource, Row};
use smix_simctl::registry::DeviceKind;

/// Why a row stays, and the exit code that says so.
struct Stays(u8, String);

fn stays(why: String) -> Stays {
    Stays(HELD, why)
}

pub(super) async fn clear(leases: &LeaseDir, device: &str) -> Result<u8, crate::CliError> {
    let id = named(device)?;
    let path = store::lease_path(leases, &id).map_err(to_cli_error)?;
    let lease = match store::read(leases, &id) {
        Ok(Some(lease)) => lease,
        Ok(None) => {
            println!("nothing is recorded for {id}");
            read_back::cleared(leases, &id, None);
            return Ok(0);
        }
        Err(store::LeaseError::Malformed { .. }) => {
            let kept = store::set_aside(leases, &id).map_err(to_cli_error)?;
            println!(
                "{id}: {} did not parse and is now {}",
                path.display(),
                kept.display()
            );
            read_back::set_aside(&id, &path, &kept);
            return Ok(0);
        }
        Err(e) => return Err(to_cli_error(e)),
    };
    // as it is in the file, with what this smix has no name for
    let removed: serde_json::Value = std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()))
        .map_err(|e| crate::CliError::host(format!("{}: {e}", path.display())))?;
    if let Err(Stays(code, why)) = may_go(leases, &id, &lease).await {
        failure::say(Cause::Host, &format!("error: {why}"));
        return Ok(code);
    }
    // whole, with the rows this smix has no name for
    if store::read(leases, &id).map_err(to_cli_error)?.as_ref() != Some(&lease) {
        let why = format!(
            "{id}'s record was written again while this command looked at it; nothing was cleared"
        );
        failure::say(Cause::Host, &format!("error: {why}"));
        return Ok(1);
    }
    smix_capsule::runner::forget_device(leases, &id).map_err(to_cli_error)?;
    println!("{id}: cleared. What was recorded:\n{removed:#}");
    read_back::cleared(leases, &id, Some(removed));
    Ok(0)
}

/// The id the ledger of `device` is kept under. Unlike every command that
/// drives, one nobody registered is taken as it is: its row is what this
/// command is for.
fn named(device: &str) -> Result<String, crate::CliError> {
    let books = crate::load_registry();
    match books.registry.lookup(device) {
        Some(sim) if sim.matches_id(device) => Ok(sim.udid.clone()),
        Some(_) => crate::resolve_device(device),
        None if smix_simctl::registry::is_udid(device) => Ok(device.to_ascii_uppercase()),
        None => Ok(device.to_string()),
    }
}

async fn may_go(leases: &LeaseDir, id: &str, lease: &Lease) -> Result<(), Stays> {
    if let Some(why) = crate::scope_lease::refusal(&[id.to_string()]) {
        return Err(stays(why));
    }
    let holder = &lease.holder;
    let at = device_flag(id);
    if alive(id, "its holder", holder)? {
        return Err(stays(format!(
            "{id} is held by pid {} ({}), which is still running; nothing was cleared. \
             `smix lease status {at}` shows what it has open",
            holder.pid,
            store::redacted(&holder.cmd)
        )));
    }
    let running = Running::listed().await;
    let kind = running.kind(id);
    let mut still = Vec::new();
    for row in &lease.resources {
        let Some((what, proc)) = process_in(id, row)? else {
            continue;
        };
        if alive(id, &what, &proc)? {
            still.push((row, format!("{what}, pid {}, is still running", proc.pid)));
        }
    }
    if !still.is_empty() {
        let rows: Vec<&Row> = still.iter().map(|(row, _)| *row).collect();
        let said: Vec<String> = still.iter().map(|(_, said)| said.clone()).collect();
        return Err(stays(format!(
            "{id}: {}; nothing was cleared. {}",
            said.join("; "),
            who_ends(&rows, kind, &at)
        )));
    }
    if kind == Some(DeviceKind::Emulator) && booted_one_that_quit(leases, id) {
        // a run may have written its rows since, on the one there now
        let mut rest = lease.clone();
        rest.resources
            .retain(|row| row.known() != Some(&Resource::Booted { by_us: true }));
        let another = smix_capsule::emulator_process::another_avd(id, leases).map_err(|why| {
            Stays(
                1,
                format!("which emulator {id} is was not read: {why}; nothing was cleared"),
            )
        })?;
        return about_a_running_device(id, &rest, kind, &running, &at, another.is_some());
    }
    about_a_running_device(id, lease, kind, &running, &at, false)
}

/// Whether `proc` is still the process recorded. A process table that does
/// not answer keeps the row.
fn alive(id: &str, what: &str, proc: &ProcIdentity) -> Result<bool, Stays> {
    probe_checked(proc)
        .map(|probe| probe.identity_matches)
        .map_err(|e| {
            Stays(
                1,
                format!(
                    "whether {what} (pid {}) on {id} still runs could not be read: {}; \
                     nothing was cleared",
                    proc.pid, e.0
                ),
            )
        })
}

/// The process a row names and what it is, also in a row a newer smix wrote:
/// one that names its process in a way this smix does not read stays.
fn process_in(id: &str, row: &Row) -> Result<Option<(String, ProcIdentity)>, Stays> {
    let r = match row {
        Row::Known(r) => r,
        Row::Unnamed(v) => {
            let Some(proc) = v.get("proc").filter(|proc| !proc.is_null()) else {
                return Ok(None);
            };
            let what = format!(
                "the process of its `{}` row",
                row.unnamed_kind().unwrap_or_default()
            );
            return match serde_json::from_value(proc.clone()) {
                Ok(proc) => Ok(Some((what, proc))),
                Err(e) => Err(Stays(
                    1,
                    format!(
                        "whether {what} on {id} still runs could not be read: {e}; nothing was \
                         cleared"
                    ),
                )),
            };
        }
    };
    let what = match r {
        Resource::Runner { port, .. } | Resource::AndroidRunner { port, .. } => {
            format!("the runner on port {port}")
        }
        Resource::PortForward { local_port, .. } => format!("the forward of port {local_port}"),
        Resource::Recording { path, .. } => format!("the recording to {path}"),
        Resource::Supervisor { .. } => "the runner's supervisor".into(),
        Resource::Emulator { avd, .. } => format!("the emulator of AVD {avd}"),
        // the rest name no process, which `process_of` says for them
        _ => "a process it names".into(),
    };
    Ok(smix_lease::process_of(r).map(|proc| (what, proc.clone())))
}

/// The command that ends what still runs, for a device a command reaches.
fn who_ends(rows: &[&Row], kind: Option<DeviceKind>, at: &str) -> String {
    if kind.is_none() {
        return "This device is not registered, so no smix command reaches it; whoever started \
                that process ends it"
            .into();
    }
    // the emulator first: with it goes what runs on it
    let ended_by = |r: &Resource| match r {
        Resource::Emulator { .. } => Some((0, "sim shutdown")),
        Resource::Runner { .. }
        | Resource::AndroidRunner { .. }
        | Resource::Supervisor { .. }
        | Resource::PortForward { .. } => Some((1, "runner down")),
        Resource::Recording { .. } => Some((2, "record stop")),
        _ => None,
    };
    match rows.iter().filter_map(|r| ended_by(r.known()?)).min() {
        Some((_, command)) => format!("`smix {command} {at}` ends it"),
        None => "Whoever started that process ends it".into(),
    }
}

/// What a row that names no process says of its device while that is on.
#[derive(Debug, PartialEq, Eq)]
enum OfTheDevice {
    /// smix booted it.
    Booted,
    /// How its settings were before a run changed them.
    Settings,
    /// Something else that ends with the device, in words.
    EndsWithIt(String),
}

fn of_the_device(row: &Row) -> Option<OfTheDevice> {
    let unknown = || {
        let kind = row.unnamed_kind().unwrap_or("newer");
        Some(OfTheDevice::EndsWithIt(format!(
            "this smix does not know what its `{kind}` row is about, and a newer one that does may \
             close it"
        )))
    };
    let Row::Known(r) = row else {
        return unknown();
    };
    match r {
        Resource::Environment { .. } => Some(OfTheDevice::Settings),
        Resource::Booted { by_us: true } => Some(OfTheDevice::Booted),
        Resource::ReversePort { device_port, .. } => Some(OfTheDevice::EndsWithIt(format!(
            "a run left its port {device_port} leading to this machine"
        ))),
        Resource::Booted { by_us: false }
        | Resource::Claimed { .. }
        | Resource::Runner { .. }
        | Resource::AndroidRunner { .. }
        | Resource::Supervisor { .. }
        | Resource::Emulator { .. }
        | Resource::PortForward { .. }
        | Resource::Recording { .. } => None,
        _ => unknown(),
    }
}

/// What keeps the rows of a device that is on, and the command that settles
/// them; `answers` when its settings can be put back now. `None` when no row
/// is about the device.
fn kept_while_on(lease: &Lease, answers: bool, at: &str) -> Option<String> {
    let rows: Vec<OfTheDevice> = lease.resources.iter().filter_map(of_the_device).collect();
    let settings = rows.contains(&OfTheDevice::Settings);
    if settings && answers {
        return Some(
            "this row is what says how its settings were before a run changed them; put them \
             back first: `smix cleanup --orphans`"
                .into(),
        );
    }
    if rows.contains(&OfTheDevice::Booted) {
        return Some(format!(
            "this row is what says smix booted it; shut it down first: `smix sim shutdown {at}`"
        ));
    }
    let why = rows.into_iter().find_map(|row| match row {
        OfTheDevice::EndsWithIt(why) => Some(why),
        OfTheDevice::Settings => Some("a run changed its settings, and it does not answer".into()),
        OfTheDevice::Booted => None,
    })?;
    // smix shuts down only what it booted
    Some(format!(
        "{why}; smix did not boot it, so whoever did shuts it down, and the row can be cleared \
         once it is off"
    ))
}

/// The emulator smix booted has quit, so an emulator on its port now is
/// another, which that boot says nothing of.
fn booted_one_that_quit(leases: &LeaseDir, id: &str) -> bool {
    use smix_capsule::emulator_process::{NotOurs, may_be_the_recorded};
    matches!(may_be_the_recorded(id, leases), Err(NotOurs::Another(_)))
}

/// A row that names no process is about the device while that is on: a boot,
/// a route on the device, a setting to put back. No phone is asked. `another`
/// says that the emulator there is of another AVD than the ledger was begun for.
fn about_a_running_device(
    id: &str,
    lease: &Lease,
    kind: Option<DeviceKind>,
    running: &Running,
    at: &str,
    another: bool,
) -> Result<(), Stays> {
    if lease.resources.iter().all(|r| of_the_device(r).is_none()) {
        return Ok(());
    }
    // an emulator that is coming up or hangs is offline to adb, or not listed
    let (listed, process) = match kind {
        Some(DeviceKind::Simulator) => (false, None),
        Some(DeviceKind::Emulator) => (
            running.lists_as_not_ready(id),
            smix_adb::process_on(id).map_err(|why| {
                Stays(
                    1,
                    format!("whether {id} is off was not read: {why}; nothing was cleared"),
                )
            })?,
        ),
        Some(DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid) | None => return Ok(()),
    };
    let answers = match running.has(id) {
        Ok(runs) => runs == Runs::Yes,
        // a machine with no adb runs no emulator
        Err(_) if kind == Some(DeviceKind::Emulator) && running.emulators_unread().is_none() => {
            false
        }
        Err(why) => return Err(Stays(1, format!("{why}; nothing was cleared"))),
    };
    if !(answers || listed) {
        let Some(pid) = process.map(|process| process.pid) else {
            return Ok(());
        };
        let why = if running.has(id).is_ok() {
            format!(
                "{id} runs as process {pid} and adb does not list it, so no smix command \
                 reaches it: end that process, or wait until `adb devices` lists it, then run \
                 this again"
            )
        } else {
            format!(
                "{id} runs as process {pid} and this machine has no adb to reach it with: end \
                 that process, then run this again"
            )
        };
        return Err(Stays(1, why));
    }
    match kept_while_on(lease, answers, at) {
        // putting a setting back would change this one to how the other was
        Some(_) if another => Err(Stays(
            1,
            format!(
                "{id} is running and is not the emulator recorded there, which has quit: whether \
                 what a run changed was on that one or on this one is not known, so nothing was \
                 put back or cleared. The row can be cleared once this one is off"
            ),
        )),
        Some(says) => Err(Stays(1, format!("{id} is running and {says}"))),
        None => Ok(()),
    }
}
