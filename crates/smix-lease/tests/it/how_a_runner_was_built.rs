//! The row that says how a physical device's runner was signed is read
//! back as it was written, and its wire form is the one other readers of
//! the ledger file see.

use smix_lease::store::{self, LeaseDir};
use smix_lease::{Resource, Row};

const PHONE: &str = "00008999-000A11C0FFEE007E";

fn rows(d: &LeaseDir) -> Vec<Row> {
    store::read(d, PHONE)
        .expect("read")
        .map(|l| l.resources)
        .unwrap_or_default()
}

#[test]
fn the_build_row_is_written_under_its_own_kind_and_read_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = LeaseDir::at(dir.path().join("leases"));
    let built = Resource::RunnerBuild {
        team: "ZZTEAM0002".into(),
        bundle_prefix: Some("com.example.team".into()),
    };
    store::add_resource(&d, PHONE, built.clone()).expect("record");
    assert_eq!(rows(&d), [Row::Known(built.clone())]);
    assert_eq!(
        serde_json::to_value(&built).expect("serialize"),
        serde_json::json!({
            "kind": "runnerBuild",
            "team": "ZZTEAM0002",
            "bundlePrefix": "com.example.team",
        })
    );

    // a second build of the same device replaces what the first said
    let rebuilt = Resource::RunnerBuild {
        team: "ZZTEAM0003".into(),
        bundle_prefix: None,
    };
    store::add_resource(&d, PHONE, rebuilt.clone()).expect("record again");
    assert_eq!(rows(&d), [Row::Known(rebuilt.clone())]);
    assert_eq!(
        serde_json::to_value(&rebuilt).expect("serialize"),
        serde_json::json!({ "kind": "runnerBuild", "team": "ZZTEAM0003" }),
        "a build under the project's ids writes no prefix"
    );
    let read: Resource =
        serde_json::from_value(serde_json::json!({ "kind": "runnerBuild", "team": "ZZTEAM0003" }))
            .expect("a row with no prefix reads");
    assert_eq!(read, rebuilt);
}
