//! A `record` command that fails says whose failure it is: a ledger of the
//! machine that does not read, a device another session holds, a recorder
//! that would not stop and a file that is not where the ledger says are the
//! host's; a recording that holds nothing is the device's.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::a_process_that_has_ended;
use smix_lease::Resource;
use smix_lease::store::{self, LeaseDir};
use std::process::{Child, Command};

/// What a row leaves running, ended when the row is over.
struct Left(Option<Child>);

impl Drop for Left {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct Row {
    name: &'static str,
    /// The word after `record`.
    action: &'static str,
    /// What the row puts on the machine before the command.
    arrange: fn(&Host, &LeaseDir) -> Left,
    cause: &'static str,
    /// Words the failure's message holds.
    says: &'static str,
}

fn nothing() -> Left {
    Left(None)
}

/// A ledger that is not one.
fn unread_ledger(host: &Host, _: &LeaseDir) -> Left {
    let leases = host.machine.join("leases");
    std::fs::create_dir_all(&leases).expect("the machine directory is writable");
    std::fs::write(leases.join(format!("{SIMULATOR}.json")), "not a ledger").expect("a ledger");
    nothing()
}

/// A recording whose recorder has ended, to a file holding `content`.
fn ended_recording(host: &Host, leases: &LeaseDir, content: Option<&[u8]>) -> Left {
    let path = host.at("run.mp4");
    if let Some(content) = content {
        std::fs::write(&path, content).expect("the temp dir is writable");
    }
    let proc = a_process_that_has_ended();
    store::add_resource(leases, SIMULATOR, Resource::Recording { path, proc })
        .expect("record a recording");
    nothing()
}

/// A process that runs and does not end when interrupted.
fn running() -> (Left, smix_lease::ProcIdentity) {
    let child = Command::new("perl")
        .args(["-e", "$SIG{INT} = 'IGNORE'; alarm 120; sleep 120"])
        .spawn()
        .expect("perl runs");
    let left = Left(Some(child));
    let pid = left.0.as_ref().expect("just put there").id();
    let proc = smix_lease::holder::identify_checked(pid)
        .expect("the table answers")
        .expect("the process is running");
    (left, proc)
}

/// A recorder that is running and does not end when interrupted.
fn deaf_recorder(host: &Host, leases: &LeaseDir) -> Left {
    let (left, proc) = running();
    let path = host.at("run.mp4");
    store::add_resource(leases, SIMULATOR, Resource::Recording { path, proc })
        .expect("record a recording");
    left
}

const ROWS: [Row; 7] = [
    Row {
        name: "status: a ledger that does not read",
        action: "status",
        arrange: unread_ledger,
        cause: "host",
        says: "is malformed",
    },
    Row {
        name: "start: a ledger that does not read",
        action: "start",
        arrange: unread_ledger,
        cause: "host",
        says: "is malformed",
    },
    Row {
        name: "start: the recording the last session left does not stop",
        action: "start",
        arrange: |host, leases| {
            let left = deaf_recorder(host, leases);
            store::set_holder(leases, SIMULATOR, a_process_that_has_ended()).expect("a holder");
            left
        },
        cause: "host",
        says: "could not be settled after its last holder died",
    },
    Row {
        name: "stop: a recorder that does not end when interrupted",
        action: "stop",
        arrange: deaf_recorder,
        cause: "host",
        says: "was not stopped cleanly: recording pid",
    },
    Row {
        name: "stop: a recording that is not where the ledger says",
        action: "stop",
        arrange: |host, leases| ended_recording(host, leases, None),
        cause: "host",
        says: "the recording is not at ",
    },
    Row {
        name: "stop: a recording that holds nothing",
        action: "stop",
        arrange: |host, leases| ended_recording(host, leases, Some(b"")),
        cause: "device",
        says: " is empty",
    },
    Row {
        name: "stop: a recording the recorder did not finish",
        action: "stop",
        arrange: |host, leases| {
            ended_recording(host, leases, Some(b"\0\0\0\x10ftyp\0\0\0\0\0\0\0\0"))
        },
        cause: "host",
        says: "has no `moov` box",
    },
];

fn failed(row: &Row) -> serde_json::Value {
    let host = Host::new("record-whose");
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    host.xcrun(&simulator(&host));
    let leases = LeaseDir::at(host.machine.join("leases"));
    let _left = (row.arrange)(&host, &leases);
    let output = host.at("new.mp4");
    let mut line = vec!["record", row.action, "--device", SIMULATOR];
    if row.action == "start" {
        line.extend(["--output", &output]);
    }
    line.push("--json");
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(1), "{}: {}", row.name, text(&out));
    object(&out, row.name)
}

#[test]
fn a_record_command_that_fails_says_whose_failure_it_is() {
    let mut driven = 0;
    // every row is driven before any is judged: one run reads them all
    let mut wrong = Vec::new();
    for row in &ROWS {
        let failure = failed(row);
        let message = failure["message"].as_str().unwrap_or_default();
        if failure["ok"] != false || !message.contains(row.says) || failure["cause"] != row.cause {
            wrong.push(format!(
                "{}: wanted {} and {:?}, got {failure}",
                row.name, row.cause, row.says
            ));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 7);
}
