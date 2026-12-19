//! `smix sim terminate --signal KILL`: what it sends, when it sends
//! nothing, and what it says the system recorded.
//!
//! The adb is a stand-in that writes down what it was asked. The exit
//! records it gives back are a device's own (API 36.1), with the pid the
//! stand-in's app has.

use super::a_device_change_is_read_back::{Host, OFFLINE, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_value_typed_for_another_kind_of_device_is_a_usage_error::a_host;
use super::every_command_answers_in_json::EMULATOR;
use serde_json::{Value, json};
use std::process::Output;

const APP: &str = "dev.smix.fixture";
const SIGNALED: &str =
    include_str!("../../../smix-adb/tests/fixtures/exit-info-36.1-front-signal.txt");
const NONE: &str = include_str!("../../../smix-adb/tests/fixtures/exit-info-36.1-none.txt");
const STOPPED: &str =
    include_str!("../../../smix-adb/tests/fixtures/exit-info-36.1-force-stop.txt");

/// What the stand-in device is like: an app that is running and ends with
/// the record of a signal, on an image with a root shell, until said
/// otherwise.
struct Device {
    /// What `su 0 id -u` does.
    root: &'static str,
    /// What `pidof` does before the signal.
    pidof: String,
    /// What `kill` does, once it is written down that it was sent.
    kill: &'static str,
    /// Whether the process outlives the signal.
    stays: bool,
    /// What `dumpsys activity exit-info` prints before the signal.
    before: String,
    /// What it prints after.
    after: String,
    /// What it prints the first time after, where that is something else.
    first: Option<String>,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            root: "echo 0",
            pidof: format!("echo {}", newest_pid(SIGNALED)),
            kill: "exit 0",
            stays: false,
            before: NONE.into(),
            after: SIGNALED.into(),
            first: None,
        }
    }
}

/// The pid of the newest record in a device's dump.
fn newest_pid(dump: &str) -> &str {
    let at = dump.find(" pid=").expect("the dump has a record") + 5;
    dump[at..].split(' ').next().expect("a pid ends at a space")
}

/// `SIGNALED` with `pid` in place of its own.
fn signaled(pid: &str) -> String {
    SIGNALED.replace(
        &format!(" pid={} ", newest_pid(SIGNALED)),
        &format!(" pid={pid} "),
    )
}

/// A device that lost two processes to the signal, and its app's pids.
fn two_processes() -> Device {
    let second: Vec<&str> = SIGNALED
        .lines()
        .skip_while(|l| !l.contains("ApplicationExitInfo #"))
        .collect();
    let second = second
        .join("\n")
        .replace(&format!(" pid={} ", newest_pid(SIGNALED)), " pid=900002 ");
    Device {
        pidof: "echo 900001 900002".into(),
        after: format!("{}{second}\n", signaled("900001")),
        ..Device::default()
    }
}

struct Said {
    out: Output,
    asked: Vec<String>,
}

impl Said {
    fn signals(&self) -> Vec<&str> {
        self.asked
            .iter()
            .filter(|l| l.contains(" kill ") && !l.contains("am kill"))
            .map(String::as_str)
            .collect()
    }

    fn ended_another_way(&self) -> bool {
        self.asked
            .iter()
            .any(|l| l.contains("force-stop") || l.contains("am kill"))
    }
}

fn kill_with(device: &Device, flags: &[&str]) -> Said {
    let host = Host::new("terminate-by-signal");
    for (name, dump) in [("before", &device.before), ("after", &device.after)] {
        std::fs::write(host.at(name), dump).expect("the temp dir is writable");
    }
    if let Some(first) = &device.first {
        std::fs::write(host.at("first"), first).expect("the temp dir is writable");
    }
    let sent = host.at("sent");
    let gone = if device.stays {
        "false".into()
    } else {
        format!("[ -f '{sent}' ]")
    };
    host.adb(&format!(
        "{listed}\n\
         *'su 0 id -u') {root}; exit;;\n\
         *'su 0 kill -9 '*) touch '{sent}'; {kill};;\n\
         *pidof*) {pidof}; exit;;\n\
         *'test -d /proc/'*) {gone} || echo up; exit 0;;\n\
         *exit-info*) if [ ! -f '{sent}' ]; then cat '{before}'; \
         elif [ -f '{first}' ]; then cat '{first}'; rm '{first}'; else cat '{after}'; fi; exit 0;;",
        listed = listed(),
        root = device.root,
        kill = device.kill,
        pidof = device.pidof,
        after = host.at("after"),
        before = host.at("before"),
        first = host.at("first"),
    ));
    let line = [
        &[
            "sim",
            "terminate",
            "--device",
            EMULATOR,
            "--app",
            APP,
            "--signal",
            "KILL",
        ],
        flags,
    ]
    .concat();
    Said {
        out: host.run(&line),
        asked: host.asked(),
    }
}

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

