//! When `smix sim boot` says a device is booted.
//!
//! An emulator restored from a snapshot can leave adb for a few seconds
//! after it has answered as booted for the whole wait. `booted:` used to
//! be printed straight after the wait, ahead of the adb calls smix makes
//! itself (the unlock, the settings read): a device that left in between
//! was announced by a command that then failed, or by one that exited 0 a
//! moment before the next command found no device. It is said last now,
//! after one more reading that has to come from the kernel the wait saw.

use crate::CliError;
use crate::outcome::{Device, Outcome, Verified, changes, fields};
use smix_error::Cause;
use std::process::ExitCode;

/// How long an emulator found running and not yet booted is given: what
/// one smix starts itself is given.
const FOUND_BOOTING: std::time::Duration = std::time::Duration::from_secs(180);

/// The boot id of an emulator found running, read before smix makes any
/// call of its own on it. One that has not finished booting (another
/// session started it a moment ago), or whose system services do not
/// answer yet, is waited for like one smix started: an unlock or a
/// settings write on a system still coming up is lost.
pub(crate) async fn boot_id_now(serial: &str) -> Result<smix_adb::Held, CliError> {
    let adb = smix_adb::AdbClient::new();
    match adb.boot_reading(serial).await {
        Ok(smix_adb::BootReading::Answer {
            booted: true,
            boot_id,
        }) => {
            let unanswered = adb.unanswered_services(serial).await;
            if unanswered.is_empty() {
                return Ok(smix_adb::Held {
                    boot_id,
                    unanswered,
                });
            }
            wait_found(&adb, serial).await
        }
        Ok(smix_adb::BootReading::Answer { booted: false, .. }) => wait_found(&adb, serial).await,
        Ok(smix_adb::BootReading::NoAnswer) => Err(CliError::said(
            Cause::Device,
            format!("{serial} is listed by adb and gave no boot id when asked"),
        )),
        Err(e) => {
            let said = format!(
                "{serial} is listed by adb and did not answer when asked for its boot id: {e}"
            );
            Err(CliError::adb_said(&e, said))
        }
    }
}

/// Wait for an emulator found running as for one smix started.
async fn wait_found(adb: &smix_adb::AdbClient, serial: &str) -> Result<smix_adb::Held, CliError> {
    // the wait fails one way: the device never held a finished boot
    adb.wait_for_boot(serial, FOUND_BOOTING).await.map_err(|e| {
        CliError::said(
            Cause::Device,
            format!(
                "{serial} is listed by adb and had not finished booting {}s later: {e}",
                FOUND_BOOTING.as_secs()
            ),
        )
    })
}

/// `verified` of a boot that held and answered as the same kernel after
/// smix's own calls: as asked once every service the wait asks answered,
/// otherwise not read, naming the ones that did not.
fn services_said(
    device: &str,
    serial: &str,
    unanswered: &[smix_adb::Service],
    reading: &smix_adb::BootReading,
) -> Verified {
    if unanswered.is_empty() {
        return Verified::read_as_asked(reading);
    }
    let named: Vec<String> = unanswered
        .iter()
        .map(|s| format!("`dumpsys {}`", s.name()))
        .collect();
    Verified::unread(format!(
        "{serial} held a finished boot and {} did not answer before the boot's time ran \
         out, so the system services commands go through may not be up; \
         `smix sim boot --device {device}` asks again",
        named.join(" and ")
    ))
}

/// Why a device that came up is not reported as booted: one of smix's own
/// calls on it failed. The device was not stopped, and the sentence says so.
fn own_call_failed(id: &str, what: &str, e: &dyn std::fmt::Display) -> String {
    format!(
        "{id} is not reported as booted because {what}: {e}. It is still running, and what \
         the device ledger says about who started it is unchanged"
    )
}

/// What the boot of an emulator left to say once it is up.
pub(crate) struct Booted {
    /// The boot it held, or why it did not come up.
    pub(crate) seen: Result<smix_adb::Held, CliError>,
    /// Why the process of an emulator smix started was not recorded.
    pub(crate) unrecorded: Option<String>,
}

