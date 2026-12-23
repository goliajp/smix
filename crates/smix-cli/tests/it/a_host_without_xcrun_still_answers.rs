//! `status` and `sim list` on a host where no `xcrun` can be started.

/// A host with no `xcrun` at all, as Linux is: `status` and `sim list`
/// still answer, and list no simulator; on a Mac `sim list` says it did
/// not read them.
#[test]
fn a_host_without_xcrun_still_answers_status_and_sim_list() {
    let tools = ["lsof", "pgrep"];
    let status = super::status_spawns_nothing_per_process::run(
        &["status"],
        "no-xcrun-status",
        1,
        &tools,
        false,
    );
    assert!(
        status.out.status.success(),
        "{}",
        String::from_utf8_lossy(&status.out.stderr)
    );
    // the stand-ins on this PATH were asked, so smix ran with it
    assert_eq!(status.surveys(), (1, 1), "{:?}", status.spawned);

    let list = super::status_spawns_nothing_per_process::run(
        &["sim", "list", "--json"],
        "no-xcrun-list",
        1,
        &tools,
        false,
    );
    let said: serde_json::Value = serde_json::from_slice(&list.out.stdout).expect("json");
    if cfg!(target_os = "linux") {
        assert_eq!(list.out.status.code(), Some(0), "{said}");
        assert_eq!(
            said,
            serde_json::json!({ "devices": [], "ok": true }),
            "no simulator is listed"
        );
    } else {
        // on a Mac a listing that could not be read is not "no simulator"
        assert_eq!(list.out.status.code(), Some(1), "{said}");
        assert_eq!(said["ok"], false, "{said}");
        assert_eq!(said["cause"], "host", "{said}");
        assert!(
            said["message"]
                .as_str()
                .is_some_and(|m| m.contains("simulators are not in this list")),
            "{said}"
        );
        assert_eq!(said["devices"], serde_json::json!([]), "{said}");
    }
}
