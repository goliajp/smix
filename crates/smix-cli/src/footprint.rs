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

const LAUNCHD_SIM: &str = "launchd_sim";

/// Whether a process's arguments, its program first, are the `launchd_sim`
/// of `udid`: that program, given a file of that device's. A shell, `pgrep`
/// or `log` run with both words is another program.
fn is_launchd_sim_of(args: &[String], udid: &str) -> bool {
    let file_of_it = format!("/{udid}/");
    args.split_first().is_some_and(|(program, rest)| {
        program.rsplit('/').next() == Some(LAUNCHD_SIM)
            && rest.iter().any(|a| a.contains(&file_of_it))
    })
}

fn launchd_sims(
    rows: &[ProcRow],
    udid: &str,
    args_of: impl Fn(u32) -> Option<Vec<String>>,
) -> Vec<u32> {
    rows.iter()
        .filter(|r| r.cmd.contains(LAUNCHD_SIM) && r.cmd.contains(udid))
        .filter(|r| args_of(r.pid).is_some_and(|args| is_launchd_sim_of(&args, udid)))
        .map(|r| r.pid)
        .collect()
}

/// The process a simulator that is on runs under, which begins with its boot
/// and ends with it. `None` when it is off or the process did not read.
pub(crate) fn simulator_process(udid: &str) -> Option<smix_lease::ProcIdentity> {
    // a process that does not read is not the one looked for, and the caller
    // says that none was found
    let args_of = |pid| procinfo::args(pid).ok().flatten();
    let pid = launchd_sims(&procinfo::list(), udid, args_of)
        .into_iter()
        .min()?;
    smix_lease::holder::identify_checked(pid).ok().flatten()
}

/// The pids under a simulator: its `launchd_sim` processes (tvOS runs
/// two) and everything they started. `args_of` gives a process's arguments
/// kept apart: a row's joined command line does not say where its program,
/// in `…/iOS 26.0.simruntime/…`, ends.
fn simulator_pids(
    rows: &[ProcRow],
    udid: &str,
    args_of: impl Fn(u32) -> Option<Vec<String>>,
) -> Vec<u32> {
    let mut kids: HashMap<u32, Vec<u32>> = HashMap::new();
    for r in rows {
        kids.entry(r.ppid).or_default().push(r.pid);
    }
    let mut out = Vec::new();
    let mut stack = launchd_sims(rows, udid, args_of);
    while let Some(p) = stack.pop() {
        out.push(p);
        stack.extend(kids.get(&p).into_iter().flatten());
    }
    out
}

/// The `qemu` process serving `emulator-<port>`: the emulator itself,
/// not a forked child still under its command line.
fn emulator_pid(
    rows: &[ProcRow],
    serial: &str,
    args_of: impl Fn(u32) -> Option<Vec<String>>,
) -> Option<u32> {
    smix_adb::emulators_of(rows, args_of)
        .into_iter()
        .find(|e| e.serial().as_deref() == Some(serial))
        .map(|e| e.pid)
}

