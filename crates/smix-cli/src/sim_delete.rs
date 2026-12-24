//! `smix sim delete`: remove a simulator or AVD that `smix sim create` made.
//!
//! Deleting takes the whole device and everything on it, so it is held to
//! three facts, each read before anything is removed: smix made the
//! device, it is not running, and nobody holds it. A fact that cannot be
//! read refuses the delete as firmly as one that says no.

use smix_lease::owners::created::{created, forget_created};
use smix_runner_wire::ReadValue;

use crate::CliError;
use smix_error::Cause;

/// The device a delete removes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// A simulator, by UDID.
    Ios(String),
    /// An AVD, by name.
    Avd(String),
}

impl Target {
    fn id(&self) -> &str {
        match self {
            Target::Ios(id) | Target::Avd(id) => id,
        }
    }
}

/// May the device be deleted, given what was read about it?
///
/// `holder` is the live process that holds the device, said the way a
/// person can recognise it.
fn may_delete(
    device: &str,
    created: Result<bool, CliError>,
    running: Result<bool, CliError>,
    holder: Result<Option<String>, CliError>,
) -> Result<(), CliError> {
    // a fact that could not be read: whose that failure is
    let unknown = |what: String, e: CliError| {
        let said = format!("cannot tell {what}: {e}; {device} was not deleted");
        Err(CliError::said_of(&e, said))
    };
    match created {
        Err(e) => return unknown(format!("whether smix made {device}"), e),
        Ok(false) => {
            // the caller named a device smix has no record of making
            return Err(CliError::said(
                Cause::Flow,
                format!(
                    "{device} was not made by `smix sim create`: smix sim delete only removes \
                     a device smix sim create made"
                ),
            ));
        }
        Ok(true) => {}
    }
    match running {
        Err(e) => return unknown(format!("whether {device} is running"), e),
        Ok(true) => {
            return Err(CliError::said(
                Cause::Device,
                format!(
                    "{device} is running; shut it down first: smix sim shutdown --device {device}"
                ),
            ));
        }
        Ok(false) => {}
    }
    match holder {
        Err(e) => unknown(format!("who holds {device}"), e),
        // another process of this machine holds it
        Ok(Some(h)) => Err(CliError::host(format!(
            "{device} is held by {h}; smix sim delete does not remove a device somebody holds"
        ))),
        Ok(None) => Ok(()),
    }
}

/// A record of a device smix made that failed, in its own words.
fn record(e: smix_lease::owners::created::RecordError) -> CliError {
    let said = e.to_string();
    CliError::record_said(&e, said)
}

/// Which device `device` names: one smix made, by its UDID or AVD name,
/// or a registered alias for one.
fn target(machine: &std::path::Path, device: &str) -> Result<Target, CliError> {
    if let Some(c) = created(machine, device).map_err(record)? {
        return Ok(match c.platform.as_str() {
            "android" => Target::Avd(device.to_string()),
            _ => Target::Ios(device.to_string()),
        });
    }
    let reg = crate::load_registry().registry;
    let Some(sim) = reg.lookup(device) else {
        return Ok(Target::Ios(device.to_string()));
    };
    match sim.kind {
        smix_simctl::registry::DeviceKind::Emulator => sim
            .avd_name()
            .map(|n| Target::Avd(n.to_string()))
            // this machine's registry has the emulator and not its AVD
            .ok_or_else(|| CliError::host(format!("{device} is registered without an AVD name, so smix cannot tell which AVD to delete"))),
        _ => Ok(Target::Ios(sim.udid.clone())),
    }
}

async fn is_running(simctl: &smix_simctl::SimctlClient, t: &Target) -> Result<bool, CliError> {
    match t {
        Target::Ios(udid) => {
            let devices = simctl.list_devices().await?;
            // its running state is only said of a device smix made, and
            // this one is gone from the tool's list
            let d = devices
                .iter()
                .find(|d| d.udid.eq_ignore_ascii_case(udid))
                .ok_or_else(|| {
                    CliError::said(Cause::Device, format!("simctl does not list {udid}"))
                })?;
            Ok(d.state != "Shutdown")
        }
        // one that runs while adb does not list it is running
        Target::Avd(name)
            if smix_adb::process_of_avd(name)
                .map_err(CliError::host)?
                .is_some() =>
        {
            Ok(true)
        }
        Target::Avd(name) => smix_adb::AdbClient::new()
            .avd_is_running(name)
            .map_err(|e| match e {
                // this machine's adb gave no list
                smix_adb::AvdUnknown::AdbNotAsked { .. } => CliError::host(e.to_string()),
                // an emulator that does not say which AVD it is
                smix_adb::AvdUnknown::Unnamed { .. } => {
                    CliError::said(Cause::Device, e.to_string())
                }
            }),
    }
}

