//! A device list simctl refused to give is told apart, in the type, from a
//! list simctl gave and smix could not read; the message stays the words
//! both printed before they were apart.
#![cfg(unix)]

use smix_simctl::DeviceControlError;
use smix_simctl::devices::{list_blocking, runtime_for_device};
use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn a_device_list_simctl_refused_says_it_exited() {
    if env::var_os("SMIX_TEST_SIMCTL_LIST_REFUSED").is_some() {
        check_lists();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let xcrun = dir.path().join("xcrun");
    // the second call answers 0 with text that is not the list
    fs::write(
        &xcrun,
        "#!/bin/sh\n\
         test \"$*\" = 'simctl list devices -j' || exit 99\n\
         if test -e answered; then echo 'not json'; exit 0; fi\n\
         echo 'answered' > answered\n\
         echo '  CoreSimulatorService connection became invalid.  ' >&2; exit 3\n",
    )
    .unwrap();
    fs::set_permissions(&xcrun, fs::Permissions::from_mode(0o755)).unwrap();
    let child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "a_device_list_simctl_refused_says_it_exited::a_device_list_simctl_refused_says_it_exited",
            "--nocapture",
        ])
        .env("PATH", dir.path())
        .current_dir(dir.path())
        .env("SMIX_TEST_SIMCTL_LIST_REFUSED", "1")
        .status()
        .unwrap();
    assert!(child.success());
}

fn check_lists() {
    let refused = list_blocking();
    let Err(e @ DeviceControlError::ListExited { code, stderr, .. }) = &refused else {
        panic!("simctl exiting 3 is a list it refused, got {refused:?}");
    };
    assert_eq!(*code, Some(3));
    assert_eq!(stderr, "CoreSimulatorService connection became invalid.");
    assert_eq!(
        e.to_string(),
        "list devices returned malformed output: CoreSimulatorService connection became invalid."
    );
    let unread = runtime_for_device("READY");
    assert!(
        matches!(&unread, Err(DeviceControlError::Malformed { subcommand, .. }) if subcommand == "list devices"),
        "simctl exiting 0 with text that is not the list is an answer smix could not read, \
         got {unread:?}"
    );
}
