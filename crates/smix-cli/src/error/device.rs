//! Sentences a device command builds around a typed error: whose failure
//! it is, is read from the error and never from the sentence.

use super::CliError;
use smix_adb::AdbError;
use smix_capsule::budget::RoomError;
use smix_capsule::simulator_boot::{BootError, StateUnread};
use smix_error::Cause;
use smix_lease::store::LeaseError;
use smix_simctl::registry::RegistryError;

impl CliError {
    /// `said`, built around a registry error and judged as that error is.
    pub(crate) fn registry_said(e: &RegistryError, said: impl Into<String>) -> Self {
        Self::said(super::registry_cause(e), said)
    }

    /// The room for a device, which could not be counted.
    pub(crate) fn room_uncounted(e: RoomError<'_>) -> Self {
        let said = e.to_string();
        let cause = match e {
            // a setting the caller made that is no value of its kind
            RoomError::BadBudget { .. }
            | RoomError::BadHeavyAlone { .. }
            | RoomError::BadAvdHomeOnly { .. } => Cause::Flow,
            // the caller asked to count by an AVD home the environment does not name
            RoomError::NoAvdHome => Cause::Flow,
            // the machine did not say how much memory it has
            RoomError::MemoryUnread => Cause::Host,
            RoomError::Unlisted(list) => return Self::tool_said(list, said),
        };
        Self::said(cause, said)
    }

    /// A simulator that was not booted, or was and is not known to be up.
    pub(crate) fn not_booted(e: BootError) -> Self {
        let said = e.to_string();
        let cause = match e {
            // the boot failed and nothing is coming up: the tool's own error
            BootError::Boot(boot) => return Self::Simctl(boot),
            // simctl could not be asked what state it is in
            BootError::StateUnread {
                why: StateUnread::List(list),
                ..
            } => return Self::tool_said(&list, said),
            // it is gone from simctl's list, or in a state that is neither on nor off
            BootError::StateUnread {
                why: StateUnread::Missing | StateUnread::State(_),
                ..
            } => Cause::Device,
            // it is coming up and did not reach the state the boot waits for
            BootError::StartedByAnother { .. } | BootError::StillStarting { .. } => Cause::Device,
            // the boot failed, and the sentence is built around what it said
            BootError::StartUnread { boot, .. } => return Self::tool_said(&boot, said),
        };
        Self::said(cause, said)
    }

    /// `said`, built around an error of a device's ledger.
    pub(crate) fn lease_said(e: &LeaseError, said: impl Into<String>) -> Self {
        Self::said(lease_cause(e), said)
    }
}

/// Whose failure an error of adb's is; `None` where adb exited in failure
/// and only its words say why.
pub(crate) fn adb_whose(e: &AdbError) -> Option<Cause> {
    match e {
        // adb could not be found or started, or did not come back
        AdbError::Spawn(_)
        | AdbError::BinaryNotFound
        | AdbError::NoSdk
        | AdbError::CannotStart(_)
        | AdbError::ProcessesUnread(_)
        | AdbError::TimedOut { .. } => Some(Cause::Host),
        AdbError::Refused(refused) => Some(smix_target::registration::refusal_cause(refused)),
        // adb answered and smix could not read the answer
        AdbError::Malformed { .. } => Some(Cause::Smix),
        // the emulator was told to quit and is still there
        AdbError::StillListed { .. } => Some(Cause::Device),
        // the system of the device is not up yet
        AdbError::Starting { .. } => Some(Cause::Device),
        // `AdbError` is `#[non_exhaustive]` in another crate: a variant
        // added later gets `None`, unjudged with its words, as an exit in
        // failure does, until it is named here
        AdbError::NonZeroExit { .. } | _ => None,
    }
}

