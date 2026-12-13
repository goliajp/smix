use super::*;
use smix_lease::scope::{DEFAULT_IDLE_SECS, Granted, Request, ScopeDir};
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn a_scope_acquired_while_enumerating_protects_an_orphan() {
    protects_an_orphan_during_inventory("devices -l");
}

#[test]
fn a_scope_acquired_in_the_blocking_stop_inventory_protects_an_orphan() {
    protects_an_orphan_during_inventory("devices");
}

fn protects_an_orphan_during_inventory(inventory: &str) {
    let host = Host::new("scope-orphan-enumeration");
    declare_scope(&host, BLOCKED);
    let waiting = host.at("inventory-waiting");
    let acquired = host.at("scope-acquired");
    let listed = host.at("long-inventory-seen");
    emulators(
        &host,
        &format!(
            "if [ \"$*\" = 'devices -l' ]; then touch '{listed}'; fi; \
             if [ -e '{listed}' ] && [ \"$*\" = '{inventory}' ]; then \
             touch '{waiting}'; for turn in $(seq 1 200); do \
             [ -e '{acquired}' ] && break; sleep .05; done; \
             [ -e '{acquired}' ] || exit 64; fi"
        ),
    );
    let old = Some("2026-01-01T00:00:00+00:00");
    booted(&host, BLOCKED, None, old);
    booted(&host, FREE, None, old);

    let mut child = host
        .command(&["cleanup", "--orphans", "--json"])
        .env("SMIX_LEASE_HOLDER", OUTSIDER)
        .env("SMIX_IDLE_DEVICE_SECS", "900")
        .env_remove("SMIX_OWNER")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the cleanup with stand-ins");
    let until = Instant::now() + Duration::from_secs(5);
    while !Path::new(&waiting).exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    if !Path::new(&waiting).exists() {
        let _ = child.kill();
        let out = child.wait_with_output().expect("reap the test cleanup");
        panic!(
            "fake inventory was not reached: {} ({:?})",
            text(&out),
            host.asked()
        );
    }
    let request = Request {
        holder: HOLDER.into(),
        wait: false,
        idle_secs: DEFAULT_IDLE_SECS,
        until: None,
        pid: None,
        asking: store::identify_self(),
    };
    let take = ScopeDir::at(host.machine.join("scopes")).update_declared("cleaning", |scope| {
        scope.acquire(&request, chrono::Utc::now())
    });
    std::fs::write(&acquired, "\n").expect("release the waiting inventory");
    let out = child.wait_with_output().expect("read the cleanup answer");
    assert_eq!(
        take.expect("read the scope").expect("claim it"),
        Granted::Held
    );
    checked(&out, 0);
    scope_reason(&text(&out), BLOCKED);
    let calls = host.asked();
    let first = |args| calls.iter().position(|call| call == args).expect(args);
    assert!(first("devices -l") < first("devices"), "{calls:?}");
    assert_eq!(killed(&host), [format!("-s {FREE} emu kill")]);
    assert!(ledger(&host, BLOCKED).is_some());
    assert!(ledger(&host, FREE).is_none());
}
