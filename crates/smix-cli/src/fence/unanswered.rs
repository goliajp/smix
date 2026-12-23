//! Running devices that smix did not boot and nobody has claimed — the
//! ones a script or a bare command started, which the runtime fence will
//! refuse to drive. Named by `smix sim list` and `smix doctor`.

use crate::readiness::Status;

/// Of `running` (simulator UDIDs and emulator serials that are on), the
/// ones the ledger has no owner for. A ledger that cannot be opened names
/// none: these two commands report, and the refusal itself reads the
/// ledger again when it matters.
pub(crate) fn unanswered<'a>(running: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return Vec::new();
    };
    running
        .into_iter()
        .filter(|id| smix_capsule::device_fence::refusal(&leases, id).is_some())
        .map(str::to_string)
        .collect()
}

/// Whether an `adb devices` row is a running emulator — the only Android
/// devices the fence is about; a phone is registered on its own route.
pub(crate) fn is_running_emulator(serial: &str, state: &str) -> bool {
    serial.starts_with("emulator-") && state == "device"
}

/// The running simulators, and what is said of them when simctl gave no
/// list.
pub(super) fn running_simulators(
    booted: Result<Vec<String>, &smix_simctl::DeviceControlError>,
) -> (Vec<String>, Option<String>) {
    match booted {
        Ok(on) => (on, None),
        Err(e) => (
            Vec::new(),
            Some(format!(
                "whether a simulator runs outside smix was not read: simctl could not list them: {e}"
            )),
        ),
    }
}

/// The running emulators in what adb `listed`, and what is said of them
/// when adb gave no list.
pub(super) fn running_emulators(
    listed: Result<Vec<(String, String, String)>, smix_adb::AdbError>,
) -> (Vec<String>, Option<String>) {
    match smix_adb::listing::empty_without_adb(listed) {
        Ok(rows) => {
            let running = rows
                .into_iter()
                .filter(|(serial, state, _)| is_running_emulator(serial, state))
                .map(|(serial, _, _)| serial);
            (running.collect(), None)
        }
        Err(e) => (
            Vec::new(),
            Some(format!(
                "whether an emulator runs outside smix was not read: {e}"
            )),
        ),
    }
}

/// `smix doctor`'s line: the devices `outside` smix, and what of them was
/// not read.
pub(super) fn verdict(outside: &[String], unread: &[String]) -> (Status, String) {
    let unread = (!unread.is_empty()).then(|| unread.join("\n  "));
    match (report(outside), unread) {
        (Some(report), Some(unread)) => (Status::Blocked, format!("{report}\n  {unread}")),
        (Some(report), None) => (Status::Blocked, report),
        (None, Some(unread)) => (Status::Skipped, unread),
        (None, None) => (
            Status::Ok,
            "every running device was started or claimed through smix".into(),
        ),
    }
}

/// The paragraph that follows a device list when some are unanswered.
pub(crate) fn report(ids: &[String]) -> Option<String> {
    let first = ids.first()?;
    Some(format!(
        "not started by smix and not claimed, so smix will not drive them: {}\n  \
         take one on (logged): smix lease claim --device {first} --reason \"<why>\"\n  \
         or have whoever started it stop it, then `smix sim boot` it",
        ids.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_adb::AdbError;

    fn row(serial: &str, state: &str) -> (String, String, String) {
        (serial.into(), state.into(), String::new())
    }

    // red when a list that ran out of time is read as an empty one
    #[test]
    fn a_list_that_ran_out_of_time_is_said_as_not_read() {
        let (running, unread) = running_emulators(Err(AdbError::TimedOut {
            subcommand: "devices -l".into(),
            serial: None,
            after: smix_adb::bounded::SERVER_BOUND,
        }));
        assert!(running.is_empty(), "{running:?}");
        assert_eq!(
            unread.as_deref(),
            Some(
                "whether an emulator runs outside smix was not read: adb devices -l did not \
                 answer in 30 s"
            )
        );
        let listed = vec![
            row("emulator-6554", "device"),
            row("emulator-6556", "offline"),
            row("R0000000001", "device"),
        ];
        assert_eq!(
            running_emulators(Ok(listed)),
            (vec!["emulator-6554".to_string()], None)
        );
        // a machine with no adb runs no emulator
        assert_eq!(
            running_emulators(Err(AdbError::BinaryNotFound)),
            (Vec::new(), None)
        );
    }

    #[test]
    fn the_check_is_ok_only_when_everything_was_read_and_accounted_for() {
        let outside = ["emulator-6554".to_string()];
        let unread = ["not read".to_string()];
        let (status, said) = verdict(&outside, &unread);
        assert_eq!(status, Status::Blocked);
        assert!(
            said.contains("emulator-6554") && said.ends_with("\n  not read"),
            "{said}"
        );
        let (status, said) = verdict(&outside, &[]);
        assert_eq!(status, Status::Blocked);
        assert!(!said.contains("not read"), "{said}");
        assert_eq!(verdict(&[], &unread), (Status::Skipped, "not read".into()));
        assert_eq!(verdict(&[], &[]).0, Status::Ok);
    }
}
