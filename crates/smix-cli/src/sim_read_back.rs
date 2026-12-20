//! What the `sim` commands about a device's power and apps read after
//! they have acted: the package list, the process list, the device list.
//! Each answer is what was read, never that the action returned.

use crate::outcome::{Device, Verified, looked};
use serde_json::json;
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::registry::DeviceKind;
use std::time::Duration;

/// The device a command named, for its result.
pub(crate) fn device(device_ref: &str, id: &str) -> Option<Device> {
    Some(Device {
        id: id.to_string(),
        kind: crate::device_kind_of(device_ref),
    })
}

/// The app in front after a command that may have changed it, where the
/// platform says which: Android's resumed package, `None` inside when
/// nothing is resumed. Neither a simulator nor an iPhone is asked. A read
/// that failed is said on stderr and is not an answer.
pub(crate) async fn front_after(
    kind: DeviceKind,
    control: &dyn smix_sdk::device_control::DeviceControl,
    id: &str,
) -> Option<Option<String>> {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => None,
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
            match control.frontmost_app(id).await {
                Ok(front) => Some(front.map(|f| f.package)),
                Err(e) => {
                    eprintln!("note: which app is in front on {id} was not read: {e}");
                    None
                }
            }
        }
    }
}

/// A read that answers yes or no, held against what was asked for.
fn held(read: Result<bool, String>, want: bool, differs: impl FnOnce() -> String) -> Verified {
    match read {
        Ok(is) if is == want => Verified::read_as_asked(&is),
        Ok(is) => Verified::differs(Cause::Device, ReadValue::flag(is), differs()),
        Err(e) => Verified::unread(format!("the read back failed: {e}")),
    }
}

pub(crate) const NO_PHONE_READ: &str =
    "smix reads no app list from an iPhone: devicectl is only asked to act on one";

/// Whether `app` is installed on the device, held against `want`.
pub(crate) async fn installed(kind: DeviceKind, id: &str, app: &str, want: bool) -> Verified {
    let (read, list) = match kind {
        DeviceKind::Simulator => (
            smix_simctl::SimctlClient::new()
                .app_is_installed(id, app)
                .await
                .map_err(|e| e.to_string()),
            "simctl get_app_container",
        ),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => (
            smix_adb::AdbClient::new()
                .package_installed(id, app)
                .await
                .map_err(|e| e.to_string()),
            "pm list packages",
        ),
        DeviceKind::PhysicalIos => return Verified::unread(NO_PHONE_READ),
    };
    held(read, want, || {
        if want {
            format!("{list} does not list {app} on {id}")
        } else {
            format!("{list} still lists {app} on {id}")
        }
    })
}

/// Whether `app` has no process on the device after it was stopped. A
/// process ends a moment after the call that stopped it has returned, so
/// the list is read until the app is off it or the bound has passed; with
/// the verdict, how long that took.
pub(crate) async fn stopped(kind: DeviceKind, id: &str, app: &str) -> (Verified, Option<Duration>) {
    let differs =
        |list: &str| looked::for_the_bound(format!("{app} is still running on {id} ({list}),"));
    match kind {
        DeviceKind::Simulator => {
            let simctl = &smix_simctl::SimctlClient::new();
            let look = || async move { simctl.app_is_running(id, app).await };
            let read = looked::until(look, |is| !*is).await;
            looked_held(read.map_err(|e| e.to_string()), || {
                differs("the simulator's launchd")
            })
        }
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
            let adb = &smix_adb::AdbClient::new();
            let look = || async move { adb.process_running(id, app).await };
            let read = looked::until(look, |is| !*is).await;
            looked_held(read.map_err(|e| e.to_string()), || differs("pidof"))
        }
        DeviceKind::PhysicalIos => (Verified::unread(NO_PHONE_READ), None),
    }
}

/// A process read until it was gone, with how long it was read.
fn looked_held(
    read: Result<looked::Looked<bool>, String>,
    still_runs: impl Fn() -> String,
) -> (Verified, Option<Duration>) {
    let (read, took) = looked::last_two(read);
    let verified = match read {
        Ok((is @ false, _)) => Verified::read_as_asked(&is),
        Ok((is, previous)) => Unverified::at_the_deadline(
            (&is, previous.as_ref()),
            Cause::Device,
            |is| ReadValue::flag(*is),
            |_| still_runs(),
            |a, b| a == b,
        )
        .into(),
        Err(e) => Verified::unread(format!("the read back failed: {e}")),
    };
    (verified, took)
}

/// Whether simctl lists `udid`, held against `want`.
pub(crate) async fn simulator_exists(
    simctl: &smix_simctl::SimctlClient,
    udid: &str,
    want: bool,
) -> Verified {
    let read = simctl
        .list_devices()
        .await
        .map(|all| all.iter().any(|d| d.udid.eq_ignore_ascii_case(udid)))
        .map_err(|e| e.to_string());
    held(read, want, || {
        if want {
            format!("simctl does not list {udid}")
        } else {
            format!("simctl still lists {udid}")
        }
    })
}

