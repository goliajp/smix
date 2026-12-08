use super::*;

#[test]
fn a_ledger_holding_only_a_boot_is_a_free_device_not_an_orphan() {
    // Regression: `smix sim boot` exits as soon as the device is up.
    // Judging its ledger as abandoned made the next command shut the
    // device down — undoing what had just been asked for.
    let lease = Lease {
        device_id: "UDID-1".into(),
        holder: ProcIdentity {
            pid: 0,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "smix sim boot --device UDID-1".into(),
        },
        acquired_at: "2026-08-06T10:00:00Z".into(),
        heartbeat_at: "2026-08-06T10:00:00Z".into(),
        resources: vec![Row::Known(Resource::Booted { by_us: true })],
    };
    let facts = Facts {
        existing: Some(Held {
            lease,
            holder: HolderProbe {
                pid_exists: false,
                identity_matches: false,
            },
            any_resource_alive: false,
        }),
        now: "2026-08-06T10:00:30Z".into(),
        self_pid: 9000,
    };
    assert_eq!(assess(&facts), Admission::Granted);
}

#[test]
fn a_boot_plus_a_dead_runner_is_still_an_orphan() {
    // The distinction is the process-backed row, not the boot.
    let lease = Lease {
        device_id: "UDID-1".into(),
        holder: ProcIdentity {
            pid: 0,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "smix run x.yaml".into(),
        },
        acquired_at: "2026-08-06T10:00:00Z".into(),
        heartbeat_at: "2026-08-06T10:00:00Z".into(),
        resources: vec![
            Row::Known(Resource::Booted { by_us: true }),
            Row::Known(Resource::Runner {
                port: 1,
                bundle: None,
                log: None,
                proc: ProcIdentity {
                    pid: 0,
                    started_at: "Thu Aug  6 10:00:05 2026".into(),
                    cmd: "xcodebuild".into(),
                },
            }),
        ],
    };
    let facts = Facts {
        existing: Some(Held {
            lease,
            holder: HolderProbe {
                pid_exists: false,
                identity_matches: false,
            },
            any_resource_alive: false,
        }),
        now: "2026-08-06T10:00:30Z".into(),
        self_pid: 9000,
    };
    match assess(&facts) {
        Admission::Reclaimable { cleanup, .. } => {
            assert_eq!(cleanup.len(), 2, "the runner and the boot are both owed");
        }
        other => panic!("expected Reclaimable, got {other:?}"),
    }
}