/// Bytes each running device holds, read from one look at the process
/// table; a device that is not running or cannot be read is left out.
pub(crate) fn of_devices<'a>(ids: impl IntoIterator<Item = &'a str>) -> HashMap<String, u64> {
    let _span = smix_timing::span("device memory");
    let rows = procinfo::list();
    // a process gone or unread since the look holds no memory to count
    let args_of = |pid| procinfo::args(pid).ok().flatten();
    ids.into_iter()
        .filter_map(|id| {
            let pids = if smix_simctl::registry::is_emulator_serial(id) {
                emulator_pid(&rows, id, args_of).into_iter().collect()
            } else {
                simulator_pids(&rows, id, args_of)
            };
            let read = procinfo::footprints(&pids);
            (!read.is_empty()).then(|| (id.to_owned(), read.values().sum()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICES: &str = "/Users/u/Library/Developer/CoreSimulator/Devices";

    /// A process table: pid, parent, arguments.
    type Table = Vec<(u32, u32, Vec<String>)>;

    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_owned()).collect()
    }

    fn bootstrap(udid: &str) -> String {
        format!("{DEVICES}/{udid}/data/var/run/launchd_bootstrap.plist")
    }

    fn table() -> Table {
        let qemu = |avd, port| {
            words(&[
                "qemu-system-aarch64-headless",
                "-avd",
                avd,
                "-port",
                port,
                "-no-window",
            ])
        };
        vec![
            (1, 0, words(&["launchd"])),
            (100, 1, words(&["launchd_sim", &bootstrap("AAAA-1")])),
            (101, 100, words(&["SpringBoard"])),
            (102, 101, words(&["child"])),
            (200, 1, words(&["launchd_sim", &bootstrap("BBBB-2")])),
            (201, 200, words(&["SpringBoard"])),
            (300, 1, qemu("phone", "6554")),
            // a child of the tab's emulator before its exec, listed first
            (302, 301, qemu("tab", "6584")),
            (301, 1, qemu("tab", "6584")),
        ]
    }

    /// The rows as the process table joins them.
    fn rows(table: &Table) -> Vec<ProcRow> {
        table
            .iter()
            .map(|(pid, ppid, args)| ProcRow {
                pid: *pid,
                ppid: *ppid,
                cmd: args.join(" "),
            })
            .collect()
    }

    fn args_in(table: &Table) -> impl Fn(u32) -> Option<Vec<String>> {
        |pid| Some(table.iter().find(|(p, ..)| *p == pid)?.2.clone())
    }

    fn simulator(table: &Table, udid: &str) -> Vec<u32> {
        let mut got = simulator_pids(&rows(table), udid, args_in(table));
        got.sort_unstable();
        got
    }

    #[test]
    fn a_simulator_is_its_launchd_sim_and_everything_under_it() {
        assert_eq!(simulator(&table(), "AAAA-1"), vec![100, 101, 102]);
        assert!(simulator(&table(), "CCCC-3").is_empty());
    }

    // red when a simulator is any row whose text holds both words
    #[test]
    fn a_command_that_only_names_launchd_sim_is_not_the_simulator() {
        let line = format!("launchd_sim {}", bootstrap("AAAA-1"));
        let others = [
            words(&["/bin/sh", "-c", &line]),
            // the same words as arguments of a wrapper
            words(&["/bin/sh", "wrap", "launchd_sim", &bootstrap("AAAA-1")]),
            words(&["pgrep", "-f", "launchd_sim.*AAAA-1"]),
            words(&["/usr/bin/log", "stream", "--predicate", &line]),
            // the program, and another device named in its arguments
            words(&["launchd_sim", &bootstrap("AAAA-11")]),
        ];
        for other in others {
            let mut table = table();
            table.push((400, 1, other.clone()));
            table.push((401, 400, words(&["child"])));
            assert_eq!(
                simulator(&table, "AAAA-1"),
                vec![100, 101, 102],
                "{other:?}"
            );
        }
    }

    // red when the program is the command line up to its first space
    #[test]
    fn a_launchd_sim_under_a_path_with_a_space_is_the_simulator() {
        let runtime = "/Library/Developer/CoreSimulator/Volumes/iOS_23A343/Library/Developer/\
                       CoreSimulator/Profiles/Runtimes/iOS 26.0.simruntime/Contents/Resources/\
                       RuntimeRoot/sbin/launchd_sim";
        for program in [runtime, "/Applications/launchd_sim", "launchd_sim"] {
            let table = vec![(7, 1, words(&[program, &bootstrap("AAAA-1")]))];
            assert_eq!(simulator(&table, "AAAA-1"), vec![7], "{program}");
        }
    }

    #[test]
    fn an_emulator_is_the_qemu_on_its_port() {
        let table = table();
        let pid = |serial| emulator_pid(&rows(&table), serial, args_in(&table));
        assert_eq!(pid("emulator-6584"), Some(301));
        assert_eq!(pid("emulator-655"), None);
        assert_eq!(pid("R5CT0000000"), None);
    }
}
