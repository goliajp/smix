//! A simulator setting `defaults` could not read is said to be unread.
//!
//! `sim settings` took any failure of `defaults` for a key nobody had
//! written: with CoreSimulator not answering it listed every switch as off,
//! the text size as large and the hour cycle as the region's, and exited 0.
//! A setting put back to the region's own was forgotten the same way, so a
//! delete that failed passed. Only `defaults` saying the key or its domain
//! is not there means that.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};

const REFUSED: &str = "Process spawn via launchd failed.";

/// The four reads `sim settings` makes, by what only that one has in it.
const READS: [&str; 4] = [
    "defaults\\ read\\ -g",
    "defaults\\ read\\ com.apple.Accessibility",
    "defaults\\ read\\ com.apple.UIKit",
    "defaults\\ read\\ com.apple.uikitservices",
];

/// How `defaults` says a key or a domain is not there, on iOS 26 and 27.
const ABSENT: [&str; 4] = [
    "The domain/default pair of (D, K) does not exist",
    "Domain (D) not found.",
    "Could not find key 'K' in domain 'D'.",
    "Domain 'D' not found.",
];

/// A booted simulator whose `defaults` answers by `arms`, then says every
/// key is absent in the words `absent`.
fn host(tag: &str, arms: &str, absent: &str) -> Host {
    let host = Host::new(tag);
    std::fs::write(host.at("on"), "").expect("the temp dir is writable");
    host.xcrun(&format!(
        "{arms}\n\
         simctl\\ spawn*defaults\\ write*) exit 0;;\n\
         simctl\\ spawn*defaults*) echo \"{absent}\" >&2; exit 1;;\n{}",
        simulator(&host)
    ));
    host
}

#[test]
fn a_read_that_failed_fails_the_listing() {
    let mut read = 0;
    for part in READS {
        for failure in [
            format!("echo '{REFUSED}' >&2; exit 1"),
            // what a program that never started leaves: no words at all
            "exit 255".to_owned(),
        ] {
            let arm = format!("simctl\\ spawn*{part}*) {failure};;");
            let host = host("setting-unread", &arm, ABSENT[0]);
            let out = host.run(&["sim", "settings", "--device", SIMULATOR]);
            let said = text(&out);
            assert_ne!(out.status.code(), Some(0), "{part}, {failure}: {said}");
            assert!(
                !said.contains("reduce-motion"),
                "settings were listed though {part} failed: {said}"
            );
            assert!(
                !failure.contains(REFUSED) || said.contains(REFUSED),
                "{part}: the reason is not said: {said}"
            );
            assert!(
                host.asked_xcrun()
                    .iter()
                    .any(|l| l.contains(&part.replace('\\', ""))),
                "{part} was never asked"
            );
            read += 1;
        }
    }
    assert_eq!(read, 8);
}

#[test]
fn a_key_nobody_wrote_is_the_default() {
    for absent in ABSENT {
        let host = host("setting-absent", "", absent);
        let out = host.run(&["sim", "settings", "--device", SIMULATOR, "--json"]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{absent}: {said}");
        let listed: serde_json::Value =
            serde_json::from_slice(&out.stdout).expect("one JSON object");
        let listed = listed.to_string();
        for part in ["\"reduce-motion\":false", "\"text-size\":\"large\""] {
            assert!(listed.contains(part), "{absent}: no {part} in {listed}");
        }
    }
}

#[test]
fn a_setting_put_back_is_forgotten_only_when_the_delete_says_so() {
    let args = ["sim", "settings", "--device", SIMULATOR, "hour-cycle=auto"];
    let refuses = format!("simctl\\ spawn*defaults\\ delete*) echo '{REFUSED}' >&2; exit 1;;");
    let refused = host("setting-kept", &refuses, ABSENT[0]);
    let out = refused.run(&args);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(said.contains(REFUSED), "{said}");

    for absent in ABSENT {
        let host = host("setting-forgotten", "", absent);
        let out = host.run(&args);
        assert_eq!(out.status.code(), Some(0), "{absent}: {}", text(&out));
        let deleted = host
            .asked_xcrun()
            .iter()
            .filter(|l| l.contains("defaults delete -g"))
            .count();
        assert_eq!(deleted, 2, "{absent}");
    }
}
