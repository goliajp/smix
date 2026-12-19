use super::*;

mod refusals;
mod two_live_rows;
use smix_lease::store::{LeaseDir, add_resource, read, set_holder};
use std::cell::Cell;

const PORT: u16 = 22095;
const UDID: &str = "IOS-ROW-SWAP";

fn stand_in(start: &str) -> ProcIdentity {
    ProcIdentity {
        pid: 0,
        started_at: start.into(),
        cmd: "stand-in process".into(),
    }
}

fn runner_row(proc: &ProcIdentity) -> Resource {
    Resource::Runner {
        port: PORT,
        proc: proc.clone(),
        bundle: None,
        log: None,
    }
}

fn targets<'a>(leases: &'a LeaseDir, refusal: &'a TargetRefusal<'a>) -> DownTargets<'a> {
    DownTargets {
        leases,
        port: PORT,
        take_over: false,
        refusal: Some(refusal),
        left_alone: std::cell::RefCell::new(None),
    }
}

#[test]
fn a_reused_supervisor_pid_never_receives_the_next_signal() {
    for (replace_at, expected_signals) in [(1, &[][..]), (2, &["-TERM"][..])] {
        let checks = Cell::new(0);
        let mut sent = Vec::new();
        let problem = stop_supervisor_with(
            4242,
            &|| {
                checks.set(checks.get() + 1);
                Ok(())
            },
            &|| Ok(checks.get() < replace_at),
            &mut |_, signal| {
                sent.push(signal.to_string());
                Ok(())
            },
            || Deadline::after(std::time::Duration::ZERO),
        )
        .expect("the supervisor at the recorded identity is gone");
        assert_eq!(checks.get(), replace_at);
        assert_eq!(sent.as_slice(), expected_signals);
        assert_eq!(problem, None);
    }
}

#[test]
fn a_forward_moved_after_port_lookup_is_left_alone() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    let forward = |port| Resource::PortForward {
        local_port: port,
        device_port: port,
        proc: stand_in("same process"),
    };
    let first = forward(PORT);
    add_resource(&leases, UDID, first.clone()).expect("write the forward on the requested port");
    let entries = ios_forwards_on(&leases, PORT).expect("resolve the requested port");
    let [entry] = entries.as_slice() else {
        panic!("expected one forward")
    };
    assert_eq!(entry.row, first);

    let replacement = forward(PORT + 1);
    let checks = Cell::new(0);
    let scope = |udid: &str| {
        assert_eq!(udid, UDID);
        checks.set(checks.get() + 1);
        if checks.get() == 1 {
            add_resource(&leases, udid, replacement.clone()).expect("move the forward");
        }
        None
    };
    let stopped = targets(&leases, &scope)
        .stop_forward_entry(entry)
        .expect("a moved row is skipped");
    assert_eq!(checks.get(), 2);
    assert!(
        stopped.is_empty(),
        "the stop path processed a forward: {stopped:?}"
    );
    let lease = read(&leases, UDID)
        .expect("read")
        .expect("the moved forward stays");
    assert_eq!(lease.known_resources().collect::<Vec<_>>(), [&replacement]);
}

#[test]
fn changed_runner_lease_cannot_authorize_another_step() {
    let new = stand_in("replacement");
    let supervisor = Resource::Supervisor { proc: new.clone() };
    let changes = ["runner", "supervisor", "holder", "acquisition"];
    let cases = changes.map(|changed| [(changed, "original"), (changed, "")]);
    for (changed, start) in cases.into_iter().flatten() {
        let old = stand_in(start);
        let tmp = tempfile::tempdir().expect("a disposable machine directory");
        let leases = LeaseDir::at(tmp.path().join("leases"));
        add_resource(&leases, UDID, runner_row(&old)).expect("write the original runner");
        add_resource(&leases, UDID, Resource::Supervisor { proc: old.clone() })
            .expect("write the original supervisor");
        let original = ios_recorded_on(&leases, PORT)
            .expect("read the port")
            .expect("runner");
        assert_eq!(original.proc, old);
        let checks = Cell::new(0);
        let scope = |_: &str| {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                match changed {
                    "runner" => add_resource(&leases, UDID, runner_row(&new)),
                    "supervisor" => add_resource(&leases, UDID, supervisor.clone()),
                    "holder" => set_holder(&leases, UDID, new.clone()),
                    "acquisition" => {
                        let mut lease = read(&leases, UDID).expect("read").expect("lease");
                        lease.acquired_at = "2000-01-01T00:00:00Z".into();
                        store::write(&leases, &lease)
                    }
                    _ => unreachable!(),
                }
                .expect("replace part of the original record");
            }
            None
        };
        let targets = targets(&leases, &scope);
        targets
            .authorize_runner(&original)
            .expect("the original can be stopped");
        let Err(DownError::Refused { why, .. }) = targets.authorize_runner(&original) else {
            panic!("the next step accepted the changed {changed}");
        };
        assert_eq!(
            why.contains("by now (pid 0, started replacement)"),
            changed == "runner",
            "{why}"
        );
        assert_eq!(
            why.contains("another process by now"),
            changed == "runner",
            "{changed}, started {start:?}: {why}"
        );
        assert_eq!(checks.get(), 2);
        let replaced = read(&leases, UDID)
            .expect("read")
            .expect("the changed lease");
        forget_runner_lease(&leases, &original)
            .expect("a teardown with a stale snapshot leaves the updated ledger");
        assert_eq!(read(&leases, UDID).expect("read"), Some(replaced));
    }
}

