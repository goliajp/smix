//! A `record` command that fails says whose failure it is: a ledger of the
//! machine that does not read, a device another session holds, a recorder
//! that would not stop and a file that is not where the ledger says are the
//! host's; a recording that holds nothing is the device's.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::a_process_that_has_ended;
use super::side_by_side::side_by_side;
use smix_lease::Resource;
use smix_lease::store::{self, LeaseDir};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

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
    /// The whole message of the failure, given what the row arranged.
    says: fn(&Host, &LeaseDir, &Left) -> String,
}

fn nothing() -> Left {
    Left(None)
}

/// What the ledger says when it is read.
fn unread(_: &Host, leases: &LeaseDir, _: &Left) -> String {
    store::read(leases, SIMULATOR)
        .expect_err("the ledger is not one")
        .to_string()
}

/// What a recorder that does not end when interrupted leaves said.
fn ignored(host: &Host, left: &Left) -> String {
    let pid = left.0.as_ref().expect("a recorder runs").id();
    let path = host.at("run.mp4");
    format!(
        "recording pid {pid} ignored SIGINT for 10s — {path} may be truncated; \
         left running rather than hard-killed"
    )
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

/// What the process of [`running`] runs.
const DEAF: &str = "$SIG{INT} = 'IGNORE'; $| = 1; print qq(deaf\\n); alarm 120; sleep 120";

/// The command line of the process of [`running`], as a ledger keeps it.
fn deaf_cmd() -> String {
    format!("perl -e {DEAF}")
}

/// A process that runs and does not end when interrupted, handed over once
/// it says so. Its command line is its own a moment before that, and an
/// interrupt in between ends it: the product then finds it gone, and is
/// right.
fn running() -> (Left, smix_lease::ProcIdentity) {
    let mut child = Command::new("perl")
        .args(["-e", DEAF])
        .stdout(Stdio::piped())
        .spawn()
        .expect("perl runs");
    let out = child.stdout.take().expect("piped");
    // held first so that Drop ends it even when a read below panics
    let left = Left(Some(child));
    let mut said = String::new();
    BufReader::new(out)
        .read_line(&mut said)
        .expect("read the process's line");
    assert_eq!(said, "deaf\n", "the process did not start");
    let pid = left.0.as_ref().expect("just put there").id();
    let proc = smix_lease::holder::identify_checked(pid)
        .expect("the table answers")
        .expect("the process is running");
    assert_eq!(proc.cmd, deaf_cmd());
    (left, proc)
}

const HELD_SINCE: &str = "2026-08-06T10:00:00Z";

/// A device another process of this machine holds, recording on it. The
/// ledger's last write is not a time, so the refusal says no idle time.
fn held(host: &Host, leases: &LeaseDir) -> Left {
    let (left, holder) = running();
    let recording = Resource::Recording {
        path: host.at("run.mp4"),
        proc: holder.clone(),
    };
    let lease = smix_lease::Lease {
        device_id: SIMULATOR.into(),
        holder,
        acquired_at: HELD_SINCE.into(),
        heartbeat_at: "not a timestamp".into(),
        resources: vec![recording.into()],
    };
    store::write(leases, &lease).expect("a ledger");
    left
}

/// A recorder that is running and does not end when interrupted.
fn deaf_recorder(host: &Host, leases: &LeaseDir) -> Left {
    let (left, proc) = running();
    let path = host.at("run.mp4");
    store::add_resource(leases, SIMULATOR, Resource::Recording { path, proc })
        .expect("record a recording");
    left
}

const ROWS: [Row; 8] = [
    Row {
        name: "status: a ledger that does not read",
        action: "status",
        arrange: unread_ledger,
        cause: "host",
        says: unread,
    },
    Row {
        name: "start: a ledger that does not read",
        action: "start",
        arrange: unread_ledger,
        cause: "host",
        says: unread,
    },
    Row {
        name: "start: a device another process of this machine holds",
        action: "start",
        arrange: held,
        cause: "host",
        says: |_, _, left| {
            let pid = left.0.as_ref().expect("a holder runs").id();
            let in_use = smix_sdk::leased::AdmissionError::InUse {
                device_id: SIMULATOR.into(),
                holder_pid: pid,
                holder_cmd: deaf_cmd(),
                acquired_at: HELD_SINCE.into(),
                idle_secs: None,
            };
            in_use.to_string()
        },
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
        says: |host, _, left| {
            let why = ignored(host, left);
            format!("device {SIMULATOR} could not be settled after its last holder died:\n{why}")
        },
    },
    Row {
        name: "stop: a recorder that does not end when interrupted",
        action: "stop",
        arrange: deaf_recorder,
        cause: "host",
        says: |host, _, left| {
            let (path, why) = (host.at("run.mp4"), ignored(host, left));
            format!("{SIMULATOR}: the recording to {path} was not stopped cleanly: {why}")
        },
    },
    Row {
        name: "stop: a recording that is not where the ledger says",
        action: "stop",
        arrange: |host, leases| ended_recording(host, leases, None),
        cause: "host",
        says: |host, _, _| {
            let path = host.at("run.mp4");
            let e = std::fs::File::open(&path).expect_err("nothing is there");
            format!("the recording is not at {path}: {e}")
        },
    },
    Row {
        name: "stop: a recording that holds nothing",
        action: "stop",
        arrange: |host, leases| ended_recording(host, leases, Some(b"")),
        cause: "device",
        says: |host, _, _| format!("{} is empty — nothing was recorded", host.at("run.mp4")),
    },
    Row {
        name: "stop: a recording the recorder did not finish",
        action: "stop",
        arrange: |host, leases| {
            ended_recording(host, leases, Some(b"\0\0\0\x10ftyp\0\0\0\0\0\0\0\0"))
        },
        cause: "host",
        says: |host, _, _| {
            format!(
                "{} has no `moov` box (16 bytes) — the recorder did not finish it, and players \
                 will not open it",
                host.at("run.mp4")
            )
        },
    },
];

/// The failure a row ends in, and the message it should have.
fn failed(row: &Row) -> (serde_json::Value, String) {
    let host = Host::new("record-whose");
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    host.xcrun(&simulator(&host));
    let leases = LeaseDir::at(host.machine.join("leases"));
    let left = (row.arrange)(&host, &leases);
    let output = host.at("new.mp4");
    let mut line = vec!["record", row.action, "--device", SIMULATOR];
    if row.action == "start" {
        line.extend(["--output", &output]);
    }
    line.push("--json");
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(1), "{}: {}", row.name, text(&out));
    (object(&out, row.name), (row.says)(&host, &leases, &left))
}

#[test]
fn a_record_command_that_fails_says_whose_failure_it_is() {
    let mut driven = 0;
    // every row is driven before any is judged: one run reads them all
    let mut wrong = Vec::new();
    for (row, (failure, says)) in ROWS.iter().zip(side_by_side(&ROWS, failed)) {
        if failure["ok"] != false
            || failure["message"] != says.as_str()
            || failure["cause"] != row.cause
        {
            wrong.push(format!(
                "{}: wanted {} and {says:?}, got {failure}",
                row.name, row.cause
            ));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 8);
}