fn holder_of(t: &Target) -> Result<Option<String>, CliError> {
    match t {
        Target::Ios(udid) => {
            // no place for the ledgers, or a ledger that could not be read
            let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
            smix_lease::holder::foreign_holder(&leases, udid)
                .map(|h| h.map(|p| format!("pid {} ({})", p.pid, p.cmd)))
                .map_err(|e| CliError::host(e.to_string()))
        }
        // a ledger is kept per serial, and an AVD that is not running has
        // none; one that is running was refused before this is asked
        Target::Avd(_) => Ok(None),
    }
}

pub(crate) async fn run(simctl: &smix_simctl::SimctlClient, device: &str) -> Result<(), CliError> {
    let machine = smix_lease::store::machine_root()
        .ok_or_else(|| CliError::host("no machine directory: set HOME or SMIX_MACHINE_DIR"))?;
    let t = target(&machine, device)?;
    let made = created(&machine, t.id())
        .map(|c| c.is_some())
        .map_err(record);
    let running = is_running(simctl, &t).await;
    let holder = if matches!(running, Ok(false)) {
        holder_of(&t)
    } else {
        Ok(None)
    };
    may_delete(device, made, running, holder)?;
    match &t {
        Target::Ios(udid) => simctl.delete_device(udid).await?,
        Target::Avd(name) => delete_avd(name)?,
    }
    forget_created(&machine, t.id()).map_err(record)?;
    // a deleted simulator has no keyboard set on
    smix_lease::owners::keyboard::forget_set(&machine, t.id()).map_err(record)?;
    forget_registered(&t)?;
    println!("deleted: {device}");
    let (acted_on, verified) = match &t {
        Target::Ios(udid) => (
            Some(crate::outcome::Device {
                id: udid.clone(),
                kind: smix_simctl::registry::DeviceKind::Simulator,
            }),
            crate::sim_read_back::simulator_exists(simctl, udid, false).await,
        ),
        // an AVD that is off is not a device anything can address
        Target::Avd(name) => (None, avd_is_gone(name)),
    };
    crate::outcome::changes::SIM_DELETE
        .done(acted_on, verified)
        .print();
    Ok(())
}

/// Whether the AVD's own file is gone from where avdmanager keeps it.
fn avd_is_gone(name: &str) -> crate::outcome::Verified {
    use crate::outcome::Verified;
    let Some(home) = crate::register_emulator::avd_home() else {
        return Verified::unread("neither ANDROID_AVD_HOME nor HOME is set".to_string());
    };
    gone_at(&home.join(format!("{name}.ini")))
}

/// Whether `ini`, an AVD's own file, is gone.
fn gone_at(ini: &std::path::Path) -> crate::outcome::Verified {
    use crate::outcome::Verified;
    let there = ini.exists();
    if there {
        Verified::differs(
            Cause::Host,
            ReadValue::flag(there),
            format!("{} is still there", ini.display()),
        )
    } else {
        Verified::read_as_asked(&there)
    }
}

fn delete_avd(name: &str) -> Result<(), CliError> {
    use smix_adb::avd::AvdDeleteError as E;
    // each of the three is something this machine lacks
    let sdk = smix_adb::sdk_root()
        .ok_or_else(|| CliError::host("no Android SDK found: set ANDROID_HOME"))?;
    let manager = smix_adb::avd::AvdManager::in_sdk(&sdk)
        .ok_or_else(|| CliError::host(format!("this SDK has no avdmanager ({})", sdk.display())))?;
    let home = crate::register_emulator::avd_home()
        .ok_or_else(|| CliError::host("neither ANDROID_AVD_HOME nor HOME is set"))?;
    manager.delete(name, &home).map_err(|e| {
        let said = e.to_string();
        match e {
            // the tool did not start, a file of this machine's was not
            // read, or the tool ended in success and the file is there
            E::CannotRun(_) | E::Unverified { .. } | E::Left { .. } => CliError::host(said),
            E::Refused { .. } => CliError::unjudged(
                "a typed reason from avdmanager for the AVD it did not delete",
                said,
            ),
        }
    })
}

