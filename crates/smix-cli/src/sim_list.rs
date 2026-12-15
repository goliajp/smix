//! `smix sim list`: every simulator and Android device this host can see.

use smix_simctl::{DeviceControlError, SimctlDevice};

use crate::outcome::{device_kind_word, print_read};
use crate::{CliError, android_devices, load_registry, may_ask_release};
use smix_error::Cause;
use smix_simctl::registry::DeviceKind;

mod form_factor;

/// List every device smix can drive — simulators and Android both.
///
/// This listed simulators only, which read as "smix has no Android
/// devices" to anyone who ran it with an emulator attached, right after
/// `sim register --kind emulator` had accepted that same emulator. A
/// catalogue command that omits half the catalogue is worse than one
/// that does not exist: it answers the question wrongly instead of
/// sending you to ask elsewhere.
///
/// The JSON is an object whose `devices` holds a row per device. Android
/// rows are not dressed in simctl's clothes — there is no runtime
/// identifier on an emulator, and inventing one would make the listing
/// agree with a schema by lying about the device.
async fn cmd_sim_list(json: bool) -> Result<(), CliError> {
    let simulators = crate::host_view::simulators().await;
    let devices: &[SimctlDevice] = simulators.unwrap_or_default();
    let simulators_unread = simulators
        .err()
        .and_then(|e| not_listed(e, cfg!(target_os = "macos")));
    let (android, android_unread) = match android_devices() {
        Ok(listed) => (listed, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    // an adb that gave no list is not asked again for the names
    let unread = if android_unread.is_none() {
        names_unread()
    } else {
        Vec::new()
    };
    let not_listed = with_android(simulators_unread, android_unread);
    let unread_of = |serial: &str| {
        unread
            .iter()
            .find(|(s, _)| s == serial)
            .map(|(_, why)| why.as_str())
    };
    let outside = crate::fence::unanswered::unanswered(
        devices
            .iter()
            .filter(|d| d.state == "Booted")
            .map(|d| d.udid.as_str())
            .chain(
                android
                    .iter()
                    .filter(|a| crate::fence::unanswered::is_running_emulator(&a.serial, &a.state))
                    .map(|a| a.serial.as_str()),
            ),
    );
    let is_outside = |id: &str| outside.iter().any(|o| o.eq_ignore_ascii_case(id));
    if json {
        let mut all: Vec<serde_json::Value> = Vec::new();
        for d in devices {
            let mut v = serde_json::to_value(d)
                .map_err(|e| CliError::said(Cause::Smix, format!("serialize: {e}")))?;
            if let Some(obj) = v.as_object_mut() {
                obj.insert("id".into(), d.udid.as_str().into());
                obj.insert(
                    "kind".into(),
                    device_kind_word(DeviceKind::Simulator).into(),
                );
                obj.insert("platform".into(), "ios".into());
                obj.insert("startedOutsideSmix".into(), is_outside(&d.udid).into());
                if let Some(form) = form_factor::of_simulator(&d.device_type_identifier) {
                    obj.insert("formFactor".into(), form.into());
                }
            }
            all.push(v);
        }
        for a in &android {
            let kind = if smix_simctl::registry::is_emulator_serial(&a.serial) {
                DeviceKind::Emulator
            } else {
                DeviceKind::PhysicalAndroid
            };
            let mut row = serde_json::json!({
                "id": a.serial,
                "kind": device_kind_word(kind),
                "platform": "android",
                "udid": a.serial,
                "name": if a.model.is_empty() { a.serial.clone() } else { a.model.clone() },
                "state": a.state,
                "release": release_of(a),
                "registered": a.registered,
                "startedOutsideSmix": is_outside(&a.serial),
            });
            if let Some(why) = unread_of(&a.serial) {
                row["avdUnread"] = why.into();
            }
            // only a device smix may ask, and only while adb can reach it
            if may_ask_release(&a.serial, a.registered)
                && a.state == "device"
                && let Some(form) = said_or_warned(smix_adb::listing::form_factor(&a.serial))
            {
                row["formFactor"] = form.into();
            }
            all.push(row);
        }
        let fields = crate::outcome::fields!({ "devices": all });
        if let Some(why) = not_listed {
            return Err(why.beside(fields));
        }
        print_read(true, &fields);
        return Ok(());
    }
    // Compact human-readable table.
    println!("{:<40} {:<28} {:<10} RUNTIME", "UDID", "NAME", "STATE");
    for d in devices {
        let runtime_short = d
            .runtime_identifier
            .rsplit('.')
            .next()
            .unwrap_or(d.runtime_identifier.as_str());
        println!(
            "{:<40} {:<28} {:<10} {runtime_short}",
            d.udid, d.name, d.state
        );
    }
    for a in &android {
        let name = if a.model.is_empty() {
            a.serial.as_str()
        } else {
            a.model.as_str()
        };
        let release = if !may_ask_release(&a.serial, a.registered) {
            "Android (not registered; smix does not address it)".to_string()
        } else {
            match release_of(a) {
                r if r.is_empty() => "Android".to_string(),
                r => format!("Android-{r}"),
            }
        };
        let unread = unread_of(&a.serial)
            .map_or_else(String::new, |why| format!(" (AVD name unread: {why})"));
        println!(
            "{:<40} {:<28} {:<10} {release}{unread}",
            a.serial, name, a.state
        );
    }
    if let Some(report) = crate::fence::unanswered::report(&outside) {
        println!("\n{report}");
    }
    not_listed.map_or(Ok(()), Err)
}

/// The failure of a list without its simulators. Off a Mac a host with no
/// `xcrun` has no simulators, and nothing was left unread; on a Mac what
/// simctl did not list is not "none".
fn not_listed(e: &DeviceControlError, on_a_mac: bool) -> Option<CliError> {
    if !on_a_mac && no_xcrun(e) {
        eprintln!("no Xcode on this host (xcrun not found), so no iOS simulators are listed");
        return None;
    }
    Some(CliError::tool_said(
        e,
        format!("the iOS simulators are not in this list: simctl could not list them: {e}"),
    ))
}

/// The failure of the whole list: `simulators` is what [`not_listed`] says,
/// `android` an adb that gave no list, which did not say there are no
/// Android devices. Neither half hides the other's.
fn with_android(
    simulators: Option<CliError>,
    android: Option<smix_adb::AdbError>,
) -> Option<CliError> {
    let Some(e) = android else {
        return simulators;
    };
    let android = format!("the Android devices are not in this list: adb could not list them: {e}");
    Some(CliError::host(match simulators {
        Some(simulators) => format!("{android}\n{simulators}"),
        None => android,
    }))
}

/// The emulators whose AVD name could not be read, each with why. Each
/// is still listed, marked; the name read ends at its bound, so one
/// console that does not answer holds the listing up no longer than that.
fn names_unread() -> Vec<(String, String)> {
    let named = smix_adb::AdbClient::new().listed_emulators();
    smix_adb::listing::empty_without_adb(named)
        .unwrap_or_else(|e| {
            eprintln!(
                "warning: which emulators did not say their AVD name was not read ({e}); \
                 no row is marked"
            );
            Vec::new()
        })
        .into_iter()
        .filter_map(|d| Some((d.serial, d.name_unread?.to_string())))
        .collect()
}

/// The OS release a device reports; empty when it does not say, and
/// when it did not answer in time, which is said on stderr. Each listing
/// reads it once per device.
fn release_of(a: &crate::device_resolve::AndroidDevice) -> String {
    said_or_warned(a.release.clone().map(Some)).unwrap_or_default()
}

/// What a device said, or `None` with a line on stderr saying it did not
/// answer: the row is still listed, without that field.
fn said_or_warned<T>(read: Result<Option<T>, smix_adb::listing::ShellUnanswered>) -> Option<T> {
    read.unwrap_or_else(|unanswered| {
        eprintln!("warning: {unanswered}; that field is left out of its row");
        None
    })
}

/// Whether `simctl` could not be run because `xcrun` is not installed.
fn no_xcrun(e: &DeviceControlError) -> bool {
    matches!(e, DeviceControlError::Spawn(io) if io.kind() == std::io::ErrorKind::NotFound)
}

/// `smix sim list`: what the platform reports, or with `--registered`
/// what smix has recorded.
pub(crate) async fn run(json: bool, registered: bool) -> Result<(), CliError> {
    if registered {
        cmd_sim_list_registered(json)
    } else {
        cmd_sim_list(json).await
    }
}

/// The devices smix has records for, and where each record lives.
fn cmd_sim_list_registered(json: bool) -> Result<(), CliError> {
    let view = load_registry();
    let machine = smix_simctl::registry::SimRegistry::machine_dir();
    if json {
        let rows = view
            .registry
            .all()
            .map(|(alias, sim)| {
                let mut row = serde_json::json!({
                    "id": sim.udid,
                    "alias": alias,
                    "udid": sim.udid,
                    "name": sim.device_name,
                    "kind": device_kind_word(sim.kind),
                    "runtime": sim.runtime,
                    "destructiveOptIn": sim.destructive_opt_in,
                    // Where the record is, not just what it says. The
                    // question this command exists to answer is whether
                    // two checkouts see the same devices, and a row
                    // that does not say where it came from cannot
                    // answer it.
                    "scope": match view.unmigrated.get(alias) {
                        Some(p) => serde_json::json!({"checkout": p.display().to_string()}),
                        None => serde_json::json!({"machine": machine.as_ref().map(|m| m.display().to_string())}),
                    },
                });
                // shown when the device has one; a file that does not read is not none
                if let Some(prefix) = crate::stored_prefix::stored(sim.kind, &sim.udid)? {
                    row["runnerBundlePrefix"] = prefix.into();
                }
                Ok(row)
            })
            .collect::<Result<Vec<serde_json::Value>, String>>()
            // a file under this machine's directory that does not read as a prefix
            .map_err(CliError::host)?;
        print_read(true, &crate::outcome::fields!({ "devices": rows }));
        return Ok(());
    }
    if view.registry.sims().is_empty() {
        println!("no devices recorded — `smix sim register <alias> --device <udid>`");
        return Ok(());
    }
    println!("{:<20} {:<40} {:<10} SCOPE", "ALIAS", "UDID", "KIND");
    for (alias, sim) in view.registry.all() {
        let scope = match view.unmigrated.get(alias) {
            Some(p) => p.display().to_string(),
            None => "machine".to_string(),
        };
        println!(
            "{:<20} {:<40} {:<10} {scope}",
            alias,
            sim.udid,
            format!("{:?}", sim.kind).to_lowercase()
        );
    }
    if !view.unmigrated.is_empty() {
        println!();
        println!(
            "{} record(s) live in a checkout and are invisible from anywhere \
             else — `smix lease migrate` folds them in",
            view.unmigrated.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spawn(kind: std::io::ErrorKind) -> DeviceControlError {
        DeviceControlError::Spawn(std::io::Error::from(kind))
    }

    #[test]
    fn a_missing_xcrun_is_no_simulators_only_off_a_mac() {
        let missing = spawn(std::io::ErrorKind::NotFound);
        assert!(not_listed(&missing, false).is_none());
        let said = not_listed(&missing, true).expect("a Mac's simulators were not read");
        assert_eq!(said.whose(), Cause::Host);
        assert!(
            said.to_string().contains("not in this list"),
            "what is missing from the list is not said: {said}"
        );
    }

    // red when one half's failure takes the place of the other's
    #[test]
    fn both_halves_not_read_are_both_said() {
        let ran_out = || smix_adb::AdbError::TimedOut {
            subcommand: "devices -l".into(),
            serial: None,
            after: smix_adb::bounded::SERVER_BOUND,
        };
        let simulators = || not_listed(&spawn(std::io::ErrorKind::PermissionDenied), true);
        let both = with_android(simulators(), Some(ran_out())).expect("neither was read");
        assert_eq!(both.whose(), Cause::Host);
        for half in ["the Android devices are", "the iOS simulators are"] {
            let said = format!("{half} not in this list");
            assert!(both.to_string().contains(&said), "{both}");
        }
        assert!(with_android(None, None).is_none());
        let one = with_android(simulators(), None).expect("one was not read");
        assert!(!one.to_string().contains("Android"), "{one}");
    }

    #[test]
    fn any_other_failure_is_said_on_either() {
        let refused = spawn(std::io::ErrorKind::PermissionDenied);
        for on_a_mac in [false, true] {
            let said = not_listed(&refused, on_a_mac).expect("the list was not read");
            assert_eq!(said.whose(), Cause::Host);
        }
    }
}
