//! A device control, or an adb or devicectl call, that takes something from
//! a device does it without asking: the asking is `App`'s and the guard's.
//! So every place in production code that has one in its hands is named here
//! with why no phone loses anything by it, and a new one is red.

use std::path::Path;

use super::app_methods_that_ask::{code, rust_files};

/// How a bare control comes into a file's hands.
const MADE: [&str; 3] = [
    "AndroidDeviceControl::new(",
    "AndroidDeviceControl::with_client(",
    "DevicectlClient::new(",
];

/// The calls that take something away.
const TAKES: [&str; 8] = [
    ".uninstall(",
    ".clear_app_sandbox(",
    ".user_defaults_delete(",
    ".privacy_reset_all(",
    ".keychain_reset(",
    ".pm_clear(",
    "packages::uninstall(",
    "DevicectlVerb::Uninstall",
];

/// A file, why what it has is all right, and what it has how many times.
type Known = (&'static str, &'static str, &'static [(&'static str, usize)]);

const KNOWN: [Known; 23] = [
    (
        "smix-adapter-maestro/src/entry/prepare.rs",
        "given to an `App`, which asks",
        &[("DevicectlClient::new(", 1)],
    ),
    (
        "smix-capsule/src/runner/uninstall.rs",
        "removes smix's own runner, from a simulator alone",
        &[(".uninstall(", 1)],
    ),
    (
        "smix-capsule/src/runner_android/down.rs",
        "removes smix's own test package",
        &[("packages::uninstall(", 1)],
    ),
    (
        "smix-cli/src/app_data_cmd.rs",
        "the control is from `device_for`, guarded, after `guard_destructive`",
        &[(".clear_app_sandbox(", 1), (".uninstall(", 1)],
    ),
    (
        "smix-cli/src/cmd/sim_app.rs",
        "reads the app in front; the keychain is a simulator's, after `guard_destructive`",
        &[("AndroidDeviceControl::new(", 1), (".keychain_reset(", 1)],
    ),
    (
        "smix-cli/src/cmd/sim_io.rs",
        "a screenshot, and opening or closing a port",
        &[
            ("AndroidDeviceControl::new(", 2),
            ("DevicectlClient::new(", 1),
        ],
    ),
    (
        "smix-cli/src/lock_cmd.rs",
        "holds the lease while the screen is lit or kept on",
        &[("AndroidDeviceControl::new(", 2)],
    ),
    (
        "smix-cli/src/navigation_cmd.rs",
        "holds the lease while the navigation mode is set",
        &[("AndroidDeviceControl::new(", 1)],
    ),
    (
        "smix-cli/src/notification_cmd/android.rs",
        "lights the screen",
        &[("AndroidDeviceControl::new(", 1)],
    ),
    (
        "smix-cli/src/outcome/held/a_phone_s_stop.rs",
        "a test: the stop goes through a stand-in runner, and the made-up phone is never asked",
        &[("DevicectlClient::new(", 1)],
    ),
    (
        "smix-cli/src/permission_cmd.rs",
        "one permission by name, which is not asked for",
        &[("AndroidDeviceControl::new(", 1)],
    ),
    (
        "smix-cli/src/sim_split.rs",
        "launches two apps side by side",
        &[("AndroidDeviceControl::new(", 1)],
    ),
    (
        "smix-cli/src/terminate_cmd.rs",
        "reads the app in front",
        &[("AndroidDeviceControl::new(", 1)],
    ),
    (
        "smix-sdk/src/android_device/control.rs",
        "the control itself: the hands",
        &[(".pm_clear(", 1), (".uninstall(", 1)],
    ),
    (
        "smix-sdk/src/app/connect.rs",
        "made inside the guard",
        &[("AndroidDeviceControl::new(", 1)],
    ),
    (
        "smix-sdk/src/app/lifecycle.rs",
        "`App` sends through its guarded control, and asks before the first",
        &[
            (".clear_app_sandbox(", 1),
            (".keychain_reset(", 1),
            (".privacy_reset_all(", 1),
            (".uninstall(", 2),
            (".user_defaults_delete(", 1),
        ],
    ),
    (
        "smix-sdk/src/app/lifecycle/clear_data.rs",
        "`App` sends through its guarded control, and asks before the first",
        &[(".clear_app_sandbox(", 2)],
    ),
    (
        "smix-sdk/src/device_control/for_kind.rs",
        "a phone's is put behind the guard here; the other one is an emulator's",
        &[
            ("AndroidDeviceControl::new(", 2),
            ("DevicectlClient::new(", 1),
        ],
    ),
    (
        "smix-sdk/src/devicectl_device/control.rs",
        "the control itself: the hands",
        &[("DevicectlVerb::Uninstall", 1)],
    ),
    (
        "smix-sdk/src/ios_device.rs",
        "the simulator's control",
        &[
            (".clear_app_sandbox(", 1),
            (".keychain_reset(", 1),
            (".privacy_reset_all(", 1),
            (".uninstall(", 1),
            (".user_defaults_delete(", 1),
        ],
    ),
    (
        "smix-sdk/src/leased.rs",
        "hands on to the control it was made over",
        &[
            (".clear_app_sandbox(", 1),
            (".keychain_reset(", 1),
            (".privacy_reset_all(", 1),
            (".uninstall(", 1),
            (".user_defaults_delete(", 1),
        ],
    ),
    (
        "smix-sdk/src/user_state.rs",
        "the guard, after it asked",
        &[
            (".clear_app_sandbox(", 1),
            (".keychain_reset(", 1),
            (".privacy_reset_all(", 1),
            (".uninstall(", 1),
            (".user_defaults_delete(", 1),
        ],
    ),
    (
        "smix-simctl/src/devicectl.rs",
        "the words of the command line",
        &[("DevicectlVerb::Uninstall", 1)],
    ),
];

fn found() -> Vec<(String, &'static str, usize)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for krate in std::fs::read_dir(&crates).expect("the crates directory") {
        let src = krate.expect("a crate").path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    assert!(files.len() > 400, "walked {} files", files.len());
    let mut found = Vec::new();
    for file in files {
        let named = file.strip_prefix(&crates).expect("under crates");
        let named = named.to_str().expect("a utf-8 path");
        // a test module in a file of its own; one at the end of a file is
        // cut off with the rest of it
        if named.ends_with("tests.rs") || file.components().any(|part| part.as_os_str() == "tests")
        {
            continue;
        }
        let code = code(&file);
        for what in MADE.into_iter().chain(TAKES) {
            let times = code.matches(what).count();
            if times > 0 {
                found.push((named.to_string(), what, times));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn every_bare_control_in_production_code_is_a_known_place() {
    let mut known: Vec<(String, &str, usize)> = KNOWN
        .iter()
        .flat_map(|(file, _, has)| has.iter().map(|(what, n)| (file.to_string(), *what, *n)))
        .collect();
    known.sort();
    let found = found();
    let new: Vec<_> = found.iter().filter(|f| !known.contains(f)).collect();
    let gone: Vec<_> = known.iter().filter(|k| !found.contains(k)).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "not named above, so say why it needs no opt-in or ask for one: {new:#?}\n\
         named above and no longer there: {gone:#?}"
    );
}