/// Drop the registry's names for a device that no longer exists.
fn forget_registered(t: &Target) -> Result<(), CliError> {
    let reg = crate::load_registry().registry;
    let aliases: Vec<String> = reg
        .all()
        .filter(|(_, s)| match t {
            Target::Ios(udid) => s.udid.eq_ignore_ascii_case(udid),
            Target::Avd(name) => s.avd_name() == Some(name.as_str()),
        })
        .map(|(a, _)| a.to_string())
        .collect();
    if aliases.is_empty() {
        return Ok(());
    }
    let path = crate::registry_path()?;
    for alias in aliases {
        smix_simctl::registry::SimRegistry::unregister(&path, &alias)?;
        println!("forgot `{alias}` in {}", path.display());
    }
    crate::host::forget();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read that failed, as a file of this machine's that was not read.
    fn unread(why: &str) -> CliError {
        CliError::host(why)
    }

    fn refusal(
        created: Result<bool, CliError>,
        running: Result<bool, CliError>,
        holder: Result<Option<String>, CliError>,
    ) -> CliError {
        may_delete("dev-1", created, running, holder).expect_err("this delete should be refused")
    }

    fn refused(
        created: Result<bool, CliError>,
        running: Result<bool, CliError>,
        holder: Result<Option<String>, CliError>,
    ) -> String {
        refusal(created, running, holder).to_string()
    }

    #[test]
    fn each_refusal_says_whose_failure_it_is() {
        let exited = || {
            CliError::from(smix_simctl::DeviceControlError::non_zero_exit(
                "simctl list",
                1,
                "refused",
            ))
        };
        let all = [
            (refusal(Ok(false), Ok(false), Ok(None)), Cause::Flow),
            (refusal(Ok(true), Ok(true), Ok(None)), Cause::Device),
            (
                refusal(Ok(true), Ok(false), Ok(Some("pid 42 (smix)".into()))),
                Cause::Host,
            ),
            // a fact that was not read is whose the failed read is
            (
                refusal(Err(unread("unreadable")), Ok(false), Ok(None)),
                Cause::Host,
            ),
            (
                refusal(
                    Ok(true),
                    Err(CliError::said(Cause::Device, "not listed")),
                    Ok(None),
                ),
                Cause::Device,
            ),
            (refusal(Ok(true), Err(exited()), Ok(None)), Cause::Unknown),
            (
                refusal(Ok(true), Ok(false), Err(unread("unreadable"))),
                Cause::Host,
            ),
        ];
        let mut judged = 0;
        for (refused, cause) in all {
            assert_eq!(refused.whose(), cause, "{refused}");
            judged += 1;
        }
        assert_eq!(judged, 7);
    }

    #[test]
    fn a_device_smix_made_that_is_off_and_free_is_deleted() {
        assert!(may_delete("dev-1", Ok(true), Ok(false), Ok(None)).is_ok());
    }

    #[test]
    fn a_device_smix_did_not_make_is_refused() {
        let why = refused(Ok(false), Ok(false), Ok(None));
        assert!(
            why.contains("only removes a device smix sim create made"),
            "{why}"
        );
        assert!(why.contains("dev-1"), "{why}");
    }

    #[test]
    fn not_knowing_who_made_it_is_refused() {
        let why = refused(Err(unread("record unreadable")), Ok(false), Ok(None));
        assert!(
            why.contains("whether smix made") && why.contains("record unreadable"),
            "{why}"
        );
    }

    #[test]
    fn a_running_device_is_refused_with_the_shutdown_to_run() {
        let why = refused(Ok(true), Ok(true), Ok(None));
        assert!(why.contains("smix sim shutdown --device dev-1"), "{why}");
    }

    #[test]
    fn not_knowing_whether_it_runs_is_refused() {
        let why = refused(
            Ok(true),
            Err(unread("simctl does not list dev-1")),
            Ok(None),
        );
        assert!(
            why.contains("whether dev-1 is running") && why.contains("simctl does not list"),
            "{why}"
        );
    }

    #[test]
    fn a_held_device_is_refused_and_the_holder_named() {
        let why = refused(
            Ok(true),
            Ok(false),
            Ok(Some("pid 42 (smix run a.yaml)".into())),
        );
        assert!(why.contains("held by pid 42 (smix run a.yaml)"), "{why}");
    }

    #[test]
    fn not_knowing_who_holds_it_is_refused() {
        let why = refused(Ok(true), Ok(false), Err(unread("ledger unreadable")));
        assert!(
            why.contains("who holds dev-1") && why.contains("ledger unreadable"),
            "{why}"
        );
    }

    #[test]
    fn a_record_says_which_platform_a_device_is_on() {
        let dir = tempfile::tempdir().unwrap();
        smix_lease::owners::created::record_created(dir.path(), "avd-1", "android").unwrap();
        smix_lease::owners::created::record_created(dir.path(), "U-1", "ios").unwrap();
        assert_eq!(
            target(dir.path(), "avd-1").unwrap(),
            Target::Avd("avd-1".into())
        );
        assert_eq!(
            target(dir.path(), "U-1").unwrap(),
            Target::Ios("U-1".into())
        );
    }

    #[test]
    fn an_avd_file_still_there_fails_the_delete() {
        use crate::outcome::{changes, held::result_fails_on_what_it_read};
        let there = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        result_fails_on_what_it_read(
            changes::SIM_DELETE.done(None, gone_at(&there)),
            "sim delete",
        );
        let gone = there.with_file_name("no-such-avd.ini");
        assert_eq!(gone_at(&gone), crate::outcome::Verified::read_in_a_test());
    }
}