/// Whether simctl says `udid` is booted.
pub(crate) async fn simulator_booted(simctl: &smix_simctl::SimctlClient, udid: &str) -> Verified {
    let state = simctl.list_devices().await.map(|all| {
        all.into_iter()
            .find(|d| d.udid.eq_ignore_ascii_case(udid))
            .map(|d| d.state)
    });
    booted_said(udid, state)
}

fn booted_said(udid: &str, state: Result<Option<String>, impl std::fmt::Display>) -> Verified {
    match state {
        Ok(Some(state)) if state == "Booted" => Verified::read_as_asked(&state),
        Ok(Some(state)) => Verified::differs(
            Cause::Device,
            ReadValue::word(state.clone()),
            format!("simctl says {udid} is {state}"),
        ),
        Ok(None) => Verified::differs(
            Cause::Device,
            ReadValue::of(json!({"listed": false})),
            format!("simctl does not list {udid}"),
        ),
        Err(e) => Verified::unread(format!("the read back failed: {e}")),
    }
}

/// Where the package manager keeps each package: `package:<path>=<name>`
/// lines as `(name, path)`.
pub(crate) fn package_paths(listing: &str) -> Vec<(String, String)> {
    listing
        .lines()
        .filter_map(|line| line.trim().strip_prefix("package:"))
        .filter_map(|row| row.rsplit_once('='))
        .map(|(path, name)| (name.to_string(), path.to_string()))
        .collect()
}

/// The packages an install put in place, from the listing before it and
/// the one after: every install, a reinstall of the same file included,
/// gives the package a new directory.
pub(crate) fn newly_placed(before: &[(String, String)], after: &[(String, String)]) -> Vec<String> {
    after
        .iter()
        .filter(|row| !before.contains(row))
        .map(|(name, _)| name.clone())
        .collect()
}

/// `pm list packages -f` on an Android device.
pub(crate) async fn android_package_paths(serial: &str) -> Result<Vec<(String, String)>, String> {
    smix_adb::AdbClient::new()
        .shell(serial, &["pm", "list", "packages", "-f"])
        .await
        .map(|out| package_paths(&out))
        .map_err(|e| e.to_string())
}

/// What an Android install changed, from the two listings around it:
/// the package it placed, or why none can be named.
pub(crate) fn android_install(
    before: Result<Vec<(String, String)>, String>,
    after: Result<Vec<(String, String)>, String>,
) -> Result<String, Unverified> {
    let before = before
        .map_err(|e| Unverified::unread(format!("the package list was not read before it: {e}")))?;
    let after = after.map_err(|e| Unverified::unread(format!("the read back failed: {e}")))?;
    let placed = newly_placed(&before, &after);
    match placed.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(Unverified::differs(
            Cause::Device,
            ReadValue::flag(false),
            "pm list packages -f shows every package in the same place as before the install",
        )),
        many => Err(Unverified::unread(format!(
            "pm list packages -f shows {} packages moved during the install ({}), so which \
             one this file is cannot be told",
            many.len(),
            many.join(", ")
        ))),
    }
}

/// What has to be read before an install for it to be read back after:
/// on Android, where every package lives; elsewhere nothing.
pub(crate) async fn before_install(
    kind: DeviceKind,
    id: &str,
) -> Result<Vec<(String, String)>, String> {
    match kind {
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => android_package_paths(id).await,
        DeviceKind::Simulator | DeviceKind::PhysicalIos => Ok(Vec::new()),
    }
}

/// The app an install put on the device, as the device now lists it, or
/// why that could not be read.
pub(crate) async fn after_install(
    kind: DeviceKind,
    id: &str,
    app_path: &std::path::Path,
    before: Result<Vec<(String, String)>, String>,
) -> Result<String, Unverified> {
    match kind {
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
            android_install(before, android_package_paths(id).await)
        }
        DeviceKind::Simulator => {
            let bundle = bundle_id_of(app_path).map_err(Unverified::unread)?;
            installed(kind, id, &bundle, true)
                .await
                .split()
                .map(|_| bundle)
        }
        DeviceKind::PhysicalIos => Err(Unverified::unread(NO_PHONE_READ)),
    }
}

