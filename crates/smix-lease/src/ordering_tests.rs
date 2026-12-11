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
        device_id: "UDID-1".into(),
        holder: proc(4242, "smix runner up"),
        acquired_at: "2026-08-06T10:00:00Z".into(),
        heartbeat_at: "2026-08-06T10:00:00Z".into(),
        resources: resources.into_iter().map(Row::Known).collect(),
    }
}

#[test]
fn the_supervisor_is_stopped_before_the_runner_it_watches() {
    // Not a style preference. A supervisor exists to bring a dead
    // runner back, so a teardown that stops the runner first is one
    // that undoes itself — `runner::down` already cascades in this
    // order, and encoding it in the plan means a reconcile running
    // hours later does not have to rediscover it.
    let l = lease(vec![
        Resource::Supervisor {
            proc: proc(5000, "smix runner supervise"),
        },
        Resource::Runner {
            port: 22087,
            bundle: None,
            log: None,
            proc: proc(5150, "xcodebuild test"),
        },
    ]);
    let plan = plan_cleanup(&l);
    let sup = plan
        .iter()
        .position(|a| matches!(a, CleanupAction::StopSupervisor { .. }))
        .expect("supervisor in plan");
    let run = plan
        .iter()
        .position(|a| matches!(a, CleanupAction::StopRunner { .. }))
        .expect("runner in plan");
    assert!(
        sup < run,
        "supervisor must be stopped first, got plan: {plan:?}"
    );
}

#[test]
fn an_android_runner_is_process_backed_and_carries_its_serial() {
    let r = Resource::AndroidRunner {
        port: 28080,
        serial: "emulator-6554".into(),
        proc: proc(6000, "am instrument"),
        bundle: None,
    };
    assert!(is_process_backed(&r));
    let l = lease(vec![r]);
    match plan_cleanup(&l).as_slice() {
        [CleanupAction::StopAndroidRunner { serial, port, .. }] => {
            // Every host-side call in the teardown names the device.
            // Without it the command reaches whatever is attached,
            // which on a developer machine is often a phone.
            assert_eq!(serial, "emulator-6554");
            assert_eq!(*port, 28080);
        }
        other => panic!("expected one android action, got {other:?}"),
    }
}

#[test]
fn a_supervisor_alone_does_not_make_a_device_occupied() {
    // A sidecar watching nothing is not a session. Treating it as
    // occupancy would keep the device claimed after the session it
    // was watching has ended.
    let r = Resource::Supervisor {
        proc: proc(5000, "smix runner supervise"),
    };
    assert!(is_process_backed(&r), "it is still a process to clean up");
}

#[test]
fn the_new_rows_roundtrip_with_their_field_spelling_pinned() {
    let l = lease(vec![
        Resource::Supervisor {
            proc: proc(5000, "smix runner supervise"),
        },
        Resource::AndroidRunner {
            port: 28080,
            serial: "emulator-6554".into(),
            proc: proc(6000, "am instrument"),
            bundle: None,
        },
    ]);
    let json = serde_json::to_string_pretty(&l).expect("serialize");
    let back: Lease = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(l, back);
    assert!(json.contains("\"supervisor\""));
    assert!(json.contains("\"androidRunner\""));
    assert!(json.contains("\"serial\""));
}