/// Whose failure an error of a device's ledger is.
fn lease_cause(e: &LeaseError) -> Cause {
    match e {
        // a file of this machine's that cannot be read or written, or its
        // process table that did not answer
        LeaseError::Io { .. }
        | LeaseError::Malformed { .. }
        | LeaseError::MalformedRecord { .. }
        | LeaseError::Unverifiable { .. } => Cause::Host,
        // the device the caller named has an id no file can be named by
        LeaseError::BadDeviceId { .. } => Cause::Flow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::DeviceControlError;

    fn io() -> std::io::Error {
        std::io::Error::other("no")
    }

    #[test]
    fn a_sentence_around_a_registry_error_is_judged_as_the_error() {
        let unread = RegistryError::Io {
            path: "p".into(),
            source: io(),
        };
        let said = CliError::registry_said(&unread, format!("read project device: {unread}"));
        assert_eq!(said.whose(), Cause::Host);
        assert_eq!(
            said.to_string(),
            "read project device: cannot read sim registry p: no"
        );
        let unknown = RegistryError::UnknownDevice {
            device_ref: "made-up".into(),
            known: Vec::new(),
        };
        let said = CliError::registry_said(&unknown, "migrate: x");
        assert_eq!(said.whose(), Cause::Flow);
    }

    /// Files whose shipped code has an arm that takes a variant of an open
    /// enum of another crate together with every variant added later.
    fn open_arms(dir: &std::path::Path, root: &std::path::Path, into: &mut Vec<String>) {
        let arm = ["NonZeroExit { .. }", "| _ =>"].join(" ");
        for entry in std::fs::read_dir(dir).expect("the source directory lists") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                open_arms(&path, root, into);
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file reads");
            let shipped = text
                .find("\n#[cfg(test)]")
                .map_or(&text[..], |at| &text[..at]);
            for _ in shipped.matches(&arm) {
                let relative = path.strip_prefix(root).expect("under the root");
                into.push(relative.display().to_string());
            }
        }
    }

    // adb's errors are judged in one place, and so are simctl's
    #[test]
    fn an_open_enum_s_errors_are_judged_in_one_place_each() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        open_arms(&root, &root, &mut found);
        found.sort();
        assert_eq!(found, ["error.rs", "error/device.rs"]);
    }

    #[test]
    fn an_error_of_adb_s_is_judged_unless_only_its_words_say_why() {
        assert_eq!(adb_whose(&AdbError::BinaryNotFound), Some(Cause::Host));
        assert_eq!(adb_whose(&AdbError::Spawn(io())), Some(Cause::Host));
        let malformed = AdbError::Malformed {
            subcommand: "emu avd name".into(),
            detail: "d".into(),
        };
        assert_eq!(adb_whose(&malformed), Some(Cause::Smix));
        let exited = AdbError::NonZeroExit {
            subcommand: "emu avd name".into(),
            serial: None,
            code: 1,
            stderr: "refused".into(),
        };
        assert_eq!(adb_whose(&exited), None);
    }

    #[test]
    fn a_sentence_around_a_tool_s_error_is_judged_as_the_error() {
        let spawn = DeviceControlError::Spawn(io());
        let said = CliError::tool_said(&spawn, spawn.to_string());
        assert_eq!(said.whose(), Cause::Host);
        assert_eq!(said.to_string(), spawn.to_string());
    }

    #[test]
    fn a_room_not_counted_is_judged_from_what_stopped_the_count() {
        let bad = RoomError::BadBudget {
            value: "nope".into(),
        };
        assert_eq!(CliError::room_uncounted(bad).whose(), Cause::Flow);
        let heavy = RoomError::BadHeavyAlone { value: "2".into() };
        assert_eq!(CliError::room_uncounted(heavy).whose(), Cause::Flow);
        let home = RoomError::BadAvdHomeOnly { value: "2".into() };
        assert_eq!(CliError::room_uncounted(home).whose(), Cause::Flow);
        let unread = CliError::room_uncounted(RoomError::MemoryUnread);
        assert_eq!(unread.whose(), Cause::Host);
        assert_eq!(unread.to_string(), RoomError::MemoryUnread.to_string());
        let spawn = DeviceControlError::Spawn(io());
        let unlisted = CliError::room_uncounted(RoomError::Unlisted(&spawn));
        assert_eq!(unlisted.whose(), Cause::Host);
        let exited = DeviceControlError::non_zero_exit("simctl list devices", 1, "refused");
        let unlisted = CliError::room_uncounted(RoomError::Unlisted(&exited));
        assert_eq!(unlisted.whose(), Cause::Unknown);
    }

    #[test]
    fn a_simulator_not_booted_is_judged_from_what_stopped_it() {
        let exited = || DeviceControlError::non_zero_exit("simctl boot", 1, "refused");
        let udid = || "made-up".to_string();
        let cases = [
            (
                BootError::Boot(DeviceControlError::Spawn(io())),
                Cause::Host,
            ),
            (BootError::Boot(exited()), Cause::Unknown),
            (
                BootError::StateUnread {
                    udid: udid(),
                    why: StateUnread::List(DeviceControlError::Spawn(io())),
                },
                Cause::Host,
            ),
            (
                BootError::StateUnread {
                    udid: udid(),
                    why: StateUnread::Missing,
                },
                Cause::Device,
            ),
            (
                BootError::StateUnread {
                    udid: udid(),
                    why: StateUnread::State("Shutting Down".into()),
                },
                Cause::Device,
            ),
            (
                BootError::StillStarting {
                    udid: udid(),
                    boot: exited(),
                },
                Cause::Device,
            ),
            (
                BootError::StartedByAnother {
                    udid: udid(),
                    boot: exited(),
                },
                Cause::Device,
            ),
            (
                BootError::StartUnread {
                    udid: udid(),
                    boot: DeviceControlError::Spawn(io()),
                    list: exited(),
                },
                Cause::Host,
            ),
        ];
        assert_eq!(cases.len(), 8);
        for (e, cause) in cases {
            let said = e.to_string();
            let judged = CliError::not_booted(e);
            assert_eq!(judged.whose(), cause, "{said}");
            assert_eq!(judged.to_string(), said);
        }
    }

    #[test]
    fn a_ledger_s_error_is_the_host_s_unless_the_id_names_no_file() {
        let unread = LeaseError::Io {
            path: "p".into(),
            source: io(),
        };
        let malformed = LeaseError::Malformed {
            path: "p".into(),
            detail: "d".into(),
        };
        let unverifiable = LeaseError::Unverifiable {
            pid: 1,
            why: "no".into(),
        };
        let host = [unread, malformed, unverifiable];
        assert_eq!(host.len(), 3);
        for e in &host {
            assert_eq!(CliError::lease_said(e, e.to_string()).whose(), Cause::Host);
        }
        let bad = LeaseError::BadDeviceId {
            device_id: "a/b".into(),
        };
        let said = CliError::lease_said(&bad, bad.to_string());
        assert_eq!(said.whose(), Cause::Flow);
        assert_eq!(said.to_string(), bad.to_string());
    }
}
