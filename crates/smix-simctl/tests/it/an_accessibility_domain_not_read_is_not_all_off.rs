//! `SimctlClient::accessibility` is off only for a domain `defaults` says is
//! not there; any other failure to read it is the caller's to see.
#![cfg(unix)]

use smix_simctl::{DeviceControlError, SimctlClient};
use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};

const NAME: &str = "an_accessibility_domain_not_read_is_not_all_off::a_failed_read_is_an_error";

#[test]
fn a_failed_read_is_an_error() {
    if let Some(words) = env::var_os("SMIX_TEST_DEFAULTS_SAYS") {
        check(&words.into_string().unwrap());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let xcrun = dir.path().join("xcrun");
    fs::write(
        &xcrun,
        "#!/bin/sh\n\
         case \"$*\" in\n\
         *defaults*) echo \"$SMIX_TEST_DEFAULTS_SAYS\" >&2; exit 1;;\n\
         *increase_contrast) echo disabled;;\n\
         *content_size) echo large;;\n\
         *) exit 99;;\n\
         esac\n",
    )
    .unwrap();
    fs::set_permissions(&xcrun, fs::Permissions::from_mode(0o755)).unwrap();
    for words in ["Domain 'D' not found.", "Process spawn via launchd failed."] {
        let child = Command::new(env::current_exe().unwrap())
            .args(["--exact", NAME, "--nocapture"])
            .env("PATH", dir.path())
            .env("SMIX_TEST_DEFAULTS_SAYS", words)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success(), "{words}: {said}");
        assert!(said.contains("1 passed"), "{words}: {said}");
    }
}

fn check(words: &str) {
    let read = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(SimctlClient::new().accessibility("U"));
    if words.contains("not found") {
        let state = read.expect("a domain nobody wrote is all off");
        assert!(state.switches.iter().all(|(_, on)| !on), "{state:?}");
    } else {
        assert!(
            matches!(&read, Err(DeviceControlError::NonZeroExit { stderr, .. }) if stderr.contains(words)),
            "{read:?}"
        );
    }
}
