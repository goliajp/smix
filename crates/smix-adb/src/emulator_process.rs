//! The emulator processes on this machine, read from the process table.

use std::collections::HashMap;

use smix_lease::procinfo::{self, ProcRow};

/// One running emulator, as its own command line names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorProcess {
    /// The qemu process.
    pub pid: u32,
    /// The AVD it was started for (`-avd`).
    pub avd: String,
    /// The console port it was given (`-port`), when it was given one.
    pub port: Option<String>,
}

impl EmulatorProcess {
    /// The serial adb lists this emulator under, when its command line
    /// says which port it took.
    #[must_use]
    pub fn serial(&self) -> Option<String> {
        self.port.as_ref().map(|port| format!("emulator-{port}"))
    }
}

/// The emulator a process-table row is, when it is one: a `qemu-system`
/// command line that names its AVD.
#[must_use]
pub fn emulator_process(row: &ProcRow) -> Option<EmulatorProcess> {
    if !row.cmd.contains("qemu-system") {
        return None;
    }
    let words: Vec<&str> = row.cmd.split_whitespace().collect();
    let after = |flag: &str| {
        words
            .windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].to_string())
    };
    Some(EmulatorProcess {
        pid: row.pid,
        avd: after("-avd")?,
        port: after("-port"),
    })
}

/// The emulators a process table holds, one per emulator.
///
/// A process that forks keeps its command line in the child until the
/// child runs another program, so for that long one emulator shows in two
/// rows. A row whose parent is in the table under the identical command
/// line is that copy and is left out: the parent is the emulator. Rows are
/// never merged by AVD or port, which two emulators can share.
#[must_use]
pub fn emulators_of(rows: &[ProcRow]) -> Vec<EmulatorProcess> {
    let cmd_of: HashMap<u32, &str> = rows.iter().map(|r| (r.pid, r.cmd.as_str())).collect();
    rows.iter()
        .filter(|r| cmd_of.get(&r.ppid) != Some(&r.cmd.as_str()))
        .filter_map(emulator_process)
        .collect()
}

/// Every emulator process this user can see.
#[must_use]
pub fn emulator_processes() -> Vec<EmulatorProcess> {
    emulators_of(&procinfo::list())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, cmd: &str) -> ProcRow {
        child(pid, 1, cmd)
    }

    fn child(pid: u32, ppid: u32, cmd: &str) -> ProcRow {
        ProcRow {
            pid,
            ppid,
            cmd: cmd.to_string(),
        }
    }

    const PHONE: &str = "qemu-system-aarch64-headless -avd phone -port 6610";

    fn pids(rows: &[ProcRow]) -> Vec<u32> {
        emulators_of(rows).iter().map(|e| e.pid).collect()
    }

    #[test]
    fn a_child_under_its_parent_s_command_line_is_not_a_second_emulator() {
        let table = [row(1, "launchd"), child(40, 1, PHONE), child(41, 40, PHONE)];
        assert_eq!(pids(&table), [40]);
        // listed child first: still the parent's pid
        let reversed = [table[2].clone(), table[1].clone(), table[0].clone()];
        assert_eq!(pids(&reversed), [40]);
    }

    #[test]
    fn a_chain_of_copies_is_the_emulator_at_its_top() {
        let table = [
            child(40, 1, PHONE),
            child(41, 40, PHONE),
            child(42, 41, PHONE),
        ];
        assert_eq!(pids(&table), [40]);
    }

    #[test]
    fn a_copy_whose_parent_has_exited_is_still_one_emulator() {
        // its parent (40) is gone from the table: the copy is all that is left
        let table = [row(1, "launchd"), child(41, 40, PHONE)];
        assert_eq!(pids(&table), [41]);
    }

    #[test]
    fn emulators_of_other_avds_on_one_port_are_each_counted() {
        let table = [
            child(40, 1, PHONE),
            child(50, 1, "qemu-system-aarch64-headless -avd tab -port 6610"),
        ];
        let read = emulators_of(&table);
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!(
            read.iter().map(|e| e.avd.as_str()).collect::<Vec<_>>(),
            ["phone", "tab"]
        );
        // one started by the other is still another emulator
        let nested = [
            child(40, 1, PHONE),
            child(50, 40, "qemu-system-aarch64-headless -avd tab -port 6610"),
        ];
        assert_eq!(pids(&nested), [40, 50]);
    }

    #[test]
    fn a_child_that_ran_another_program_is_left_as_it_reads() {
        let table = [
            child(40, 1, PHONE),
            child(41, 40, "/sdk/emulator/crashpad_handler --database /tmp/x"),
            child(
                42,
                40,
                "qemu-system-aarch64-headless -avd phone -port 6610 -no-window",
            ),
        ];
        // the helper is no emulator; a child whose command line differs is
        // read on its own
        assert_eq!(pids(&table), [40, 42]);
    }

    #[test]
    fn an_emulator_is_read_from_its_own_command_line() {
        let qemu = "/sdk/emulator/qemu/linux-x86_64/qemu-system-x86_64-headless -avd phone -no-boot-anim -port 6610";
        let read = emulator_process(&row(4242, qemu)).expect("an emulator");
        assert_eq!(
            read,
            EmulatorProcess {
                pid: 4242,
                avd: "phone".into(),
                port: Some("6610".into()),
            }
        );
        assert_eq!(read.serial().as_deref(), Some("emulator-6610"));
        // started by hand without a port: still that AVD's emulator
        let bare = emulator_process(&row(7, "qemu-system-aarch64 -avd tab")).expect("an emulator");
        assert_eq!((bare.avd.as_str(), bare.serial()), ("tab", None));
        // the launcher that spawned qemu, and a qemu that names no AVD
        assert_eq!(
            emulator_process(&row(8, "emulator -avd phone -port 6610")),
            None
        );
        assert_eq!(
            emulator_process(&row(9, "qemu-system-x86_64 -port 6610")),
            None
        );
    }
}