/// Do what smix does to an emulator once it is up, then read it once more
/// and say `booted:` only if the kernel `seen` still answers as booted.
/// `avd_unread` is why the AVD of an emulator found running was not read;
/// the result carries it as `avdUnread`.
pub(crate) async fn finish_emulator(
    simctl: &smix_simctl::SimctlClient,
    device: &str,
    serial: &str,
    booted: Booted,
    unlock_pin: Option<&str>,
    avd_unread: Option<String>,
) -> Result<ExitCode, CliError> {
    let acted_on = crate::sim_read_back::device(device, serial);
    let Booted { seen, unrecorded } = booted;
    // said before any call below can fail: the process is outside smix's
    // reach whether or not the boot is said
    if let Some(why) = &unrecorded {
        warn_unrecorded(why);
    }
    let unrecorded = unrecorded.as_deref();
    let seen = match seen {
        Ok(id) => id,
        Err(e) => return Err(not_said(acted_on, e, unrecorded)),
    };
    if let Err(e) = crate::boot_unlock::leave_unlocked(serial, unlock_pin).await {
        let why = own_call_failed(serial, "its lock screen is still in the way", &e);
        let locked = crate::boot_unlock::still_locked(&e, why);
        return Err(not_said(acted_on, locked, unrecorded));
    }
    let not_read_back =
        match crate::settings_cmd::defaults::apply_at_boot(simctl, device, serial).await {
            Ok(rows) => rows,
            Err(e) => {
                let why = own_call_failed(serial, SETTINGS, &e);
                return Err(not_said(acted_on, CliError::said_of(&e, why), unrecorded));
            }
        };
    let again = |why: String| {
        format!(
            "{serial} answered as booted and, read once more after smix's own calls \
             on it, {why}. It is not reported as booted; \
             `smix sim boot --device {device}` reads it again"
        )
    };
    let read = smix_adb::AdbClient::new().boot_reading(serial).await;
    let held = match &read {
        // the device reads as another boot, or as none
        Ok(reading) => smix_adb::same_boot(&seen.boot_id, reading)
            .map(|()| reading)
            .map_err(|why| CliError::said(Cause::Device, again(why))),
        Err(e) => Err(CliError::adb_said(
            e,
            again(format!("it did not answer: {e}")),
        )),
    };
    match held {
        Ok(reading) => {
            println!("booted: {serial}");
            let verified = services_said(device, serial, &seen.unanswered, reading);
            let mut after = fields!({ "bootId": seen.boot_id });
            if let Some(why) = avd_unread {
                after.insert("avdUnread".into(), why.into());
            }
            let result = boot_result(acted_on, verified, &not_read_back).after(&after);
            with_unrecorded(result, unrecorded).print();
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => Err(not_said(acted_on, e, unrecorded)),
    }
}

/// A boot whose emulator process was not recorded says why in its result,
/// said or not: smix will not end that process by its pid.
fn with_unrecorded(result: Outcome, unrecorded: Option<&str>) -> Outcome {
    match unrecorded {
        Some(why) => result.with(&fields!({ "processNotRecorded": why })),
        None => result,
    }
}

/// Say on stderr why the emulator's process was not recorded; the line
/// written is returned.
fn warn_unrecorded(why: &str) -> String {
    let line = format!("warning: {why}");
    eprintln!("{line}");
    line
}

const SETTINGS: &str = "its settings were not read, or did not take this machine's defaults";

/// Do what smix does to a simulator once it is up, then say `booted:` with
/// what the device list says of it.
pub(crate) async fn finish_simulator(
    simctl: &smix_simctl::SimctlClient,
    device: &str,
    udid: &str,
) -> Result<ExitCode, CliError> {
    let acted_on = crate::sim_read_back::device(device, udid);
    if let Err(e) = crate::boot_record::enforce_registered_locale(simctl, device, udid).await {
        let why = own_call_failed(udid, "its registered locale was not put in place", &e);
        return Err(not_said(acted_on, CliError::said_of(&e, why), None));
    }
    let not_read_back =
        match crate::settings_cmd::defaults::apply_at_boot(simctl, device, udid).await {
            Ok(rows) => rows,
            Err(e) => {
                let why = own_call_failed(udid, SETTINGS, &e);
                return Err(not_said(acted_on, CliError::said_of(&e, why), None));
            }
        };
    let verified = crate::sim_read_back::simulator_booted(simctl, udid).await;
    println!("booted: {udid}");
    boot_result(acted_on, verified, &not_read_back).print();
    Ok(ExitCode::SUCCESS)
}

/// A boot said as the device read, with the defaults not read back beside it.
fn boot_result(
    acted_on: Option<Device>,
    verified: Verified,
    not_read_back: &[crate::settings_cmd::miss::Miss],
) -> Outcome {
    changes::SIM_BOOT
        .done(acted_on, verified)
        .misses(not_read_back)
}

/// The boot is not said: the result carries why and whose failure
/// `error` is, and the command fails with the same sentence. An emulator
/// process that was not recorded is in it too.
fn not_said(device: Option<Device>, error: CliError, unrecorded: Option<&str>) -> CliError {
    with_unrecorded(not_said_result(device, &error), unrecorded)
        .noted()
        .print();
    error
}

/// The result of a boot that is not said: a default setting that reads
/// otherwise fails it as that reading, with every row.
fn not_said_result(device: Option<Device>, error: &CliError) -> Outcome {
    let why = error.to_string();
    let rows = error.misses();
    if rows.is_empty() {
        return changes::SIM_BOOT
            .done(device, Verified::unread(why.clone()))
            .failed(error.whose(), why);
    }
    let read = crate::settings_cmd::result::read_as_asked(&(), rows);
    changes::SIM_BOOT
        .done(device, read.reworded(|_| why))
        .misses(rows)
}

#[cfg(test)]
mod tests {
    use super::{
        CliError, Verified, changes, not_said_result, services_said, warn_unrecorded,
        with_unrecorded,
    };
    use smix_adb::{BootReading, Service};

    #[test]
    fn a_process_not_recorded_is_warned_of_with_its_reason() {
        assert_eq!(
            warn_unrecorded("which process emulator-6562 is was not recorded"),
            "warning: which process emulator-6562 is was not recorded"
        );
    }

    #[test]
    fn a_process_not_recorded_is_in_the_boot_s_result() {
        let result = changes::SIM_BOOT.done(None, Verified::unread("not read"));
        let said = with_unrecorded(result, Some("which process emulator-6562 is"));
        let json = serde_json::to_value(&said).expect("a result serializes");
        assert_eq!(json["processNotRecorded"], "which process emulator-6562 is");
        let result = changes::SIM_BOOT.done(None, Verified::unread("not read"));
        let json = serde_json::to_value(with_unrecorded(result, None)).expect("serializes");
        assert_eq!(json.get("processNotRecorded"), None);
    }

    #[test]
    fn a_silent_service_leaves_the_boot_ok_and_unverified_naming_only_it() {
        let reading = BootReading::Answer {
            booted: true,
            boot_id: "id-a".into(),
        };
        let named = |s: Service| format!("`dumpsys {}`", s.name());
        for silent in Service::ALL {
            let verified = services_said("made-up", "emulator-6554", &[silent], &reading);
            let said = changes::SIM_BOOT.done(None, verified);
            let json = serde_json::to_value(&said).expect("a result serializes");
            assert_eq!(json["ok"], true, "{json}");
            assert_eq!(json["verified"], false, "{json}");
            let why = json["why"].as_str().expect("a reason");
            let others: Vec<Service> = Service::ALL.into_iter().filter(|s| *s != silent).collect();
            assert_eq!(others.len(), Service::ALL.len() - 1);
            assert!(why.contains(&named(silent)), "{why}");
            for other in others {
                assert!(!why.contains(&named(other)), "{why}");
            }
            assert!(why.contains("smix sim boot --device made-up"), "{why}");
        }
        let all = services_said("made-up", "emulator-6554", &[], &reading);
        let json = serde_json::to_value(changes::SIM_BOOT.done(None, all)).expect("serializes");
        assert_eq!(json["verified"], true, "{json}");
        assert!(json["why"].is_null(), "{json}");
    }

    /// A boot whose default setting reads otherwise fails as that reading:
    /// its cause, the value read and every row.
    #[test]
    fn a_boot_failed_by_a_default_that_reads_otherwise_says_what_was_read() {
        use crate::settings_cmd::key::{Key, Value};
        use crate::settings_cmd::miss::Miss;
        use smix_driver::looked::Unverified;
        use smix_error::Cause;
        use smix_runner_wire::ReadValue;
        let rows = [
            Miss::of(
                Key::Language,
                &Value::Text("ja".into()),
                Unverified::unread("no read"),
            ),
            Miss::of(
                Key::Appearance,
                &Value::Text("dark".into()),
                Unverified::differs(Cause::Device, ReadValue::word("light"), "reads light"),
            ),
        ];
        let inner = CliError::missed(Cause::Device, "U: no read; reads light", &rows);
        let error = CliError::said_of(&inner, "U is not reported as booted");
        let json = serde_json::to_value(not_said_result(None, &error)).expect("serializes");
        assert_eq!(json["ok"], false, "{json}");
        assert_eq!(json["cause"], "device", "{json}");
        assert_eq!(json["readOutcome"], "differs", "{json}");
        assert_eq!(json["read"], "light", "{json}");
        assert_eq!(json["why"], "U is not reported as booted", "{json}");
        assert_eq!(json["misses"].as_array().map(Vec::len), Some(2), "{json}");
        let plain = CliError::said(Cause::Device, "it went away");
        let json = serde_json::to_value(not_said_result(None, &plain)).expect("serializes");
        assert_eq!(json["readOutcome"], "unread", "{json}");
        assert!(json.get("misses").is_none(), "{json}");
    }

    /// Defaults none of which reads otherwise leave a boot as the device
    /// read it, and are carried beside it.
    #[test]
    fn a_boot_carries_the_defaults_it_did_not_read_back() {
        let rows = [crate::settings_cmd::defaults::tests::unread()];
        let reading = BootReading::Answer {
            booted: true,
            boot_id: "id-a".into(),
        };
        let silent = [Service::ALL[0]];
        for (unanswered, outcome) in [(&[][..], "matched"), (&silent[..], "unread")] {
            let verified = services_said("made-up", "emulator-6554", unanswered, &reading);
            let json = serde_json::to_value(super::boot_result(None, verified, &rows))
                .expect("a result serializes");
            assert_eq!(json["ok"], true, "{json}");
            assert_eq!(json["readOutcome"], outcome, "{json}");
            let misses = json["misses"].as_array().expect("misses");
            assert_eq!(misses.len(), 1, "{json}");
            assert_eq!(misses[0]["readOutcome"], "unread", "{json}");
            assert_eq!(misses[0]["setting"], "language", "{json}");
        }
    }
}