/// The bundle id of an `.app` on this Mac, from its `Info.plist`.
pub(crate) fn bundle_id_of(app: &std::path::Path) -> Result<String, String> {
    let plist = app.join("Info.plist");
    let out = std::process::Command::new("plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(&plist)
        .output()
        .map_err(|e| format!("plutil could not be run on {}: {e}", plist.display()))?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !id.is_empty() {
        Ok(id)
    } else {
        Err(format!(
            "plutil found no CFBundleIdentifier in {}: {}",
            plist.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::ReadOutcome;

    fn rows(listing: &str) -> Vec<(String, String)> {
        package_paths(listing)
    }

    const BEFORE: &str = "package:/system/app/Other/Other.apk=com.example.other\n\
                          package:/data/app/~~one==/com.example.app-aa==/base.apk=com.example.app\n";

    #[test]
    fn a_listing_is_read_as_name_and_path() {
        assert_eq!(
            rows(BEFORE)[1],
            (
                "com.example.app".to_string(),
                "/data/app/~~one==/com.example.app-aa==/base.apk".to_string()
            )
        );
        assert_eq!(rows("WARNING: linker\n\n").len(), 0);
    }

    #[test]
    fn a_reinstall_is_the_package_whose_place_changed() {
        let after = BEFORE.replace("~~one==", "~~two==");
        assert_eq!(
            android_install(Ok(rows(BEFORE)), Ok(rows(&after))),
            Ok("com.example.app".to_string())
        );
        let first = format!("{BEFORE}package:/data/app/~~n==/new-1==/base.apk=com.example.new\n");
        assert_eq!(
            android_install(Ok(rows(BEFORE)), Ok(rows(&first))),
            Ok("com.example.new".to_string())
        );
    }

    #[test]
    fn nothing_moved_or_an_unread_list_is_not_an_install_seen() {
        let same = android_install(Ok(rows(BEFORE)), Ok(rows(BEFORE))).unwrap_err();
        assert_eq!(same.read_outcome(), ReadOutcome::Differs);
        assert!(same.why().contains("same place"), "{same:?}");
        let unread = android_install(Ok(rows(BEFORE)), Err("device offline".into())).unwrap_err();
        assert_eq!(unread.read_outcome(), ReadOutcome::Unread);
        assert!(unread.why().contains("device offline"), "{unread:?}");
        let blind = android_install(Err("device offline".into()), Ok(rows(BEFORE))).unwrap_err();
        assert_eq!(blind.read_outcome(), ReadOutcome::Unread);
        assert!(blind.why().contains("before it"), "{blind:?}");
        let both = BEFORE
            .replace("~~one==", "~~two==")
            .replace("/system/", "/product/");
        let two = android_install(Ok(rows(BEFORE)), Ok(rows(&both))).unwrap_err();
        assert_eq!(two.read_outcome(), ReadOutcome::Unread);
        assert!(two.why().contains("2 packages"), "{two:?}");
    }

    #[test]
    fn a_read_is_held_against_what_was_asked() {
        assert_eq!(
            held(Ok(true), true, || unreachable!()),
            Verified::read_in_a_test()
        );
        assert_eq!(
            held(Ok(true), false, || "still there".into()),
            Verified::differs(Cause::Device, ReadValue::flag(true), "still there")
        );
        assert_eq!(
            held(Err("device offline".into()), false, || unreachable!()),
            Verified::unread("the read back failed: device offline")
        );
    }

    #[test]
    fn app_and_device_mismatches_keep_the_observed_values() {
        let cases = [
            (
                held(Ok(true), false, || "w".into()).split().unwrap_err(),
                ReadValue::flag(true),
            ),
            (
                held(Ok(false), true, || "w".into()).split().unwrap_err(),
                ReadValue::flag(false),
            ),
            (
                booted_said("U", Ok::<_, &str>(Some("Shutdown".into())))
                    .split()
                    .unwrap_err(),
                ReadValue::word("Shutdown"),
            ),
            (
                booted_said("U", Ok::<_, &str>(None)).split().unwrap_err(),
                ReadValue::of(json!({"listed": false})),
            ),
            (
                android_install(Ok(rows(BEFORE)), Ok(rows(BEFORE))).unwrap_err(),
                ReadValue::flag(false),
            ),
        ];
        let mut checked = 0;
        for (not, read) in cases {
            assert_eq!(not.read(), Some(&read), "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 5);
    }

    #[tokio::test(start_paused = true)]
    async fn a_stopped_app_s_process_reads_the_same_at_its_last_two_looks() {
        let read = looked::until(|| async { Ok::<_, String>(true) }, |is| !*is).await;
        let (verified, took) = looked_held(read, || "still running".into());
        let not = verified.split().unwrap_err();
        assert_eq!(not.read(), Some(&ReadValue::flag(true)));
        assert_eq!(not.why(), "still running");
        assert!(took.is_some());
        let once = looked::Looked {
            read: true,
            previous: None,
            took: Duration::ZERO,
        };
        let not = looked_held(Ok(once), || "still running".into())
            .0
            .split()
            .unwrap_err();
        assert_eq!((not.whose(), not.last_reads()), (None, None), "{not:?}");
    }

    #[test]
    fn a_process_still_there_fails_the_stop() {
        let verified = held(Ok(true), false, || "still there".into());
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_TERMINATE.done(None, verified),
            "sim terminate",
        );
    }
}
