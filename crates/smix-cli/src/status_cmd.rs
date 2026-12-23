//! `smix status`: every device running on this machine, and every device
//! smix has a ledger for — whose it is, whether smix turned it on, since
//! when, who holds it now, and how much memory it takes — and every runner
//! here, recorded or not. `--device` is the same for one device, with who
//! answers for it and what its runner has open.
//!
//! Several tasks share one machine. Each used to see only what it had
//! started, and two of them together booted eleven simulators and nearly
//! stopped it. This is the one place that shows all of it. A phone shows
//! only if a ledger names it. No ledger is written and no process is
//! signalled; the only thing asked of a device is what `--device` asks its
//! runner: which sessions it has open.

mod display;
mod emulators;
mod ledger;
mod runners;
mod simulators;

use std::collections::BTreeMap;
use std::process::ExitCode;

use serde::Serialize;
use smix_error::Cause;
use smix_simctl::registry::DeviceKind;

/// Take `--owner` (or `SMIX_OWNER`) for this command and the processes it
/// starts. A name that is not one is refused here, at the edge, rather
/// than silently left unwritten in the ledger.
pub(crate) fn adopt_owner(owner: Option<&str>) -> Result<(), String> {
    let Some(name) = owner else { return Ok(()) };
    smix_lease::owners::validate(name)?;
    // SAFETY: set right after parsing, before this command starts any task
    // that could read the environment
    unsafe { std::env::set_var(smix_lease::owners::OWNER_ENV, name) };
    Ok(())
}

