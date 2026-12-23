//! `smix sim terminate --signal KILL` when it does not do it: what it says,
//! whose failure that is, and whether the signal was sent. The device is
//! the stand-in of `terminate_by_signal`.

use super::a_device_change_is_read_back::{Host, OFFLINE, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_value_typed_for_another_kind_of_device_is_a_usage_error::a_host;
use super::every_command_answers_in_json::EMULATOR;
use super::terminate_by_signal::{APP, Device, SIGNALED, kill_with, newest_pid, two_processes};
use serde_json::{Value, json};

const STOPPED: &str =
    include_str!("../../../smix-adb/tests/fixtures/exit-info-36.1-force-stop.txt");

/// The failure printed with `--json`, after its sentence was found on
/// stderr and its exit code is the one of a command that did not do it.
/// `signalled` is what it says was sent, held to what the adb was asked.
fn failed(device: &Device, cause: &str, message: &str) -> Value {
    let said = kill_with(device, &["--json"]);
    assert_eq!(said.out.status.code(), Some(1), "{}", text(&said.out));
    let answer = object(&said.out, "a signal that did not do it");
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["verb"], "sim terminate", "{answer}");
    assert_eq!(answer["message"], message, "{answer}");
    assert_eq!(answer["cause"], cause, "{answer}");
    let stderr = String::from_utf8_lossy(&said.out.stderr);
    assert!(stderr.contains(&format!("error: {message}")), "{stderr}");
    let sent = answer["signalled"].as_array().expect("the pids").len();
    let refused = usize::from(device.kill != "exit 0");
    assert_eq!(sent, said.signals().len() - refused, "{:?}", said.asked);
    assert!(!said.ended_another_way(), "{:?}", said.asked);
    answer
}

#[test]
fn an_app_that_is_not_running_is_a_failure_and_is_sent_nothing() {
    let device = Device {
        pidof: "exit 1".into(),
        ..Device::default()
    };
    let answer = failed(
        &device,
        "app",
        &format!("{APP} is not running on {EMULATOR}, so no signal was sent"),
    );
    assert_eq!(answer["code"], "APP_NOT_RUNNING", "{answer}");
    assert_eq!(answer["signalled"], json!([]), "{answer}");
}

#[test]
fn without_a_root_shell_nothing_is_sent_and_the_image_to_use_is_named() {
    let mut driven = 0;
    for root in [
        "echo '/system/bin/sh: su: inaccessible or not found' >&2; exit 127",
        "echo 'su: setgid failed: Operation not permitted' >&2; exit 1",
        "echo 2000",
    ] {
        let device = Device {
            root,
            ..Device::default()
        };
        let answer = failed(
            &device,
            "device",
            &format!(
                "{EMULATOR} gives no root shell, and only root may send a signal to {APP}, so \
                 none was sent and {APP} was left as it is. Use an emulator image with Google \
                 APIs and without the Play Store"
            ),
        );
        assert_eq!(answer["code"], "DRIVER_ERROR", "{answer}");
        assert_eq!(answer["signalled"], json!([]), "{answer}");
        driven += 1;
    }
    assert_eq!(driven, 3);
}

/// An answer that is no uid has not said whether there is a root shell.
#[test]
fn an_answer_that_is_no_uid_is_not_a_device_without_a_root_shell() {
    let device = Device {
        root: "echo not-a-uid",
        ..Device::default()
    };
    let answer = failed(
        &device,
        "smix",
        &format!(
            "adb shell su 0 id -u returned malformed output: {EMULATOR}: expected a UID, got \
             \"not-a-uid\\n\""
        ),
    );
    assert_eq!(answer["signalled"], json!([]), "{answer}");
}

/// A device that did not answer has not said it has no root shell.
#[test]
fn a_device_that_does_not_answer_is_not_one_without_a_root_shell() {
    let device = Device {
        root: OFFLINE,
        ..Device::default()
    };
    let answer = failed(
        &device,
        "unknown",
        "adb shell su 0 id -u exited 1: error: device offline\n",
    );
    assert_eq!(answer["signalled"], json!([]), "{answer}");
}

#[test]
fn a_pidof_that_lists_no_pids_sends_nothing() {
    let device = Device {
        pidof: "echo not-a-pid".into(),
        ..Device::default()
    };
    failed(
        &device,
        "smix",
        &format!("`pidof {APP}` said \"not-a-pid\", so no signal was sent"),
    );
}

