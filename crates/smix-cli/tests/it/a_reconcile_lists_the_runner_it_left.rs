//! `lease reconcile` over a runner left serving: nothing is settled, and
//! the result names the runner by its device, process, port and the start
//! it says in `/health`.

use super::a_device_change_is_read_back::{Host, read_back};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::{a_process_that_has_ended, result_with};
use super::plain_runner::stand_in::serving;
use super::runner_down_two_live_rows::{B, StandIn, leases, rows_of, runner_on};
use serde_json::{Value, json};
use smix_lease::Resource;
use std::io::{BufRead, BufReader, Write};

const STARTED: u64 = 1_765_500_000_000;

/// A runner that says [`STARTED`] on every request.
fn a_runner() -> u16 {
    serving(|incoming| {
        for mut stream in incoming {
            let mut line = String::new();
            BufReader::new(&*stream)
                .read_line(&mut line)
                .expect("a request line");
            let body = format!(r#"{{"ok":true,"startedAtMs":{STARTED}}}"#);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .expect("answer");
        }
    })
}

/// The result of a reconcile over the simulator's running runner on
/// `port`, whose launcher has exited.
fn reconciled(host: &Host, port: u16, runner: &StandIn) -> Value {
    host.xcrun(&simulator(host));
    let m = &host.machine;
    runner_on(m, SIMULATOR, port, &runner.proc);
    smix_lease::store::add_resource(&leases(m), SIMULATOR, Resource::Booted { by_us: true })
        .expect("record the boot");
    smix_lease::store::set_holder(&leases(m), SIMULATOR, a_process_that_has_ended())
        .expect("name its holder");
    let args = ["lease", "reconcile", "--device", SIMULATOR];
    let said = result_with(host.command(&args), "lease reconcile", &["kept"]);
    read_back(&said, Ok(()));
    assert_eq!(said["readOutcome"], "matched", "{said}");
    assert_eq!(
        said["after"],
        json!({ "ledger": "adoptable", "owed": 0 }),
        "{said}"
    );
    assert!(runner.runs(), "{said}");
    assert_eq!(rows_of(m, SIMULATOR), 2, "{said}");
    said
}

fn kept(pid: u32, port: u16, started_at_ms: Option<u64>) -> Value {
    json!([
        {
            "device": SIMULATOR, "kind": "runner", "pid": pid, "port": port,
            "startedAtMs": started_at_ms,
            "why": "a runner left serving, for the next command to adopt",
        },
        {
            "device": SIMULATOR, "kind": "booted", "pid": null, "port": null,
            "startedAtMs": null,
            "why": "a record of the device's state, not something to close",
        },
    ])
}

#[test]
fn the_runner_left_is_named_with_the_start_it_says() {
    let host = Host::new("reconcile-kept");
    let runner = StandIn::called("xcodebuild-kept", &host.machine);
    let port = a_runner();
    let said = reconciled(&host, port, &runner);
    assert_eq!(
        said["kept"],
        kept(runner.proc.pid, port, Some(STARTED)),
        "{said}"
    );
}

/// Two ledgers record a running runner on the port, so an answer there may
/// be the other one's.
#[test]
fn a_start_said_on_a_port_two_ledgers_record_is_not_taken() {
    let host = Host::new("reconcile-kept-shared");
    let runner = StandIn::called("xcodebuild-kept", &host.machine);
    let other = StandIn::called("xcodebuild-other", &host.machine);
    let port = a_runner();
    runner_on(&host.machine, B, port, &other.proc);
    let said = reconciled(&host, port, &runner);
    assert_eq!(said["kept"], kept(runner.proc.pid, port, None), "{said}");
}
