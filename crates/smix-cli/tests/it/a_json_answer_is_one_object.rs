//! What `--json` prints is one object on every path a script can reach.
//!
//! `lease history --json` compiled while handing a list to the printer and
//! died when run; a flow that never reached a step printed nothing, so a
//! batch of three could answer with two objects and no way to tell which
//! flow was missing.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use smix_lease::store::LeaseDir;
use smix_lease::vanish::{self, Vanished};

pub(super) fn object(out: &std::process::Output, what: &str) -> serde_json::Value {
    let said: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("`{what}` did not print one JSON value ({e}): {}", text(out)));
    assert!(said.is_object(), "`{what}` printed no object: {said}");
    said
}

fn departure() -> Vanished {
    Vanished {
        noticed_at: "2026-12-09T10:00:00Z".into(),
        device_id: "emulator-5998".into(),
        avd: Some("made-up-avd".into()),
        slot_now: None,
        holder: smix_lease::ProcIdentity {
            pid: 4_000_000,
            started_at: "Wed Dec  9 09:00:00 2026".into(),
            cmd: "smix sim boot --device made-up-avd".into(),
        },
        holder_alive: false,
        acquired_at: "2026-12-09T09:00:00Z".into(),
        last_heartbeat: "2026-12-09T09:30:00Z".into(),
        booted_by_smix: true,
        console_log: None,
        console_tail: Vec::new(),
        noticed_by: "smix status".into(),
    }
}

#[test]
fn lease_history_prints_its_departures_in_an_object() {
    let m = machine("json-lease-history");
    let ask = || {
        let out = smix(&m, &["lease", "history", "--json"])
            .output()
            .expect("smix runs");
        assert!(out.status.success(), "{}", text(&out));
        object(&out, "smix lease history --json")
    };
    let empty = ask();
    assert_eq!(
        empty,
        serde_json::json!({ "ok": true, "departures": [] }),
        "a machine nothing has left"
    );

    let kept = departure();
    let leases = LeaseDir::at(m.join("leases"));
    assert!(vanish::record(&leases, &kept).expect("the machine dir is writable"));
    let one = ask();
    assert_eq!(one["ok"], true, "{one}");
    let rows = one["departures"]
        .as_array()
        .unwrap_or_else(|| panic!("no `departures` array: {one}"));
    assert_eq!(rows.len(), 1, "{one}");
    assert_eq!(rows[0]["deviceId"], kept.device_id.as_str(), "{one}");
    assert_eq!(rows[0]["avd"], "made-up-avd", "{one}");
    assert_eq!(rows[0]["bootedBySmix"], true, "{one}");
    assert_eq!(rows[0]["consoleLog"], serde_json::Value::Null, "{one}");
    std::fs::remove_dir_all(&m).unwrap();
}
