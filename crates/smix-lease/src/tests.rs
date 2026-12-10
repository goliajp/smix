use super::*;

fn holder() -> ProcIdentity {
    ProcIdentity {
        pid: 4242,
        started_at: "Thu Aug  6 10:00:00 2026".into(),
        cmd: "smix run examples/hello.yaml".into(),
    }
}

// A ledger row this binary has no name for.
//
// 7.0 taught 6.x machines what this costs: `Resource` is internally
// tagged, serde rejects a tag it does not know, and a 6.x smix
// meeting a claimed device stopped dead. Nothing 7.0 wrote could
// have prevented that — 6.x's parser had already shipped. What can
// be prevented is the next one, and only by the reader, and only if
// the reader is ready before the writer needs it.
const FUTURE_ROW: &str = r#"{"kind":"somethingFromTheFuture","port":9,"note":"x"}"#;

fn ledger_json(rows: &str) -> String {
    format!(
        r#"{{"deviceId":"D1","holder":{{"pid":4242,"startedAt":"Thu Aug  6 10:00:00 2026",
               "cmd":"smix run examples/hello.yaml"}},"acquiredAt":"2026-08-25T00:00:00Z",
               "heartbeatAt":"2026-08-25T00:00:00Z","resources":[{rows}]}}"#
    )
}