#[test]
fn a_signal_that_did_not_arrive_says_which_did() {
    let device = Device {
        kill: "case \"$*\" in *900002) echo 'kill: 900002: No such process' >&2; exit 1;; esac; \
               exit 0",
        ..two_processes()
    };
    let answer = failed(
        &device,
        "unknown",
        &format!(
            "no signal reached pid 900002 of {APP}: adb shell su 0 kill -9 900002 exited 1: kill: \
             900002: No such process\n; SIGKILL had been sent to pid 900001"
        ),
    );
    assert_eq!(answer["signalled"], json!([900_001]), "{answer}");
}

/// adb ends in failure when it loses the device, and the device may have
/// run the `kill` by then.
#[test]
fn a_connection_lost_during_the_kill_is_not_a_signal_that_did_not_arrive() {
    let pid = newest_pid(SIGNALED);
    let device = Device {
        kill: "echo 'error: closed' >&2; exit 1",
        ..Device::default()
    };
    let answer = failed(
        &device,
        "unknown",
        &format!(
            "whether the signal reached pid {pid} of {APP} is not known: adb shell su 0 kill -9 \
             {pid} exited 1: error: closed\n"
        ),
    );
    assert_eq!(answer["signalled"], json!([]), "{answer}");
}

/// Without the records from before, an old one with the same pid would be
/// taken for the signal's.
#[test]
fn records_that_do_not_read_before_the_signal_keep_it_from_being_sent() {
    let dump = "PROCESS EXITS v2\n  a shape nobody has seen\n";
    let device = Device {
        before: dump.into(),
        ..Device::default()
    };
    let answer = failed(
        &device,
        "smix",
        &format!(
            "the exit records {APP} already has on {EMULATOR} could not be read, so no signal was \
             sent: it does not start with the exit info's heading\nThe device said:\n{dump}"
        ),
    );
    assert_eq!(answer["signalled"], json!([]), "{answer}");
}

#[test]
fn a_process_look_that_does_not_read_is_not_a_process_that_is_gone() {
    let pid = newest_pid(SIGNALED);
    let device = Device {
        look: Some("echo odd"),
        ..Device::default()
    };
    let answer = failed(
        &device,
        "smix",
        &format!(
            "SIGKILL was sent to {APP} (pid {pid}) on {EMULATOR}, and what became of it could not \
             be read: adb shell test -d /proc/{pid} returned malformed output: {EMULATOR}: \
             expected up or gone, got \"odd\\n\""
        ),
    );
    assert_eq!(answer["signalled"].as_array().map(Vec::len), Some(1));
}

#[test]
fn a_record_with_another_reason_is_a_failure_that_says_it() {
    let pid = newest_pid(STOPPED);
    let device = Device {
        pidof: format!("echo {pid}"),
        after: STOPPED.into(),
        ..Device::default()
    };
    let answer = failed(
        &device,
        "device",
        &format!(
            "SIGKILL was sent to {APP} (pid {pid}) on {EMULATOR}, and the system recorded pid \
             {pid}: reason 10 (USER REQUESTED), status 0, in front (importance 100)"
        ),
    );
    let pid: u32 = pid.parse().expect("a pid");
    assert_eq!(answer["signalled"], json!([pid]), "{answer}");
    let exits = &answer["after"]["exits"];
    assert_eq!(exits.as_array().map(Vec::len), Some(1), "{answer}");
    assert_eq!(exits[0]["reason"], 10, "{answer}");
    assert_eq!(exits[0]["reasonName"], "USER REQUESTED", "{answer}");
}

#[test]
fn a_dump_that_does_not_read_is_not_an_app_without_records() {
    let dump = "PROCESS EXITS v2\n  a shape nobody has seen\n";
    let pid = newest_pid(SIGNALED);
    let device = Device {
        after: dump.into(),
        ..Device::default()
    };
    let answer = failed(
        &device,
        "smix",
        &format!(
            "SIGKILL was sent to {APP} (pid {pid}) on {EMULATOR}, and its exit record could not \
             be read: it does not start with the exit info's heading\nThe device said:\n{dump}"
        ),
    );
    assert!(answer.get("after").is_none(), "{answer}");
}

#[test]
fn an_old_record_of_the_app_is_not_taken_for_this_one() {
    let device = Device {
        pidof: "echo 900001".into(),
        ..Device::default()
    };
    let answer = failed(
        &device,
        "device",
        &format!(
            "SIGKILL was sent to {APP} (pid 900001) on {EMULATOR}, which is gone, and the system \
             has no exit record of pid 900001 15 s on"
        ),
    );
    assert_eq!(answer["signalled"], json!([900_001]), "{answer}");
}

