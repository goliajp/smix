use super::*;

fn proc(pid: u32, cmd: &str) -> ProcIdentity {
    ProcIdentity {
        pid,
        started_at: "Thu Aug  6 10:00:00 2026".into(),
        cmd: cmd.into(),
    }
}

fn lease(resources: Vec<Resource>) -> Lease {
    Lease {
        device_id: "00008120-001410C11A42201E".into(),
        holder: proc(4242, "smix runner up"),
        acquired_at: "2026-08-06T10:00:00Z".into(),
        heartbeat_at: "2026-08-06T10:00:00Z".into(),
        resources: resources.into_iter().map(Row::Known).collect(),
    }
}

fn reverse_row(device_port: u16, host_port: u16) -> Resource {
    Resource::ReversePort {
        device_port,
        host_port,
        serial: "emulator-6554".into(),
    }
}

/// Mirror of the forwarder's reason: the app's last requests are
/// still travelling through this route while the runner shuts down.
#[test]
fn a_reverse_route_is_closed_after_the_runner_it_served() {
    let lease = lease(vec![
        reverse_row(8080, 8080),
        Resource::AndroidRunner {
            port: 22087,
            serial: "emulator-6554".into(),
            proc: proc(5150, "am instrument"),
            bundle: None,
        },
    ]);
    let plan = plan_cleanup(&lease);
    let runner_at = plan
        .iter()
        .position(|a| matches!(a, CleanupAction::StopAndroidRunner { .. }))
        .expect("the runner is in the plan");
    let route_at = plan
        .iter()
        .position(|a| matches!(a, CleanupAction::RemoveReversePort { .. }))
        .expect("the route is in the plan");
    assert!(
        runner_at < route_at,
        "pulling the route first turns a clean teardown into a connection error: {plan:?}"
    );
}

/// The device port is what identifies a route, and a device may
/// have several open at once — so the plan closes each one it was
/// told about, by its own port.
#[test]
fn every_open_route_is_in_the_plan_by_its_device_port() {
    let lease = lease(vec![reverse_row(8080, 8080), reverse_row(3000, 3001)]);
    let ports: Vec<u16> = plan_cleanup(&lease)
        .iter()
        .filter_map(|a| match a {
            CleanupAction::RemoveReversePort { device_port, .. } => Some(*device_port),
            _ => None,
        })
        .collect();
    assert_eq!(ports.len(), 2, "both routes owe a close");
    assert!(ports.contains(&8080) && ports.contains(&3000), "{ports:?}");
}

fn full_session() -> Lease {
    lease(vec![
        Resource::PortForward {
            local_port: 22087,
            device_port: 22087,
            proc: proc(7000, "smix forward"),
        },
        Resource::Supervisor {
            proc: proc(5000, "smix runner supervise"),
        },
        Resource::Runner {
            port: 22087,
            bundle: None,
            log: None,
            proc: proc(5150, "xcodebuild test"),
        },
    ])
}

#[test]
fn the_pipe_is_pulled_after_the_runner_it_serves() {
    // The mirror image of the supervisor rule. A runner's closing
    // requests still travel through the forwarder; pulling it first
    // turns an orderly teardown into a connection error that reads
    // like the runner misbehaved.
    let plan = plan_cleanup(&full_session());
    let fwd = plan
        .iter()
        .position(|a| matches!(a, CleanupAction::StopPortForward { .. }))
        .expect("forward in plan");
    let run = plan
        .iter()
        .position(|a| matches!(a, CleanupAction::StopRunner { .. }))
        .expect("runner in plan");
    assert!(fwd > run, "forward must go last, got plan: {plan:?}");
}

#[test]
fn a_full_session_tears_down_supervisor_then_runner_then_pipe() {
    // Three rules meeting in one plan, each for its own reason.
    let plan = plan_cleanup(&full_session());
    let kinds: Vec<&str> = plan
        .iter()
        .map(|a| match a {
            CleanupAction::StopSupervisor { .. } => "supervisor",
            CleanupAction::StopRunner { .. } => "runner",
            CleanupAction::StopPortForward { .. } => "forward",
            CleanupAction::StopRecording { .. } => "recording",
            CleanupAction::StopAndroidRunner { .. } => "android",
            CleanupAction::ShutdownSim { .. } => "shutdown",
            CleanupAction::CannotClose { .. } => "unnamed",
            CleanupAction::RemoveReversePort { .. } => "reverse",
            CleanupAction::RestoreEnvironment { .. } => "environment",
        })
        .collect();
    assert_eq!(kinds, vec!["supervisor", "runner", "forward"]);
}

#[test]
fn a_forwarder_is_something_to_clean_up_but_not_occupancy() {
    // Same reasoning as a recording: a pipe nobody is talking
    // through does not make a device busy. Counting it would leave
    // an abandoned forwarder running forever, since nothing would
    // ever judge the ledger reclaimable.
    let r = Resource::PortForward {
        local_port: 22087,
        device_port: 22087,
        proc: proc(7000, "smix forward"),
    };
    assert!(is_process_backed(&r), "it is still a process to close");
}

#[test]
fn the_row_roundtrips_with_its_spelling_pinned() {
    let l = lease(vec![Resource::PortForward {
        local_port: 22087,
        device_port: 22087,
        proc: proc(7000, "smix forward"),
    }]);
    let json = serde_json::to_string(&l).expect("serialize");
    assert!(json.contains("\"portForward\""), "got: {json}");
    assert!(json.contains("\"localPort\""), "got: {json}");
    assert!(json.contains("\"devicePort\""), "got: {json}");
    assert_eq!(serde_json::from_str::<Lease>(&json).expect("parse"), l);
}
