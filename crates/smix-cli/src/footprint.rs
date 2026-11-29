//! How much memory a running simulator or emulator holds, as the machine
//! counts it.
//!
//! The sum of each process's `phys_footprint`: what it holds of its own,
//! shared read-only pages left out. A simulator is two hundred processes
//! over the same system frameworks, so their RSS summed counted those
//! frameworks two hundred times — 27–36 GiB for one idle iPhone, where
//! this reads 8.5 GiB. An emulator is one `qemu` process, the guest's
//! memory inside it.

use std::collections::HashMap;

use smix_lease::procinfo::{self, ProcRow};

/// The pids under a simulator: its `launchd_sim` processes (tvOS runs
/// two) and everything they started.
fn simulator_pids(rows: &[ProcRow], udid: &str) -> Vec<u32> {
    let mut kids: HashMap<u32, Vec<u32>> = HashMap::new();
    for r in rows {
        kids.entry(r.ppid).or_default().push(r.pid);
    }
    let mut out = Vec::new();
    let mut stack: Vec<u32> = rows
        .iter()
        .filter(|r| r.cmd.contains("launchd_sim") && r.cmd.contains(udid))
        .map(|r| r.pid)
        .collect();
    while let Some(p) = stack.pop() {
        out.push(p);
        stack.extend(kids.get(&p).into_iter().flatten());
    }
    out
}

/// The `qemu` process serving `emulator-<port>`.
fn emulator_pid(rows: &[ProcRow], serial: &str) -> Option<u32> {
    let port = serial.strip_prefix("emulator-")?;
    rows.iter()
        .find(|r| {
            r.cmd.contains("qemu-system")
                && r.cmd
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .windows(2)
                    .any(|w| w == ["-port", port])
        })
        .map(|r| r.pid)
}

/// Bytes each running device holds, read from one look at the process
/// table; a device that is not running or cannot be read is left out.
pub(crate) fn of_devices<'a>(ids: impl IntoIterator<Item = &'a str>) -> HashMap<String, u64> {
    let _span = smix_timing::span("device memory");
    let rows = procinfo::list();
    ids.into_iter()
        .filter_map(|id| {
            let pids = if smix_simctl::registry::is_emulator_serial(id) {
                emulator_pid(&rows, id).into_iter().collect()
            } else {
                simulator_pids(&rows, id)
            };
            let read = procinfo::footprints(&pids);
            (!read.is_empty()).then(|| (id.to_owned(), read.values().sum()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<ProcRow> {
        [
            (1, 0, "/sbin/launchd"),
            (100, 1, "launchd_sim /Users/u/Library/Developer/CoreSimulator/Devices/AAAA-1/data/var/run/launchd_bootstrap.plist"),
            (101, 100, "/runtime/SpringBoard"),
            (102, 101, "/runtime/child"),
            (200, 1, "launchd_sim /Users/u/Library/Developer/CoreSimulator/Devices/BBBB-2/data/var/run/launchd_bootstrap.plist"),
            (201, 200, "/runtime/SpringBoard"),
            (300, 1, "/sdk/qemu-system-aarch64-headless -avd phone -port 5554 -no-window"),
            (301, 1, "/sdk/qemu-system-aarch64-headless -avd tab -port 5584 -no-window"),
        ]
        .into_iter()
        .map(|(pid, ppid, cmd)| ProcRow { pid, ppid, cmd: cmd.to_owned() })
        .collect()
    }

    #[test]
    fn a_simulator_is_its_launchd_sim_and_everything_under_it() {
        let rows = rows();
        let mut got = simulator_pids(&rows, "AAAA-1");
        got.sort();
        assert_eq!(got, vec![100, 101, 102]);
        assert!(simulator_pids(&rows, "CCCC-3").is_empty());
    }

    #[test]
    fn an_emulator_is_the_qemu_on_its_port() {
        let rows = rows();
        assert_eq!(emulator_pid(&rows, "emulator-5584"), Some(301));
        assert_eq!(emulator_pid(&rows, "emulator-555"), None);
        assert_eq!(emulator_pid(&rows, "R5CT0000000"), None);
    }
}