/// What the command line asked.
pub(crate) struct Ask {
    pub(crate) device: Option<String>,
    pub(crate) all: bool,
    pub(crate) json: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceRow {
    id: String,
    kind: &'static str,
    name: Option<String>,
    running: bool,
    owners: BTreeMap<String, String>,
    /// Who answers for the device: `scope` when a lease scope somebody
    /// else holds covers it, whoever booted it; else `smix` when a ledger
    /// row says smix booted it, `claim` when one says it was claimed, and
    /// nobody otherwise.
    owner: Option<&'static str>,
    /// The scope and its holder, when `owner` is `scope`.
    #[serde(skip_serializing_if = "Option::is_none")]
    owner_why: Option<String>,
    booted_by_smix: bool,
    /// When the claim was made, when a ledger row says it was claimed.
    #[serde(skip_serializing_if = "Option::is_none")]
    claimed_at: Option<String>,
    since: Option<String>,
    holder: Option<Holder>,
    runner_ports: Vec<u16>,
    /// What the device's runners have open; `None` when none was asked or
    /// none answered.
    sessions: Option<Vec<serde_json::Value>>,
    /// Why a runner the ledger names gave no sessions.
    #[serde(skip_serializing_if = "Option::is_none")]
    sessions_unread: Option<String>,
    memory_bytes: Option<u64>,
    /// Settings a run changed and has not put back, with their values before.
    changed: Vec<smix_lease::environment::EnvChange>,
    /// Why the ledger, or its owner rows, could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    unreadable: Option<String>,
    /// When the ledger was last written.
    #[serde(skip)]
    heartbeat: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Holder {
    pid: u32,
    /// `None` when the process table could not say: unknown is not gone.
    alive: Option<bool>,
    cmd: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    unverifiable: Option<String>,
}

/// What `--json` prints, beside `ok`.
#[derive(Debug, Serialize)]
struct Report {
    devices: Vec<DeviceRow>,
    runners: Vec<runners::RunnerRow>,
    /// Device rows the display rule left out of `devices`.
    hidden: usize,
    /// What could not be read; the result is not ok when there is any.
    unreadable: Vec<Unread>,
}

/// One thing `status` could not read, and whose failure that is.
#[derive(Debug, Serialize)]
struct Unread {
    cause: Cause,
    message: String,
}

impl crate::outcome::Fields for Report {}

/// Every device that is on, and what is missing from them when simctl did
/// not say which simulators are, then when adb did not for the emulators.
async fn running_ids() -> (Vec<String>, [Option<String>; 2]) {
    let (mut ids, simulators) = simulators::running(crate::host_view::booted().await);
    let (on, emulators) = emulators::running(smix_adb::AdbClient::new().devices().await);
    ids.extend(on);
    (ids, [simulators, emulators])
}

/// The device `--device` names. A ledger can outlive the device it was
/// about, and reading it addresses nothing, so a name that no longer
/// resolves is still answered for when a ledger carries exactly that name.
fn named(device: &str) -> Result<String, crate::CliError> {
    crate::resolve_device(device).or_else(|unresolved| {
        let has_ledger = smix_capsule::runner::machine_leases()
            .and_then(|leases| crate::ledger_walk::device_ids(&leases))
            .is_ok_and(|ids| ids.iter().any(|id| id == device));
        if has_ledger {
            Ok(device.to_string())
        } else {
            Err(unresolved)
        }
    })
}

pub(crate) async fn run(ask: Ask) -> Result<ExitCode, crate::CliError> {
    let only = ask.device.as_deref().map(named).transpose()?;
    let mut rows: BTreeMap<String, DeviceRow> = BTreeMap::new();
    let read = ledger::rows(&mut rows, only.as_deref());
    let (running, [simulators_unread, emulators_unread]) = running_ids().await;
    for id in running {
        if only.as_ref().is_some_and(|o| *o != id) {
            continue;
        }
        let row = rows.entry(id.clone()).or_default();
        row.id = id;
        row.running = true;
    }
    if let Some(id) = &only {
        // a device nobody booted is still an answer: nobody answers for it
        rows.entry(id.clone()).or_default().id = id.clone();
    }
    let processes_unread = emulators::on_by_process(&mut rows, smix_adb::process_on);
    let registry = crate::load_registry();
    let memory =
        crate::footprint::of_devices(rows.values().filter(|r| r.running).map(|r| r.id.as_str()));
    for row in rows.values_mut() {
        let kind = crate::device_resolve::classify_device(&registry.registry, &row.id);
        row.kind = crate::outcome::device_kind_word(kind);
        row.name = registry
            .registry
            .lookup(&row.id)
            .map(|s| s.device_name.clone());
        row.memory_bytes = memory.get(&row.id).copied();
        // a device command on it would be refused, so the scope's holder
        // answers for it before whoever booted it
        if let Some(why) = crate::scope_lease::refusal(std::slice::from_ref(&row.id)) {
            row.owner = Some("scope");
            row.owner_why = Some(why);
        }
    }
    let only_kind = only
        .as_deref()
        .map(|id| crate::device_resolve::classify_device(&registry.registry, id));
    // an Android runner has no socket on this host to find, so one device
    // of that kind is answered for without surveying the listeners
    let survey = only_kind.is_none_or(|kind| match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => true,
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => false,
    });
    let mut read = read;
    let named = only.as_deref().zip(only_kind);
    simulators::say_unread(&mut read.unreadable, simulators_unread, named);
    emulators::say_unread(&mut read.unreadable, emulators_unread, only_kind);
    emulators::say_unread(&mut read.unreadable, processes_unread, only_kind);
    let (mut runners, unread) = runners::read(&read.leases, survey);
    read.unreadable.extend(unread);
    if let Some(id) = &only {
        runners.retain(|r| r.device_id.eq_ignore_ascii_case(id));
        for row in rows.values_mut() {
            runners::ask_sessions(row).await;
        }
    }
    let (devices, hidden) = display::shown(
        rows.into_values().collect(),
        ask.all || only.is_some(),
        chrono::Utc::now(),
    );
    runners::follow_devices(&mut runners, &hidden);
    let report = Report {
        devices,
        runners,
        hidden: hidden.len(),
        // each is a ledger of this machine or of the checkout, or the
        // host's table of listeners, that could not be read
        unreadable: read
            .unreadable
            .iter()
            .map(|message| Unread {
                cause: Cause::Host,
                message: message.clone(),
            })
            .collect(),
    };
    if ask.json {
        // the cause of the first one listed
        match report.unreadable.first() {
            Some(first) => crate::outcome::print_failed_read(first.cause, &report),
            None => crate::outcome::print_read(true, &report),
        }
    } else {
        print!("{}", display::render(&report, only.is_some()));
    }
    if let Some(leases) = &read.dir {
        crate::lease_cmd::Divergences::read(leases).say(leases, only.as_deref());
    }
    if read.unreadable.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    for why in &read.unreadable {
        eprintln!("error: {why}");
    }
    Ok(ExitCode::from(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_name_is_checked_at_the_edge() {
        assert!(adopt_owner(Some("two words")).is_err());
        assert!(adopt_owner(None).is_ok());
    }
}
