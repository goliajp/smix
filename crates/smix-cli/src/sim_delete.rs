//! `smix sim delete`: remove a simulator or AVD that `smix sim create` made.
//!
//! Deleting takes the whole device and everything on it, so it is held to
//! three facts, each read before anything is removed: smix made the
//! device, it is not running, and nobody holds it. A fact that cannot be
//! read refuses the delete as firmly as one that says no.

use smix_lease::owners::created::{created, forget_created};

use crate::CliError;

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
    created: Result<bool, String>,
    running: Result<bool, String>,
    holder: Result<Option<String>, String>,
) -> Result<(), String> {
    let unknown =
        |what: String, e: String| Err(format!("cannot tell {what}: {e}; {device} was not deleted"));
    match created {
        Err(e) => return unknown(format!("whether smix made {device}"), e),
        Ok(false) => {
            return Err(format!(
                "{device} was not made by `smix sim create`: smix sim delete only removes \
                 a device smix sim create made"
            ));
        }
        Ok(true) => {}
    }
    match running {
        Err(e) => return unknown(format!("whether {device} is running"), e),
        Ok(true) => {
            return Err(format!(
                "{device} is running; shut it down first: smix sim shutdown --device {device}"
            ));
        }
        Ok(false) => {}
    }
    match holder {
        Err(e) => unknown(format!("who holds {device}"), e),
        Ok(Some(h)) => Err(format!(
            "{device} is held by {h}; smix sim delete does not remove a device somebody holds"
        )),
        Ok(None) => Ok(()),
    }
}

/// Which device `device` names: one smix made, by its UDID or AVD name,
/// or a registered alias for one.
fn target(machine: &std::path::Path, device: &str) -> Result<Target, String> {
    if let Some(c) = created(machine, device)? {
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
            .ok_or_else(|| format!("{device} is registered without an AVD name, so smix cannot tell which AVD to delete")),
        _ => Ok(Target::Ios(sim.udid.clone())),
    }
}

async fn is_running(simctl: &smix_simctl::SimctlClient, t: &Target) -> Result<bool, String> {
    match t {
        Target::Ios(udid) => {
            let devices = simctl.list_devices().await.map_err(|e| e.to_string())?;
            let d = devices
                .iter()
                .find(|d| d.udid.eq_ignore_ascii_case(udid))
                .ok_or_else(|| format!("simctl does not list {udid}"))?;
            Ok(d.state != "Shutdown")
        }
        Target::Avd(name) => smix_adb::AdbClient::new().avd_is_running(name),
    }
}

fn holder_of(t: &Target) -> Result<Option<String>, String> {
    match t {
        Target::Ios(udid) => {
            let leases = smix_capsule::runner::machine_leases()?;
            smix_lease::holder::foreign_holder(&leases, udid)
                .map(|h| h.map(|p| format!("pid {} ({})", p.pid, p.cmd)))
                .map_err(|e| e.to_string())
        }
        // a ledger is kept per serial, and an AVD that is not running has
        // none; one that is running was refused before this is asked
        Target::Avd(_) => Ok(None),
    }
}

pub(crate) async fn run(simctl: &smix_simctl::SimctlClient, device: &str) -> Result<(), CliError> {
    let fail = CliError::Other;
    let machine = smix_lease::store::machine_root()
        .ok_or_else(|| fail("no machine directory: set HOME or SMIX_MACHINE_DIR".into()))?;
    let t = target(&machine, device).map_err(fail)?;
    let made = created(&machine, t.id()).map(|c| c.is_some());
    let running = is_running(simctl, &t).await;
    let holder = if running == Ok(false) {
        holder_of(&t)
    } else {
        Ok(None)
    };
    may_delete(device, made, running, holder).map_err(fail)?;
    match &t {
        Target::Ios(udid) => simctl.delete_device(udid).await?,
        Target::Avd(name) => delete_avd(name).map_err(fail)?,
    }
    forget_created(&machine, t.id()).map_err(fail)?;
    // a deleted simulator has no keyboard set on
    smix_lease::owners::keyboard::forget_set(&machine, t.id()).map_err(fail)?;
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
        return Verified::No("neither ANDROID_AVD_HOME nor HOME is set".to_string());
    };
    let ini = home.join(format!("{name}.ini"));
    let there = ini.exists();
    if there {
        Verified::No(format!("{} is still there", ini.display()))
    } else {
        Verified::read_as_asked(&there)
    }
}

fn delete_avd(name: &str) -> Result<(), String> {
    let sdk = smix_adb::sdk_root().ok_or("no Android SDK found: set ANDROID_HOME")?;
    let manager = smix_adb::avd::AvdManager::in_sdk(&sdk)
        .ok_or_else(|| format!("this SDK has no avdmanager ({})", sdk.display()))?;
    let home =
        crate::register_emulator::avd_home().ok_or("neither ANDROID_AVD_HOME nor HOME is set")?;
    manager.delete(name, &home)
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
        smix_simctl::registry::SimRegistry::unregister(&path, &alias)
            .map_err(|e| CliError::Other(e.to_string()))?;
        println!("forgot `{alias}` in {}", path.display());
    }
    crate::host::forget();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(
        created: Result<bool, String>,
        running: Result<bool, String>,
        holder: Result<Option<String>, String>,
    ) -> String {
        may_delete("dev-1", created, running, holder).expect_err("this delete should be refused")
    }

    #[test]
    fn a_device_smix_made_that_is_off_and_free_is_deleted() {
        assert_eq!(may_delete("dev-1", Ok(true), Ok(false), Ok(None)), Ok(()));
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
        let why = refused(Err("record unreadable".into()), Ok(false), Ok(None));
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
        let why = refused(Ok(true), Err("simctl does not list dev-1".into()), Ok(None));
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
        let why = refused(Ok(true), Ok(false), Err("ledger unreadable".into()));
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
        assert_eq!(target(dir.path(), "avd-1"), Ok(Target::Avd("avd-1".into())));
        assert_eq!(target(dir.path(), "U-1"), Ok(Target::Ios("U-1".into())));
    }
}
