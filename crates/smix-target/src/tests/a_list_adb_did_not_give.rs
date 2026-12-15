//! An emulator alias while adb gives no list is not an AVD that is not
//! running, and adb is not asked again for what it did not say.

use std::sync::atomic::Ordering::Relaxed;

use smix_simctl::registry::EmulatorAddress;

use super::{Fake, host};
use crate::{AdbError, Ask, Host, TargetError};

fn is_unread<T: std::fmt::Debug>(got: Result<T, TargetError>) {
    let Err(e @ TargetError::AdbUnanswered { .. }) = &got else {
        panic!("a list adb did not give was read: {got:?}");
    };
    let said = e.to_string();
    assert!(
        said.contains("pixel") && said.contains("did not answer in 30 s"),
        "{said}"
    );
}

#[test]
fn an_alias_has_no_address_and_no_runner_port_and_adb_is_asked_once() {
    let silent = Fake {
        adb_silent: true,
        ..Fake::default()
    };
    let ledgers = tempfile::tempdir().expect("a temp dir is available in tests");
    let ledger = smix_lease::store::LeaseDir::at(ledgers.path());
    let h = Host::with(super::registry(), Some(ledger), &silent);
    is_unread(h.address("pixel"));
    is_unread(h.port(&Ask {
        device: Some("pixel"),
        ..Ask::default()
    }));
    assert!(h.adb_knows("emulator-6554").is_err());
    assert!(
        h.names("pixel").contains("emulator-6554"),
        "what is recorded"
    );
    let asked = [&silent.asked_live, &silent.asked_listed, &silent.asked_adb];
    assert_eq!(asked.map(|n| n.load(Relaxed)), [1, 0, 0]);
}

/// The second look, for an AVD the first did not show.
#[test]
fn a_second_look_that_failed_is_not_the_first_one_s_answer() {
    let fake = Fake {
        second_look_fails: Some(super::ran_out),
        ..Fake::default()
    };
    let h = host(&fake);
    is_unread(h.address("pixel"));
    assert!(h.adb_unread().is_some());
    let no_adb = Fake {
        second_look_fails: Some(|| AdbError::BinaryNotFound),
        ..Fake::default()
    };
    let h = host(&no_adb);
    let got = h.address("pixel");
    assert!(
        matches!(
            &got,
            Err(TargetError::Emulator {
                address: EmulatorAddress::NotRunning { .. },
                ..
            })
        ),
        "{got:?}"
    );
    assert!(h.adb_unread().is_none());
}
