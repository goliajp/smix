//! Which devices a teardown may act on, judged from one read of each
//! device's ledger.
//!
//! `smix down` used to read a device's boot row and its holder in two
//! separate reads and drop the errors of both: a second read that failed
//! left no holder to object, and the device was shut down under a live
//! run. Its recorder sweep did not ask at all.

use std::collections::{BTreeMap, HashMap, HashSet};

use smix_lease::Facts;
use smix_lease::store::{LeaseDir, LeaseError};

/// May this teardown turn a device off?
///
/// Two conditions and both must hold. The boot row (`may_shut_down`)
/// says smix started it once; a live holder that is not this process
/// says somebody is on it now. The first alone shut down a consumer's
/// simulator: its ledger carried an old boot row from a session that
/// smix had opened, and their runner was alive on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Teardown {
    Proceed,
    NotOurs,
    OursButHeld {
        pid: u32,
    },
    /// The ledger or its holder could not be read; the reason.
    Unreadable(String),
}

/// The verdict for one device, from one read of its ledger.
pub fn teardown_verdict(facts: Result<&Facts, &LeaseError>) -> Teardown {
    let facts = match facts {
        Ok(f) => f,
        Err(e) => return Teardown::Unreadable(e.to_string()),
    };
    let ledger = facts.existing.as_ref().map(|h| &h.lease);
    if !smix_lease::may_shut_down(ledger) {
        return Teardown::NotOurs;
    }
    if let smix_lease::Admission::Denied(c) = smix_lease::assess(facts)
        && c.holder_alive
    {
        return Teardown::OursButHeld { pid: c.holder.pid };
    }
    Teardown::Proceed
}

/// The pid of the live process, other than this one, that holds the
/// device: the one case in which a teardown leaves a ledger alone.
pub fn held_by_another(held: &smix_lease::Held) -> Option<u32> {
    let alive = held.holder.pid_exists && held.holder.identity_matches;
    (alive && held.lease.holder.pid != std::process::id()).then_some(held.lease.holder.pid)
}

/// What `smix down` says about a device whose ledger or holder it could
/// not read.
pub fn unreadable_refusal(leases: &LeaseDir, id: &str, e: &LeaseError) -> String {
    smix_lease::holder::HolderUnreadable {
        device: id.to_string(),
        why: e.to_string(),
        ledger: smix_lease::store::lease_path(leases, id).ok(),
        pid: match e {
            LeaseError::Unverifiable { pid, .. } => Some(*pid),
            LeaseError::Io { .. }
            | LeaseError::Malformed { .. }
            | LeaseError::BadDeviceId { .. } => None,
        },
    }
    .refusal("`smix down`")
}

/// Every ledger in `leases` and every device in `also`, each read once.
/// A ledger directory that does not exist yet holds no ledgers.
pub fn read_books(
    leases: &LeaseDir,
    also: impl IntoIterator<Item = String>,
) -> Result<BTreeMap<String, Result<Facts, LeaseError>>, String> {
    let mut ids: Vec<String> = match std::fs::read_dir(leases.path()) {
        Ok(entries) => entries
            .map(|e| {
                e.map(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .strip_suffix(".json")
                        .map(str::to_string)
                })
                .map_err(|e| format!("list {}: {e}", leases.path().display()))
            })
            .filter_map(Result::transpose)
            .collect::<Result<_, _>>()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("list {}: {e}", leases.path().display())),
    };
    ids.extend(also);
    Ok(ids
        .into_iter()
        .map(|id| {
            let facts = smix_lease::store::collect_facts(leases, &id);
            (id, facts)
        })
        .collect())
}