#[test]
fn runner_teardown_keeps_signing_written_before_its_replacement_row() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    let old = stand_in("original");
    let new = stand_in("replacement");
    let signed = build_record::Signed {
        team: "NEWTEAM".into(),
        bundle_prefix: None,
    };
    add_resource(&leases, UDID, runner_row(&old)).expect("write the original runner");
    let original = ios_recorded_on(&leases, PORT)
        .expect("read the port")
        .expect("runner");
    let checks = Cell::new(0);
    let scope = |udid: &str| {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            build_record::write_for(&leases, udid, &signed, &new).expect("record the new signing");
        }
        None
    };
    let mut problems = Vec::new();
    assert!(
        stop_recorded_runner(&targets(&leases, &scope), &original, &mut problems)
            .expect("the original is gone")
            .is_none()
    );
    assert_eq!(checks.get(), 2);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(read(&leases, UDID).expect("read").is_none());
    let (current, owner) = build_record::read_with_its_runner(&leases, UDID)
        .expect("read signed build")
        .expect("replacement signing remains");
    assert_eq!(current, signed);
    assert!(owner.expect("the replaced build has an owner").is(&new));
}

#[test]
fn a_port_forward_is_rechecked_on_its_device_before_it_is_stopped() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    let port = std::net::TcpListener::bind("127.0.0.1:0").expect("an isolated port");
    let port_number = port.local_addr().expect("listener address").port();
    let gone = ProcIdentity {
        pid: 0,
        started_at: String::new(),
        cmd: "stand-in forward".into(),
    };
    for udid in ["FORWARD-ALLOWED", "FORWARD-PROTECTED"] {
        add_resource(
            &leases,
            udid,
            Resource::PortForward {
                local_port: port_number,
                device_port: port_number,
                proc: gone.clone(),
            },
        )
        .expect("write a forward into the isolated ledger");
        set_holder(&leases, udid, gone.clone()).expect("record the departed holder");
    }

    let checks = Cell::new(0);
    let authorize = |udid: &str| match udid {
        "FORWARD-ALLOWED" => None,
        "FORWARD-PROTECTED" => {
            checks.set(checks.get() + 1);
            (checks.get() >= 2).then(|| "scope acquired after enumeration".into())
        }
        other => panic!("unexpected device {other}"),
    };
    let mut send = |pid: u32, _: &str| -> Result<(), String> { panic!("signalled {pid}") };
    let mut probes = PortProbes {
        survey: &|port| panic!("the sessions on port {port} were asked for"),
        health_ok: &|_| false,
        read_health: &|_| crate::runner::HealthRead::Refused,
        signal: &mut send,
    };
    down_impl(
        &leases,
        Named::Port(port_number),
        false,
        false,
        Some(&authorize),
        &mut probes,
    )
    .expect("one protected forward does not fail the rest of the port teardown");

    assert_eq!(
        checks.get(),
        2,
        "the second authorization saw the new scope"
    );
    let protected = read(&leases, "FORWARD-PROTECTED")
        .expect("read")
        .expect("protected ledger remains");
    assert_eq!(
        protected.known_resources().count(),
        1,
        "the protected forward row stays: {protected:?}"
    );
    assert!(
        read(&leases, "FORWARD-ALLOWED").expect("read").is_none(),
        "the allowed forward was removed"
    );
}