#[test]
fn a_record_from_before_the_signal_is_not_taken_for_it_when_the_pid_comes_round_again() {
    let pid = newest_pid(SIGNALED);
    let device = Device {
        before: SIGNALED.into(),
        ..Device::default()
    };
    failed(
        &device,
        "device",
        &format!(
            "SIGKILL was sent to {APP} (pid {pid}) on {EMULATOR}, which is gone, and the system \
             has no exit record of pid {pid} 15 s on"
        ),
    );
}

#[test]
fn a_process_that_would_not_go_is_said_to_be_running() {
    let pid = newest_pid(SIGNALED);
    let device = Device {
        stays: true,
        ..Device::default()
    };
    failed(
        &device,
        "device",
        &format!(
            "SIGKILL was sent to {APP} (pid {pid}) on {EMULATOR}, and pid {pid} is still running \
             15 s on"
        ),
    );
}

#[test]
fn every_other_kind_is_refused_by_name_and_sent_nothing() {
    let host = a_host("signal-for-another-kind");
    let iphone = host.run(&[
        "sim",
        "register",
        "made-up-iphone",
        "--device",
        "00000000-00000000000FAKE1",
        "--kind",
        "physical-ios",
    ]);
    assert!(iphone.status.success(), "{}", text(&iphone));
    let calls = |tool: Vec<String>| {
        let reads = ["devices", "simctl list"];
        tool.into_iter()
            .filter(|call| !reads.iter().any(|read| call.starts_with(read)))
            .collect::<Vec<_>>()
    };
    let before = (calls(host.asked()), calls(host.asked_xcrun()));
    let mut refused = 0;
    for (device, code, message) in [
        (
            "made-up-sim",
            2,
            "--signal is for Android emulators, and made-up-sim is an iOS Simulator; nothing was \
             sent to it. The command says what the system recorded of the signal, and smix has \
             not established that a simulator keeps such a record, so it could not say whether \
             the signal ended the app",
        ),
        (
            "made-up-phone",
            2,
            "--signal is for Android emulators, and made-up-phone is a physical Android device; \
             nothing was sent to it",
        ),
        // `sim terminate` has no path to an iPhone, whatever else is typed
        (
            "made-up-iphone",
            1,
            "made-up-iphone cannot do this: devicectl stops processes by pid and cannot find the \
             pid of a running app from its bundle id\nInstead: do it through the runner session, \
             which behaves the same on a phone as on a simulator",
        ),
    ] {
        let out = host.run(&[
            "sim",
            "terminate",
            "--device",
            device,
            "--app",
            APP,
            "--signal",
            "KILL",
            "--json",
        ]);
        assert_eq!(out.status.code(), Some(code), "{device}: {}", text(&out));
        let answer = object(&out, device);
        assert_eq!(answer["message"], message, "{device}: {answer}");
        assert_eq!(answer["cause"], "flow", "{device}: {answer}");
        let after = (calls(host.asked()), calls(host.asked_xcrun()));
        assert_eq!(after, before, "{device} was sent something");
        refused += 1;
    }
    assert_eq!(refused, 3);
}

/// A name nothing knows is no simulator, and is refused as it is without
/// the flag.
#[test]
fn a_name_nothing_knows_is_said_to_be_unknown() {
    let host = a_host("signal-for-an-unknown-name");
    let line = [
        "sim",
        "terminate",
        "--device",
        "made-up-nobody",
        "--app",
        APP,
        "--json",
    ];
    let plain = host.run(&line);
    let signal = host.run(&[&line[..], &["--signal", "KILL"]].concat());
    assert_eq!(signal.status.code(), Some(1), "{}", text(&signal));
    let said = object(&signal, "an unknown name");
    let message = said["message"].as_str().expect("a message");
    assert!(message.contains("made-up-nobody"), "{said}");
    assert!(!message.contains("iOS Simulator;"), "{said}");
    assert_eq!(said, object(&plain, "an unknown name without the flag"));
}

#[test]
fn the_signal_is_kill_and_does_not_go_with_reclaim() {
    for (flags, says) in [
        (&["--signal", "TERM"][..], "[possible values: KILL]"),
        (
            &["--signal", "KILL", "--reclaim"][..],
            "cannot be used with",
        ),
    ] {
        let host = Host::with_adb("signal-typed-wrong", &listed());
        let line = [
            &["sim", "terminate", "--device", EMULATOR, "--app", APP][..],
            flags,
        ]
        .concat();
        let out = host.run(&line);
        assert_eq!(out.status.code(), Some(2), "{flags:?}: {}", text(&out));
        let said = text(&out);
        assert!(
            said.contains("--signal") && said.contains(says),
            "{flags:?}: {said}"
        );
        assert_eq!(host.asked(), Vec::<String>::new(), "{flags:?}");
    }
}