/// Devices with a live holder that is not this process. `Err` names the
/// devices whose holder could not be read, since those cannot be put on
/// either side.
pub fn held_by_others(
    books: &BTreeMap<String, Result<Facts, LeaseError>>,
) -> Result<HashMap<String, u32>, String> {
    let mut held = HashMap::new();
    let mut unreadable = Vec::new();
    for (id, facts) in books {
        match facts {
            Ok(f) => {
                if let Some(pid) = f.existing.as_ref().and_then(held_by_another) {
                    held.insert(id.clone(), pid);
                }
            }
            Err(e) => unreadable.push(format!("{id}: {e}")),
        }
    }
    if unreadable.is_empty() {
        Ok(held)
    } else {
        Err(unreadable.join("; "))
    }
}

/// Which registered devices the recorder and motion-loop sweep may
/// signal, and what is said about the rest.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sweep {
    /// UDIDs to sweep.
    pub targets: Vec<String>,
    /// One line per device left alone on purpose.
    pub left_alone: Vec<String>,
    /// One line per device whose ledger could not be read; a failure.
    pub unreadable: Vec<String>,
}

/// `devices` is `(alias, udid, verdict)` for every registered device.
pub fn sweep_targets<'a>(
    devices: impl IntoIterator<Item = (&'a str, &'a str, &'a Teardown)>,
) -> Sweep {
    let mut sweep = Sweep::default();
    for (alias, udid, verdict) in devices {
        match verdict {
            Teardown::Proceed => sweep.targets.push(udid.to_string()),
            Teardown::NotOurs => sweep.left_alone.push(format!(
                "{alias} ({udid}): not booted by smix — recorders and motion loops left alone"
            )),
            Teardown::OursButHeld { pid } => sweep.left_alone.push(format!(
                "{alias} ({udid}): pid {pid} is alive on it — recorders and motion loops left alone"
            )),
            Teardown::Unreadable(why) => sweep.unreadable.push(format!(
                "{alias} ({udid}): recorders and motion loops left alone, its ledger could not \
                 be read: {why}"
            )),
        }
    }
    sweep
}