#[test]
fn a_row_this_binary_cannot_name_still_parses() {
    let json = ledger_json(&format!(r#"{{"kind":"booted","byUs":true}},{FUTURE_ROW}"#));
    let lease: Lease = serde_json::from_str(&json)
        .expect("an unknown row must be readable — refusing to parse is the 6.x failure");
    assert_eq!(lease.resources.len(), 2);
}

#[test]
fn a_row_this_binary_cannot_name_survives_a_rewrite() {
    let json = ledger_json(&format!(r#"{{"kind":"booted","byUs":true}},{FUTURE_ROW}"#));
    let lease: Lease = serde_json::from_str(&json).unwrap();
    let back = serde_json::to_string(&lease).unwrap();
    let reread: serde_json::Value = serde_json::from_str(&back).unwrap();
    let row = &reread["resources"][1];
    // Every field, not just the tag: a reader that keeps the name
    // and drops the contents has turned "I cannot read this" into
    // "I destroyed this".
    assert_eq!(row["kind"], "somethingFromTheFuture", "row: {row}");
    assert_eq!(row["port"], 9, "row: {row}");
    assert_eq!(row["note"], "x", "row: {row}");
}

#[test]
fn a_row_this_binary_cannot_name_withholds_shutdown() {
    let json = ledger_json(&format!(r#"{{"kind":"booted","byUs":true}},{FUTURE_ROW}"#));
    let lease: Lease = serde_json::from_str(&json).unwrap();
    assert!(
        !may_shut_down(Some(&lease)),
        "we booted it, so the entitlement is there — but something is open on \
             this device that nothing here can close, and switching it off would \
             strand whatever that is"
    );
    assert!(
        unnamed_kinds(&lease).contains(&"somethingFromTheFuture".to_string()),
        "a refusal that cannot say WHAT it could not name is a refusal nobody \
             can act on"
    );
}

#[test]
fn a_row_this_binary_cannot_name_appears_in_the_cleanup_plan() {
    let json = ledger_json(&format!(r#"{{"kind":"booted","byUs":true}},{FUTURE_ROW}"#));
    let lease: Lease = serde_json::from_str(&json).unwrap();
    assert!(
        plan_cleanup(&lease).iter().any(|a| matches!(
            a,
            CleanupAction::CannotClose { kind } if kind == "somethingFromTheFuture"
        )),
        "a plan that silently omits the row it could not read reads exactly \
             like a complete teardown"
    );
}

fn lease_with(resources: Vec<Resource>) -> Lease {
    Lease {
        device_id: "UDID-1".into(),
        holder: holder(),
        acquired_at: "2026-08-06T10:00:00Z".into(),
        heartbeat_at: "2026-08-06T10:00:00Z".into(),
        resources: resources.into_iter().map(Row::Known).collect(),
    }
}

fn runner_proc() -> ProcIdentity {
    ProcIdentity {
        pid: 5150,
        started_at: "Thu Aug  6 10:00:05 2026".into(),
        cmd: "xcodebuild test -project SmixRunner".into(),
    }
}

fn recording_proc() -> ProcIdentity {
    ProcIdentity {
        pid: 5151,
        started_at: "Thu Aug  6 10:00:09 2026".into(),
        cmd: "xcrun simctl io UDID-1 recordVideo".into(),
    }
}

fn runner() -> Resource {
    Resource::Runner {
        port: 22087,
        bundle: None,
        log: None,
        proc: runner_proc(),
    }
}

fn recording() -> Resource {
    Resource::Recording {
        path: ".smix/trace/run.mov".into(),
        proc: recording_proc(),
    }
}

fn reverse(device_port: u16, host_port: u16) -> Resource {
    Resource::ReversePort {
        device_port,
        host_port,
        serial: "emulator-5554".into(),
    }
}

/// A route the device dials is there for whoever drives next.
///
/// `smix sim reverse` exits the moment adb has the row, so its
/// holder is dead seconds later. If this were not a service, the
/// most ordinary order there is — open the route, bring the runner
/// up, run a flow — would be denied at the third step by the first.
#[test]
fn a_reverse_route_is_a_service_and_not_a_process() {
    assert!(is_service(&reverse(8080, 8080)));
    assert!(
        !is_process_backed(&reverse(8080, 8080)),
        "it lives in the adb server; there is no pid here to probe or signal"
    );
}

#[test]
fn a_dead_holder_leaves_a_reverse_route_to_be_adopted() {
    let lease = lease_with(vec![
        reverse(8080, 8080),
        Resource::AndroidRunner {
            port: 22087,
            serial: "emulator-5554".into(),
            proc: runner_proc(),
            bundle: None,
        },
    ]);
    assert_eq!(
        assess(&facts_with_resources(lease, false, false, FRESH, true)),
        Admission::Adoptable
    );
}

/// The ledger `smix sim boot --device <avd>` then `smix runner up` leaves: the
/// boot row, the emulator's identity row (C4), and the live runner.
/// `sim boot` exits by design, so its holder is dead — and the next
/// command must drive through the runner, not be refused.
///
/// It was refused: `is_service` was a non-exhaustive `matches!`, the
/// `Emulator` row, added later, fell to its default, and a
/// not-service row with a live neighbour reads as an abandoned
/// activity. The refusal then said "a recording it started is still
/// running" — about a device on which nothing was recording.
#[test]
fn a_boot_then_a_runner_is_adopted_with_the_emulator_row_in_it() {
    let lease = lease_with(vec![
        Resource::Booted { by_us: true },
        Resource::Emulator {
            avd: "sim-smix-android-01".into(),
            console_log: Some("/tmp/console.log".into()),
            proc: None,
        },
        Resource::AndroidRunner {
            port: 22087,
            serial: "emulator-5554".into(),
            proc: runner_proc(),
            bundle: None,
        },
    ]);
    assert_eq!(
        assess(&facts_with_resources(lease, false, false, FRESH, true)),
        Admission::Adoptable
    );
}

/// With nothing running, the next command takes the lease and the
/// row stays — the route is still open on the device, and a ledger
/// that forgot it would leave nothing able to close it.
#[test]
fn a_reverse_route_alone_does_not_make_a_ledger_abandoned() {
    let lease = lease_with(vec![reverse(8080, 3000)]);
    assert_eq!(
        assess(&facts(lease, false, false, FRESH)),
        Admission::Granted
    );
}

/// Facts for a probed holder. `now` sits inside the heartbeat window
/// unless a test is about staleness.
fn facts(lease: Lease, pid_exists: bool, identity_matches: bool, now: &str) -> Facts {
    facts_with_resources(lease, pid_exists, identity_matches, now, false)
}

fn facts_with_resources(
    lease: Lease,
    pid_exists: bool,
    identity_matches: bool,
    now: &str,
    any_resource_alive: bool,
) -> Facts {
    Facts {
        existing: Some(Held {
            lease,
            holder: HolderProbe {
                pid_exists,
                identity_matches,
            },
            any_resource_alive,
        }),
        now: now.into(),
        self_pid: 9000,
    }
}

const FRESH: &str = "2026-08-06T10:00:30Z";

#[test]
fn no_lease_is_granted() {
    let f = Facts {
        existing: None,
        now: FRESH.into(),
        self_pid: 9000,
    };
    assert_eq!(assess(&f), Admission::Granted);
}

#[test]
fn own_lease_is_granted() {
    let mut lease = lease_with(vec![runner()]);
    lease.holder.pid = 9000;
    assert_eq!(assess(&facts(lease, true, true, FRESH)), Admission::Granted);
}

#[test]
fn live_holder_denies_with_who_not_just_busy() {
    match assess(&facts(lease_with(vec![runner()]), true, true, FRESH)) {
        Admission::Denied(c) => {
            assert_eq!(c.holder.pid, 4242);
            assert_eq!(c.holder.cmd, "smix run examples/hello.yaml");
            assert_eq!(c.acquired_at, "2026-08-06T10:00:00Z");
        }
        other => panic!("expected Denied, got {other:?}"),
    }
}

#[test]
fn dead_holder_is_reclaimable_with_cleanup() {
    let lease = lease_with(vec![
        Resource::Booted { by_us: true },
        runner(),
        recording(),
    ]);
    match assess(&facts(lease, false, false, FRESH)) {
        Admission::Reclaimable { cleanup, reason } => {
            assert_eq!(reason, StaleReason::HolderExited);
            assert_eq!(cleanup.len(), 3);
        }
        other => panic!("expected Reclaimable, got {other:?}"),
    }
}

#[test]
fn recycled_pid_is_stale_and_says_so() {
    match assess(&facts(lease_with(vec![runner()]), true, false, FRESH)) {
        Admission::Reclaimable { reason, .. } => assert_eq!(reason, StaleReason::PidRecycled),
        other => panic!("expected Reclaimable, got {other:?}"),
    }
}

#[test]
fn live_holder_past_heartbeat_window_still_denies() {
    // 91 s after the recorded heartbeat — past the window, and the
    // holder is still there.
    //
    // This asserted `Reclaimable` until 2026-08-11. The heartbeat is
    // written when the ledger is touched, so a holder that takes a
    // device and then serves is silent by design, and nothing here
    // can separate silent-because-serving from wedged. Denying costs
    // a wait; reclaiming costs somebody their session.
    let f = facts(
        lease_with(vec![runner()]),
        true,
        true,
        "2026-08-06T10:01:31Z",
    );
    match assess(&f) {
        Admission::Denied(c) => assert!(c.holder_alive),
        other => panic!("expected Denied, got {other:?}"),
    }
}

#[test]
fn live_holder_within_heartbeat_window_still_denies() {
    let f = facts(
        lease_with(vec![runner()]),
        true,
        true,
        "2026-08-06T10:01:29Z",
    );
    assert!(matches!(assess(&f), Admission::Denied(_)));
}

#[test]
fn unreadable_timestamp_refuses_to_preempt_a_live_holder() {
    let mut lease = lease_with(vec![runner()]);
    lease.heartbeat_at = "not a timestamp".into();
    assert!(matches!(
        assess(&facts(lease, true, true, FRESH)),
        Admission::Denied(_)
    ));
}

#[test]
fn a_live_runner_after_its_launcher_exits_is_adopted_not_denied() {
    // `smix runner up` exits by design; the runner it leaves is a
    // service the next command drives *through*. This used to be
    // pinned as Denied, with a comment about not tearing down a
    // working runner — the right worry, wrong verdict: denial kept
    // the runner alive by making it unusable, which barred the
    // quickstart's own `runner up` → `run` pairing on every device.
    let f = facts_with_resources(lease_with(vec![runner()]), false, false, FRESH, true);
    assert_eq!(assess(&f), Admission::Adoptable);
}

#[test]
fn the_whole_physical_stack_is_adoptable_too() {
    // What `runner up --device <phone>` actually leaves: boot row, runner,
    // forwarder. All services; all kept by the adopter.
    let lease = lease_with(vec![
        Resource::Booted { by_us: true },
        runner(),
        Resource::PortForward {
            local_port: 22097,
            device_port: 22097,
            proc: runner_proc(),
        },
    ]);
    assert_eq!(
        assess(&facts_with_resources(lease, false, false, FRESH, true)),
        Admission::Adoptable
    );
}

#[test]
fn a_live_recording_is_not_adopted_past() {
    // A recording is an activity, not a service: adopting past it
    // would let a second session run over whatever the first was
    // capturing. Denied — and the denial must say the holder is
    // dead, so the message blames the recording rather than telling
    // someone to wait for a pid that no longer exists.
    let lease = lease_with(vec![runner(), recording()]);
    match assess(&facts_with_resources(lease, false, false, FRESH, true)) {
        Admission::Denied(c) => assert!(!c.holder_alive),
        other => panic!("expected Denied, got {other:?}"),
    }
}

#[test]
fn a_live_holder_still_denies_no_matter_the_resources() {
    // The real concurrency case, untouched: two commands at once is
    // contention whether or not the resources are services.
    let f = facts_with_resources(lease_with(vec![runner()]), true, true, FRESH, true);
    assert!(matches!(assess(&f), Admission::Denied(_)));
}

#[test]
fn cleanup_is_reverse_of_open_order() {
    let lease = lease_with(vec![
        Resource::Booted { by_us: true },
        runner(),
        recording(),
    ]);
    assert_eq!(
        plan_cleanup(&lease),
        vec![
            CleanupAction::StopRecording {
                path: ".smix/trace/run.mov".into(),
                proc: recording_proc(),
            },
            CleanupAction::StopRunner {
                port: 22087,
                proc: runner_proc(),
            },
            CleanupAction::ShutdownSim {
                udid: "UDID-1".into(),
            },
        ]
    );
}

#[test]
fn device_we_did_not_boot_is_not_ours_to_shut_down() {
    let lease = lease_with(vec![Resource::Booted { by_us: false }, runner()]);
    assert_eq!(
        plan_cleanup(&lease),
        vec![CleanupAction::StopRunner {
            port: 22087,
            proc: runner_proc(),
        }]
    );
}

#[test]
fn every_signalling_action_carries_an_identity_to_verify() {
    // The executor must be able to confirm the pid is still that
    // process. An action that cannot be verified is one that signals
    // strangers.
    let lease = lease_with(vec![runner(), recording()]);
    for action in plan_cleanup(&lease) {
        match action {
            CleanupAction::StopRunner { proc, .. }
            | CleanupAction::StopRecording { proc, .. }
            | CleanupAction::StopSupervisor { proc, .. }
            | CleanupAction::StopAndroidRunner { proc, .. }
            | CleanupAction::StopPortForward { proc, .. } => {
                assert!(
                    !proc.started_at.is_empty(),
                    "no start time to verify against"
                );
            }
            // Carries no process by design: there is nothing to
            // signal for a row nobody can read, nothing to signal
            // for a device, and — for a reverse route — nothing to
            // signal at all, since it lives in the adb server.
            CleanupAction::ShutdownSim { .. }
            | CleanupAction::CannotClose { .. }
            | CleanupAction::RestoreEnvironment { .. }
            | CleanupAction::RemoveReversePort { .. } => {}
        }
    }
}

#[test]
fn lease_json_roundtrips() {
    let lease = lease_with(vec![
        Resource::Booted { by_us: true },
        runner(),
        recording(),
    ]);
    let json = serde_json::to_string_pretty(&lease).expect("serialize");
    let back: Lease = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(lease, back);
    // Another process reads this shape — pin the field spelling.
    assert!(json.contains("\"deviceId\""));
    assert!(json.contains("\"startedAt\""));
    assert!(json.contains("\"byUs\""));
}
