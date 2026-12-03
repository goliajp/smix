//! `smix status`: every device running on this machine, and every device
//! smix has a ledger for — whose it is, whether smix turned it on, since
//! when, who holds it now, and how much memory it takes.
//!
//! Several tasks share one machine. Each used to see only what it had
//! started, and two of them together booted eleven simulators and nearly
//! stopped it. This is the one place that shows all of it. A phone shows
//! only if a ledger names it; nothing here sends a device a command.

use std::collections::BTreeMap;
use std::process::ExitCode;

use serde::Serialize;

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

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceRow {
    id: String,
    name: Option<String>,
    running: bool,
    owners: BTreeMap<String, String>,
    booted_by_smix: bool,
    since: Option<String>,
    holder: Option<Holder>,
    runner_ports: Vec<u16>,
    memory_bytes: Option<u64>,
    /// Settings a run changed and has not put back, with their values before.
    changed: Vec<smix_lease::environment::EnvChange>,
    /// Why the ledger, or its owner rows, could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    unreadable: Option<String>,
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

/// The ledgers' half of the rows. Returns what could not be read, each
/// one said on its device's row too.
fn ledger_rows(rows: &mut BTreeMap<String, DeviceRow>) -> Vec<String> {
    let leases = match smix_capsule::runner::machine_leases() {
        Ok(l) => l,
        Err(e) => return vec![e],
    };
    let ids = match crate::ledger_walk::device_ids(&leases) {
        Ok(ids) => ids,
        Err(e) => return vec![e],
    };
    let mut unreadable = Vec::new();
    for id in ids {
        let read = smix_lease::store::read(&leases, &id);
        let owners = smix_lease::owners::read(&leases, &id).map_err(|e| e.to_string());
        let Some(row) = ledger_row(
            crate::ledger_walk::entry(&leases, &id, read),
            owners,
            smix_lease::holder::probe_checked,
        ) else {
            continue;
        };
        unreadable.extend(row.unreadable.iter().map(|why| format!("{id}: {why}")));
        let into = rows.entry(id.clone()).or_default();
        *into = DeviceRow { id, ..row };
    }
    unreadable
}

/// One device's row from its ledger, its owner rows and a way to probe
/// the holder; `None` when there is no ledger.
fn ledger_row(
    entry: crate::ledger_walk::Entry,
    owners: Result<smix_lease::owners::Owners, String>,
    probe: impl Fn(
        &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable>,
) -> Option<DeviceRow> {
    let mut row = DeviceRow::default();
    let lease = match entry {
        crate::ledger_walk::Entry::Absent => return None,
        crate::ledger_walk::Entry::Unreadable(why) => {
            row.unreadable = Some(why);
            return Some(row);
        }
        crate::ledger_walk::Entry::Lease(lease) => lease,
    };
    row.since = Some(lease.acquired_at.clone());
    let held = probe(&lease.holder);
    row.holder = Some(Holder {
        pid: lease.holder.pid,
        alive: held
            .as_ref()
            .ok()
            .map(|p| p.pid_exists && p.identity_matches),
        cmd: smix_lease::store::redacted(&lease.holder.cmd),
        unverifiable: held.err().map(|e| e.0),
    });
    for r in lease.known_resources() {
        match r {
            smix_lease::Resource::Booted { by_us: true } => row.booted_by_smix = true,
            smix_lease::Resource::Runner { port, .. }
            | smix_lease::Resource::AndroidRunner { port, .. } => row.runner_ports.push(*port),
            smix_lease::Resource::Environment { changes } => row.changed = changes.clone(),
            _ => {}
        }
    }
    match owners {
        Ok(owners) => row.owners = owners.rows.into_iter().map(|o| (o.kind, o.owner)).collect(),
        Err(why) => row.unreadable = Some(format!("its owner rows could not be read: {why}")),
    }
    Some(row)
}

pub(crate) async fn running_ids() -> Vec<String> {
    let mut ids = Vec::new();
    if let Ok(devices) = crate::host_view::simulators().await {
        ids.extend(
            devices
                .iter()
                .filter(|d| d.state == "Booted")
                .map(|d| d.udid.clone()),
        );
    }
    if let Ok(devices) = smix_adb::AdbClient::new().devices().await {
        ids.extend(
            devices
                .into_iter()
                .filter(|d| {
                    d.state == "device" && smix_simctl::registry::is_emulator_serial(&d.serial)
                })
                .map(|d| d.serial),
        );
    }
    ids
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / f64::from(1u32 << 30))
}

fn render(rows: &[DeviceRow]) -> String {
    if rows.is_empty() {
        return "no device is running, and smix has no ledger for any".into();
    }
    let mut out = String::new();
    let mut total = 0u64;
    for r in rows {
        total += r.memory_bytes.unwrap_or(0);
        let name = r.name.as_deref().unwrap_or("—");
        let state = if r.running { "running" } else { "off" };
        let owners = if r.owners.is_empty() && r.booted_by_smix && r.running {
            // say how to name one: "—" alone reads as smix not knowing
            "owner — (booted without --owner or SMIX_OWNER)".to_string()
        } else if r.owners.is_empty() {
            "owner —".to_string()
        } else {
            let mut names: Vec<&str> = r.owners.values().map(String::as_str).collect();
            names.dedup();
            format!("owner {}", names.join(", "))
        };
        let booted = if r.booted_by_smix {
            "booted by smix"
        } else {
            "not booted by smix"
        };
        out.push_str(&format!("{} ({name}): {state}, {owners}, {booted}", r.id));
        if let Some(since) = &r.since {
            out.push_str(&format!(", ledger since {since}"));
        }
        if !r.changed.is_empty() {
            let by = r
                .owners
                .get("environment")
                .map_or("no owner", String::as_str);
            let was: Vec<String> = r
                .changed
                .iter()
                .map(|c| format!("{} (was {:?})", c.setting, c.before))
                .collect();
            out.push_str(&format!(
                ", environment changed by {by}: {}",
                was.join(", ")
            ));
        }
        if !r.runner_ports.is_empty() {
            let ports: Vec<String> = r.runner_ports.iter().map(u16::to_string).collect();
            out.push_str(&format!(", runner on {}", ports.join(", ")));
        }
        if let Some(m) = r.memory_bytes {
            out.push_str(&format!(", {}", gib(m)));
        }
        out.push('\n');
        if let Some(why) = &r.unreadable {
            out.push_str(&format!("    unreadable: {why}\n"));
        }
        if let Some(h) = &r.holder {
            let alive = match (h.alive, &h.unverifiable) {
                (Some(true), _) => "alive".to_string(),
                (Some(false), _) => "gone".to_string(),
                (None, why) => format!("unverifiable: {}", why.as_deref().unwrap_or("")),
            };
            out.push_str(&format!("    held by pid {} ({alive}): {}\n", h.pid, h.cmd));
        }
    }
    let running = rows.iter().filter(|r| r.running).count();
    out.push_str(&format!("{running} running, {} in all\n", gib(total)));
    out
}

pub(crate) async fn run(json: bool) -> ExitCode {
    let mut rows: BTreeMap<String, DeviceRow> = BTreeMap::new();
    let unreadable = ledger_rows(&mut rows);
    for id in running_ids().await {
        let row = rows.entry(id.clone()).or_default();
        row.id = id;
        row.running = true;
    }
    let registry = crate::load_registry();
    let memory =
        crate::footprint::of_devices(rows.values().filter(|r| r.running).map(|r| r.id.as_str()));
    for row in rows.values_mut() {
        row.name = registry
            .registry
            .lookup(&row.id)
            .map(|s| s.device_name.clone());
        row.memory_bytes = memory.get(&row.id).copied();
    }
    let rows: Vec<DeviceRow> = rows.into_values().collect();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&rows).expect("rows serialize")
        );
    } else {
        print!("{}", render(&rows));
    }
    if unreadable.is_empty() {
        return ExitCode::SUCCESS;
    }
    for why in &unreadable {
        eprintln!("error: {why}");
    }
    ExitCode::from(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_says_whose_it_is_who_holds_it_and_what_it_takes() {
        let mut owners = BTreeMap::new();
        owners.insert("booted".to_string(), "task-a".to_string());
        owners.insert("runner".to_string(), "task-a".to_string());
        let rows = [DeviceRow {
            id: "SIM-1".into(),
            name: Some("sim-smix-02".into()),
            running: true,
            owners,
            booted_by_smix: true,
            since: Some("2026-11-03T06:00:00Z".into()),
            holder: Some(Holder {
                pid: 42,
                alive: Some(false),
                cmd: "smix run a.yaml".into(),
                unverifiable: None,
            }),
            runner_ports: vec![22191],
            memory_bytes: Some(9 << 30),
            changed: Vec::new(),
            unreadable: None,
        }];
        let out = render(&rows);
        assert!(
            out.contains("SIM-1 (sim-smix-02): running, owner task-a, booted by smix"),
            "{out}"
        );
        assert!(out.contains("runner on 22191, 9.0 GiB"), "{out}");
        assert!(
            out.contains("held by pid 42 (gone): smix run a.yaml"),
            "{out}"
        );
        assert!(out.contains("1 running, 9.0 GiB in all"), "{out}");
    }

    #[test]
    fn no_owner_is_said_as_none_not_guessed() {
        let rows = [DeviceRow {
            id: "emulator-5554".into(),
            running: true,
            ..Default::default()
        }];
        assert!(render(&rows).contains("owner —,"));
        assert!(render(&[]).contains("no device is running"));
        // a boot of smix's own that named nobody says how to name one
        let ours = [DeviceRow {
            id: "emulator-5554".into(),
            running: true,
            booted_by_smix: true,
            ..Default::default()
        }];
        assert!(
            render(&ours).contains("owner — (booted without --owner or SMIX_OWNER)"),
            "{}",
            render(&ours)
        );
    }

    #[test]
    fn a_ledger_that_cannot_be_read_is_a_row_that_says_so() {
        let never = |_: &smix_lease::ProcIdentity| -> Result<_, _> { unreachable!() };
        let row = ledger_row(
            crate::ledger_walk::Entry::Unreadable("UDID-BAD: lease ledger malformed".into()),
            Ok(smix_lease::owners::Owners::default()),
            never,
        );
        let Some(row) = row else {
            panic!("an unreadable ledger left its device out of status");
        };
        let out = render(&[DeviceRow {
            id: "UDID-BAD".into(),
            ..row
        }]);
        assert!(
            out.contains("unreadable: UDID-BAD: lease ledger malformed"),
            "{out}"
        );
        assert!(
            ledger_row(
                crate::ledger_walk::Entry::Absent,
                Ok(Default::default()),
                never
            )
            .is_none()
        );
    }

    #[test]
    fn a_holder_whose_process_cannot_be_read_is_unknown_not_gone() {
        let lease: smix_lease::Lease = serde_json::from_value(serde_json::json!({
            "deviceId": "UDID-OK",
            "holder": {"pid": 7, "startedAt": "x", "cmd": "smix run"},
            "acquiredAt": "a", "heartbeatAt": "a", "resources": []
        }))
        .expect("a lease");
        let row = ledger_row(
            crate::ledger_walk::Entry::Lease(Box::new(lease)),
            Ok(Default::default()),
            |_| Err(smix_lease::procinfo::ProcUnreadable("ps: EIO".into())),
        )
        .expect("a row");
        let json = serde_json::to_value(&row).expect("json");
        assert_eq!(json["holder"]["alive"], serde_json::Value::Null, "{json}");
        assert!(render(&[row]).contains("(unverifiable: ps: EIO)"));
    }

    #[test]
    fn an_owner_name_is_checked_at_the_edge() {
        assert!(adopt_owner(Some("two words")).is_err());
        assert!(adopt_owner(None).is_ok());
    }

    #[test]
    fn a_changed_environment_says_by_whom_and_what_it_was() {
        let mut owners = BTreeMap::new();
        owners.insert("environment".to_string(), "round-7".to_string());
        let rows = [DeviceRow {
            id: "emulator-5554".into(),
            running: true,
            owners,
            changed: vec![smix_lease::environment::EnvChange {
                setting: "appearance".into(),
                before: "no".into(),
                app: None,
            }],
            ..DeviceRow::default()
        }];
        let out = render(&rows);
        assert!(
            out.contains("environment changed by round-7: appearance (was \"no\")"),
            "{out}"
        );
    }
}
