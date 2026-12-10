//! The emulator processes on this machine, read from the process table.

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

/// Every emulator process this user can see.
#[must_use]
pub fn emulator_processes() -> Vec<EmulatorProcess> {
    procinfo::list()
        .iter()
        .filter_map(emulator_process)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, cmd: &str) -> ProcRow {
        ProcRow {
            pid,
            ppid: 1,
            cmd: cmd.to_string(),
        }
    }

    #[test]
    fn an_emulator_is_read_from_its_own_command_line() {
        let qemu = "/sdk/emulator/qemu/linux-x86_64/qemu-system-x86_64-headless -avd phone -no-boot-anim -port 5610";
        let read = emulator_process(&row(4242, qemu)).expect("an emulator");
        assert_eq!(
            read,
            EmulatorProcess {
                pid: 4242,
                avd: "phone".into(),
                port: Some("5610".into()),
            }
        );
        assert_eq!(read.serial().as_deref(), Some("emulator-5610"));
        // started by hand without a port: still that AVD's emulator
        let bare = emulator_process(&row(7, "qemu-system-aarch64 -avd tab")).expect("an emulator");
        assert_eq!((bare.avd.as_str(), bare.serial()), ("tab", None));
        // the launcher that spawned qemu, and a qemu that names no AVD
        assert_eq!(
            emulator_process(&row(8, "emulator -avd phone -port 5610")),
            None
        );
        assert_eq!(
            emulator_process(&row(9, "qemu-system-x86_64 -port 5610")),
            None
        );
    }
}