/// The emulators `adb devices` lists as running. `Err` when adb could
/// not list them: whether a registered emulator is running is then
/// unknown, and none of them is turned off.
pub fn running_emulators(
    listed: Result<Vec<smix_adb::AdbDevice>, String>,
) -> Result<HashSet<String>, String> {
    Ok(listed?
        .into_iter()
        .filter(|d| d.state == "device")
        .map(|d| d.serial)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adb_device(serial: &str, state: &str) -> smix_adb::AdbDevice {
        smix_adb::AdbDevice {
            serial: serial.into(),
            state: state.into(),
            product: None,
            model: None,
            device: None,
            transport_id: None,
        }
    }

    #[test]
    fn emulators_adb_could_not_list_are_not_off() {
        let r = running_emulators(Err("adb: cannot connect to daemon".into()));
        assert!(
            r.as_ref().is_err_and(|e| e.contains("cannot connect")),
            "expected Err when adb could not list devices, got {r:?}"
        );
        let r = running_emulators(Ok(vec![
            adb_device("emulator-5554", "device"),
            adb_device("emulator-5556", "offline"),
        ]));
        assert_eq!(r, Ok(HashSet::from(["emulator-5554".to_string()])));
    }
    use smix_lease::{Held, HolderProbe, Lease, ProcIdentity, Resource, Row};

    fn proc(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: "x".into(),
            cmd: "smix run".into(),
        }
    }

    fn facts(rows: Vec<Resource>, holder_pid: u32, alive: bool) -> Facts {
        Facts {
            existing: Some(Held {
                lease: Lease {
                    device_id: "emulator-5560".into(),
                    holder: proc(holder_pid),
                    acquired_at: String::new(),
                    heartbeat_at: String::new(),
                    resources: rows.into_iter().map(Row::Known).collect(),
                },
                holder: HolderProbe {
                    pid_exists: alive,
                    identity_matches: alive,
                },
                any_resource_alive: false,
            }),
            now: String::new(),
            self_pid: std::process::id(),
        }
    }

    fn booted() -> Vec<Resource> {
        vec![Resource::Booted { by_us: true }]
    }

    #[test]
    fn a_ledger_that_could_not_be_read_is_unreadable_not_a_go_ahead() {
        let e = LeaseError::Unverifiable {
            pid: 4242,
            why: "sysctl failed".into(),
        };
        let verdict = teardown_verdict(Err(&e));
        assert!(
            matches!(&verdict, Teardown::Unreadable(why) if why.contains("4242")),
            "expected Unreadable naming the pid, got {verdict:?}"
        );
    }

    #[test]
    fn a_device_without_our_boot_row_is_not_ours() {
        let empty = Facts {
            existing: None,
            now: String::new(),
            self_pid: 1,
        };
        assert_eq!(teardown_verdict(Ok(&empty)), Teardown::NotOurs);
    }

    /// The case that bit. Our boot row, and somebody's session alive on
    /// top of it: the row is history and the session is now.
    #[test]
    fn our_boot_row_does_not_outrank_a_live_session() {
        // a live holder holding only the boot row has given the device back
        let mut rows = booted();
        rows.push(Resource::Runner {
            port: 22187,
            proc: proc(42099),
            bundle: None,
            log: None,
        });
        assert_eq!(
            teardown_verdict(Ok(&facts(rows, 42098, true))),
            Teardown::OursButHeld { pid: 42098 }
        );
    }

    #[test]
    fn our_boot_row_and_nobody_on_it_proceeds() {
        assert_eq!(
            teardown_verdict(Ok(&facts(booted(), 42098, false))),
            Teardown::Proceed
        );
    }

    #[test]
    fn the_sweep_signals_only_devices_that_may_be_torn_down() {
        let verdicts = [
            ("ours", "UDID-OURS", Teardown::Proceed),
            ("theirs", "UDID-THEIRS", Teardown::OursButHeld { pid: 812 }),
            ("unbooted", "UDID-NOT", Teardown::NotOurs),
            (
                "broken",
                "UDID-BROKEN",
                Teardown::Unreadable("not JSON".into()),
            ),
        ];
        let sweep = sweep_targets(verdicts.iter().map(|(a, u, v)| (*a, *u, v)));
        assert_eq!(sweep.targets, vec!["UDID-OURS".to_string()], "{sweep:?}");
        assert_eq!(sweep.left_alone.len(), 2, "{sweep:?}");
        assert!(
            sweep
                .left_alone
                .iter()
                .any(|l| l.contains("UDID-THEIRS") && l.contains("812")),
            "{sweep:?}"
        );
        assert!(
            sweep.left_alone.iter().all(|l| l.contains("left alone")),
            "{sweep:?}"
        );
        assert_eq!(sweep.unreadable.len(), 1, "{sweep:?}");
        assert!(
            sweep.unreadable[0].contains("UDID-BROKEN") && sweep.unreadable[0].contains("not JSON"),
            "{sweep:?}"
        );
    }

    #[test]
    fn an_unreadable_ledger_is_not_counted_as_held_or_free() {
        let mut books = BTreeMap::new();
        books.insert("UDID-HELD".to_string(), Ok(facts(booted(), 812, true)));
        books.insert("UDID-FREE".to_string(), Ok(facts(booted(), 813, false)));
        assert_eq!(
            held_by_others(&books),
            Ok(HashMap::from([("UDID-HELD".to_string(), 812)]))
        );
        books.insert(
            "UDID-BROKEN".to_string(),
            Err(LeaseError::Unverifiable {
                pid: 9,
                why: "x".into(),
            }),
        );
        assert!(held_by_others(&books).is_err_and(|e| e.contains("UDID-BROKEN")));
    }

    #[test]
    fn a_missing_ledger_directory_holds_no_ledgers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(dir.path().join("absent"));
        let books = read_books(&leases, ["UDID-REG".to_string()]).expect("read");
        assert_eq!(books.len(), 1);
        assert!(
            books["UDID-REG"]
                .as_ref()
                .is_ok_and(|f| f.existing.is_none())
        );
    }
}
