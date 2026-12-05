use super::*;

fn lease(resources: Vec<Resource>) -> Lease {
    Lease {
        device_id: "UDID-1".into(),
        holder: ProcIdentity {
            pid: 1,
            started_at: "Thu Aug  6 10:00:00 2026".into(),
            cmd: "smix".into(),
        },
        acquired_at: "2026-08-06T10:00:00Z".into(),
        heartbeat_at: "2026-08-06T10:00:00Z".into(),
        resources: resources.into_iter().map(Row::Known).collect(),
    }
}

#[test]
fn a_device_with_no_ledger_is_not_ours_to_shut_down() {
    // The case that took away somebody's dev server: registered,
    // booted by them, swept by us.
    assert!(!may_shut_down(None));
}

#[test]
fn a_device_we_found_already_up_is_not_ours_either() {
    let l = lease(vec![Resource::Booted { by_us: false }]);
    assert!(!may_shut_down(Some(&l)));
}

#[test]
fn a_device_we_booted_is_ours() {
    let l = lease(vec![Resource::Booted { by_us: true }]);
    assert!(may_shut_down(Some(&l)));
}

#[test]
fn a_ledger_without_a_boot_row_says_nothing_about_entitlement() {
    // We have a runner on it, but somebody else turned it on.
    let l = lease(vec![Resource::Runner {
        port: 22087,
        bundle: None,
        log: None,
        proc: ProcIdentity {
            pid: 2,
            started_at: "Thu Aug  6 10:00:05 2026".into(),
            cmd: "xcodebuild".into(),
        },
    }]);
    assert!(!may_shut_down(Some(&l)));
}
