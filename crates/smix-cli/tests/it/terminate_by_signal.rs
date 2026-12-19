//! `smix sim terminate --signal KILL`: what it sends, and what it says the
//! system recorded. `terminate_by_signal_failed` has what it fails with.
//!
//! The adb is a stand-in that writes down what it was asked. The exit
//! records it gives back are a device's own (API 36.1), with the pid the
//! stand-in's app has.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use serde_json::{Value, json};
use std::process::Output;

pub(super) const APP: &str = "dev.smix.fixture";
pub(super) const SIGNALED: &str =
    include_str!("../../../smix-adb/tests/fixtures/exit-info-36.1-front-signal.txt");
const NONE: &str = include_str!("../../../smix-adb/tests/fixtures/exit-info-36.1-none.txt");

/// What the stand-in device is like: an app that is running and ends with
/// the record of a signal, on an image with a root shell, until said
/// otherwise.
pub(super) struct Device {
    /// What `su 0 id -u` does.
    pub(super) root: &'static str,
    /// What `pidof` does before the signal.
    pub(super) pidof: String,
    /// What `kill` does, once it is written down that it was sent.
    pub(super) kill: &'static str,
    /// Whether the process outlives the signal.
    pub(super) stays: bool,
    /// What the look for the process does, where it is something else than
    /// saying whether it is there.
    pub(super) look: Option<&'static str>,
    /// What `dumpsys activity exit-info` prints before the signal.
    pub(super) before: String,
    /// What it prints after.
    pub(super) after: String,
    /// What it prints the first time after, where that is something else.
    pub(super) first: Option<String>,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            root: "echo 0",
            pidof: format!("echo {}", newest_pid(SIGNALED)),
            kill: "exit 0",
            stays: false,
            look: None,
            before: NONE.into(),
            after: SIGNALED.into(),
            first: None,
        }
    }
}

/// The pid of the newest record in a device's dump.
pub(super) fn newest_pid(dump: &str) -> &str {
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
pub(super) fn two_processes() -> Device {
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

pub(super) struct Said {
    pub(super) out: Output,
    pub(super) asked: Vec<String>,
}

impl Said {
    pub(super) fn signals(&self) -> Vec<&str> {
        self.asked
            .iter()
            .filter(|l| l.contains(" kill ") && !l.contains("am kill"))
            .map(String::as_str)
            .collect()
    }

    pub(super) fn ended_another_way(&self) -> bool {
        self.asked
            .iter()
            .any(|l| l.contains("force-stop") || l.contains("am kill"))
    }
}

pub(super) fn kill_with(device: &Device, flags: &[&str]) -> Said {
    let host = Host::new("terminate-by-signal");
    for (name, dump) in [("before", &device.before), ("after", &device.after)] {
        std::fs::write(host.at(name), dump).expect("the temp dir is writable");
    }
    if let Some(first) = &device.first {
        std::fs::write(host.at("first"), first).expect("the temp dir is writable");
    }
    let sent = host.at("sent");
    let look = if let Some(look) = device.look {
        look.into()
    } else if device.stays {
        "echo up".into()
    } else {
        format!("[ -f '{sent}' ] && echo gone || echo up")
    };
    host.adb(&format!(
        "{listed}\n\
         *'su 0 id -u') {root}; exit;;\n\
         *'su 0 kill -9 '*) touch '{sent}'; {kill};;\n\
         *pidof*) {pidof}; exit;;\n\
         *'test -d /proc/'*) {look}; exit 0;;\n\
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