fn in_front(pid: u32) -> Value {
    json!({
        "pid": pid, "reason": 2, "reasonName": "SIGNALED", "status": 9,
        "importance": 100, "inFront": true
    })
}

#[test]
fn an_app_in_front_is_sent_the_signal_and_its_record_is_printed() {
    let pid = newest_pid(SIGNALED);
    let said = kill_with(&Device::default(), &[]);
    assert_eq!(said.out.status.code(), Some(0), "{}", text(&said.out));
    assert_eq!(
        said.signals(),
        [format!("-s {EMULATOR} shell su 0 kill -9 {pid}")],
        "{:?}",
        said.asked
    );
    assert_eq!(
        String::from_utf8_lossy(&said.out.stdout),
        format!(
            "killed: {APP} on {EMULATOR}, pid {pid}: reason 2 (SIGNALED), status 9, in front \
             (importance 100)\n"
        )
    );
    assert!(!said.ended_another_way(), "{:?}", said.asked);
}

#[test]
fn the_result_carries_what_the_line_says_and_how_long_it_looked() {
    let pid: u32 = newest_pid(SIGNALED).parse().expect("a pid");
    let said = kill_with(&Device::default(), &["--json"]);
    assert_eq!(said.out.status.code(), Some(0), "{}", text(&said.out));
    let mut answer = object(&said.out, "a signal that did it");
    let fields = answer.as_object_mut().expect("an object");
    let looked = fields.remove("lookedMs").expect("it looked for the record");
    assert!(looked.is_u64(), "{looked}");
    // no `readOnce`: a record the system made is not undone
    assert_eq!(
        answer,
        json!({
            "ok": true,
            "device": { "id": EMULATOR, "kind": "emulator" },
            "verb": "sim terminate",
            "before": null,
            "after": { "exits": [in_front(pid)] },
            "verified": true,
            "why": null,
            "readOutcome": "matched",
            "signalled": [pid],
        })
    );
}

#[test]
fn an_app_behind_another_is_said_not_to_be_in_front() {
    let device = Device {
        after: SIGNALED.replace("importance=100", "importance=400"),
        ..Device::default()
    };
    let said = kill_with(&device, &[]);
    let line = String::from_utf8_lossy(&said.out.stdout);
    assert!(
        line.ends_with("status 9, not in front (importance 400)\n"),
        "{line}"
    );
    let said = kill_with(&device, &["--json"]);
    let answer = object(&said.out, "an app in the background");
    assert_eq!(answer["after"]["exits"][0]["inFront"], false, "{answer}");
    assert_eq!(answer["after"]["exits"][0]["importance"], 400, "{answer}");
}

#[test]
fn every_pid_the_app_has_is_sent_the_signal() {
    let said = kill_with(&two_processes(), &[]);
    assert_eq!(said.out.status.code(), Some(0), "{}", text(&said.out));
    assert_eq!(said.signals().len(), 2, "{:?}", said.asked);
    assert_eq!(text(&said.out).lines().count(), 2, "{}", text(&said.out));
    let answer = object(&kill_with(&two_processes(), &["--json"]).out, "two pids");
    assert_eq!(answer["signalled"], json!([900_001, 900_002]), "{answer}");
    assert_eq!(
        answer["after"]["exits"],
        json!([in_front(900_001), in_front(900_002)]),
        "{answer}"
    );
}

/// The system can write a record down before it has heard which signal
/// ended the process, and changes it once it has.
#[test]
fn a_record_still_being_made_is_read_again() {
    let device = Device {
        first: Some(SIGNALED.replace("reason=2 (SIGNALED)", "reason=0 (UNKNOWN)")),
        ..Device::default()
    };
    let said = kill_with(&device, &["--json"]);
    assert_eq!(said.out.status.code(), Some(0), "{}", text(&said.out));
    let answer = object(&said.out, "a record made in two steps");
    assert_eq!(answer["after"]["exits"][0]["reason"], 2, "{answer}");
    let reads = said.asked.iter().filter(|l| l.contains("exit-info"));
    // one before the signal and two after it
    assert_eq!(reads.count(), 3, "{:?}", said.asked);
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
