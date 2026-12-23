//! A bring-up whose phone is no longer to be reached stops where it is: it
//! ends what it runs on this machine, sends the phone nothing more, and says
//! why before anything else.
//!
//! Each case runs the real bring-up in a process of its own with stand-ins
//! for the tools. The question is answered from a file a stand-in takes away.
#![cfg(unix)]

mod standins;

use smix_capsule::runner::{
    BringUpForwardingThrough, RunnerTarget, UpOptions, machine_leases, up_on_with,
};
use smix_lease::Resource;
use standins::{
    CASE, Started, WAITS, a_port_answering_now, a_port_answering_once, bring_up_in, executable,
    gone_within, pids_in, rows,
};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const IPHONE: &str = "00008999-000A11C0FFEE002E";
const ANDROID: &str = "FAKEPHONE07";
const TAKEN: &str = "the registration was taken away";

/// `phone` may be reached while the file `registered` is there.
fn asked_about(phone: &str, root: &Path) {
    let registered = root.join("registered");
    smix_lease::reach::ask_before(
        phone,
        Arc::new(move || match registered.exists() {
            true => Ok(()),
            false => Err(Arc::new(std::io::Error::other(TAKEN))),
        }),
    );
}

fn the_iphone_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    asked_about(IPHONE, &root);
    let port = a_port_answering_once(root.join("forwarder.pids"));
    let result = up_on_with(
        &mut BringUpForwardingThrough(&root.join("forwarder")),
        &machine_leases().expect("a machine directory"),
        &root,
        IPHONE,
        port,
        Some("dev.fixture"),
        Some(&root.join("Runner.xcodeproj")),
        UpOptions::default(),
        RunnerTarget::Physical {
            team: "TEAM000000",
            bundle_prefix: None,
        },
    );
    println!("bring-up ended: {:?}", result.map_err(|e| e.to_string()));
}

#[test]
fn a_build_under_way_is_ended_and_not_tried_again() {
    if std::env::var(CASE).is_ok() {
        return the_iphone_bring_up();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir(root.join("Runner.xcodeproj")).expect("a project to name");
    std::fs::write(root.join("registered"), "").expect("written");
    executable(&root.join("forwarder"), WAITS);
    executable(
        &root.join("xcodebuild"),
        &format!("sleep 1\nrm -f \"$(dirname \"$0\")/registered\"\n{WAITS}"),
    );
    let _started = Started {
        pid_files: vec![root.join("forwarder.pids"), root.join("xcodebuild.pids")],
        children: Vec::new(),
    };
    let said = bring_up_in(
        root,
        "a_build_under_way_is_ended_and_not_tried_again",
        "iphone",
        &[],
    );
    assert!(said.contains(TAKEN), "{said}");
    assert!(said.contains("which was starting the runner"), "{said}");
    for tool in ["xcodebuild", "forwarder"] {
        let pids = pids_in(&root.join(format!("{tool}.pids")));
        assert_eq!(pids.len(), 1, "{tool}: {said}");
        assert!(
            gone_within(pids[0], Duration::from_secs(10)),
            "{tool} still runs: {said}"
        );
    }
    let runners = rows(root, IPHONE, |r| matches!(r, Resource::Runner { .. }));
    assert_eq!(runners, 0, "{said}");
}

fn the_android_bring_up() {
    let root = std::env::current_dir().expect("cwd");
    asked_about(ANDROID, &root);
    let port = a_port_answering_now(false);
    let result = smix_capsule::runner_android::up_with_options(
        &root,
        ANDROID,
        port,
        &smix_capsule::runner_android::UpOptions {
            timeout_secs: 5,
            ..Default::default()
        },
    );
    println!("bring-up ended: {:?}", result.map_err(|e| e.to_string()));
}

/// What adb was asked for the phone when it is taken away at the call whose
/// arguments `at` matches.
fn android_taken_at(test: &str, at: &str) -> (Vec<String>, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::write(root.join("registered"), "").expect("written");
    let apk = root.join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&apk).expect("the APK's directory");
    std::fs::write(apk.join("app-debug-androidTest.apk"), "not an apk").expect("an APK to name");
    let tools = root.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("an SDK");
    let taken = format!("rm -f '{}'", root.join("registered").display());
    executable(
        &tools.join("adb"),
        &format!(
            "echo \"$*\" >> \"$0.trace\"\n\
             case \"$*\" in {at}) {taken} ;; esac\n\
             case \"$*\" in\n\
             version) echo 'Android Debug Bridge version 1.0.41' ;;\n\
             devices*) printf 'List of devices attached\\n{ANDROID}\\tdevice\\n' ;;\n\
             *'am instrument'*) {WAITS} ;;\n\
             *pidof*) exit 1 ;;\n\
             esac"
        ),
    );
    let _started = Started {
        pid_files: vec![tools.join("adb.pids")],
        children: Vec::new(),
    };
    let said = bring_up_in(root, test, "android", &[]);
    let trace = std::fs::read_to_string(tools.join("adb.trace")).expect("adb was asked");
    for pid in pids_in(&tools.join("adb.pids")) {
        assert!(gone_within(pid, Duration::from_secs(10)), "adb still runs");
    }
    let calls = trace.lines().filter(|l| l.contains(ANDROID));
    (calls.map(str::to_string).collect(), said)
}

#[test]
fn an_install_the_phone_was_taken_away_under_is_the_last_thing_sent() {
    if std::env::var(CASE).is_ok() {
        return the_android_bring_up();
    }
    let (calls, said) = android_taken_at(
        "an_install_the_phone_was_taken_away_under_is_the_last_thing_sent",
        "*install*",
    );
    assert!(said.contains(TAKEN), "{said}");
    assert!(
        calls.last().is_some_and(|c| c.contains(" install ")),
        "{calls:#?}\n{said}"
    );
}

// red when what was started is stopped over adb, or the wait goes on
#[test]
fn an_instrumentation_under_way_is_left_and_named() {
    if std::env::var(CASE).is_ok() {
        return the_android_bring_up();
    }
    let (calls, said) = android_taken_at(
        "an_instrumentation_under_way_is_left_and_named",
        "*'am instrument'*",
    );
    assert!(said.contains(TAKEN), "{said}");
    assert!(
        calls.last().is_some_and(|c| c.contains("am instrument")),
        "{calls:#?}\n{said}"
    );
    assert!(
        said.contains(&format!("Left on {ANDROID}: the runner")),
        "{said}"
    );
}

// adb gives the port, and the runner would be started after it
#[test]
fn a_runner_is_not_started_once_its_port_was_forwarded_and_the_phone_lost() {
    if std::env::var(CASE).is_ok() {
        return the_android_bring_up();
    }
    let (calls, said) = android_taken_at(
        "a_runner_is_not_started_once_its_port_was_forwarded_and_the_phone_lost",
        "*' forward tcp:'*",
    );
    assert!(said.contains(TAKEN), "{said}");
    assert!(
        calls.last().is_some_and(|c| c.contains(" forward tcp:")),
        "{calls:#?}\n{said}"
    );
}
