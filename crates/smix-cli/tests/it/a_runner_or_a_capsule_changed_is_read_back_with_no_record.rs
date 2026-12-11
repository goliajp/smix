//! `capsule down` where its records do not settle what happened: no
//! record to compare a typed port against, and a recorded runner that
//! still answers after the down. Every port is one this test bound.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_runner_or_a_capsule_changed_is_read_back::{
    a_capsule, a_runner_that_hangs_up, an_old_record,
};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};

/// With neither the store nor an old file recording a capsule, a typed
/// `--runner-port` has nothing to be compared against: the command says
/// so, and the port is not dialled.
#[test]
fn a_typed_port_with_no_record_to_compare_against_is_said() {
    let host = Host::new("capsule-down-no-record");
    host.xcrun(&simulator(&host));
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
    let (port, asked) = a_runner_that_hangs_up();
    let typed = port.to_string();
    let out = host
        .command(&[
            "capsule",
            "down",
            "--device",
            SIMULATOR,
            "--runner-port",
            &typed,
        ])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let note = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        note.contains(&format!(
            "--runner-port {port} was not used: no capsule is recorded for {SIMULATOR}"
        )),
        "the typed port went unmentioned: {note}"
    );
    let asked = asked.lock().expect("the request log").clone();
    assert!(
        asked.is_empty(),
        "a port with no record was dialled: {asked:?}"
    );
}

/// A recorded capsule whose runner still answers `/health` after the
/// down was not taken down, whatever the steps before said.
#[test]
fn a_recorded_runner_that_still_answers_after_the_down_is_not_exit_0() {
    let host = Host::new("capsule-down-still-answers");
    host.xcrun(&simulator(&host));
    let (port, _) = a_runner_that_hangs_up();
    a_capsule(&host, port);
    let out = host
        .command(&["capsule", "down", "--device", SIMULATOR, "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_ne!(
        out.status.code(),
        Some(0),
        "a runner that still answers was taken for down: {}",
        text(&out)
    );
    let said = object(&out, "smix capsule down");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let message = said["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(&format!("port {port} still answers /health")),
        "{said}"
    );
    assert!(message.contains("its record is kept"), "{said}");
}

/// An old capsule file that does not read stops `capsule down` before
/// anything is asked or stopped, the capsule in the store included: the
/// failure is the host's and names the file.
#[test]
fn an_old_file_that_does_not_read_stops_the_down_before_anything_is_stopped() {
    let host = Host::new("capsule-down-old-unreadable");
    host.xcrun(&simulator(&host));
    let (port, asked) = a_runner_that_hangs_up();
    a_capsule(&host, port);
    let record = an_old_record(&host, port);
    std::fs::write(&record, "not a capsule").expect("the temp dir is writable");
    let out = host
        .command(&["capsule", "down", "--device", SIMULATOR, "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix capsule down");
    assert_eq!(said["cause"], "host", "{said}");
    let message = said["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(&format!(".smix/capsule/{SIMULATOR}.state.json")),
        "{said}"
    );
    let asked = asked.lock().expect("the request log").clone();
    assert!(
        asked.is_empty(),
        "the store's capsule was taken down: {asked:?}"
    );
    assert!(record.exists(), "the old file was removed");
}

/// The path of an old file that is not UTF-8 is named in `oldRecord` the
/// way the text line shows it. Only Linux lets a test make such a name.
#[cfg(target_os = "linux")]
#[test]
fn an_old_file_whose_path_is_not_utf8_is_still_named() {
    use std::os::unix::ffi::OsStrExt;
    let host = Host::new("capsule-down-old-not-utf8");
    host.xcrun(&simulator(&host));
    let workspace = host
        .dir
        .path()
        .join(std::ffi::OsStr::from_bytes(b"work\xff"));
    let record = workspace
        .join(".smix/capsule")
        .join(format!("{SIMULATOR}.state.json"));
    std::fs::create_dir_all(record.parent().expect("a parent")).expect("the temp dir is writable");
    let (_, free) = super::host_state_is_read_back::a_workspace("capsule-down-old-not-utf8-port");
    std::fs::write(
        &record,
        serde_json::json!({
            "mode": "hard", "udid": SIMULATOR, "started_at": "2026-07-01T10:00:00+00:00",
            "runner_port": free.port(), "capture_endpoint": "http://127.0.0.1:9",
            "window_was_on_screen": false, "no_capture": true,
        })
        .to_string(),
    )
    .expect("the temp dir is writable");
    let out = host
        .command(&["capsule", "down", "--device", SIMULATOR, "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .env("SMIX_WORKSPACE", &workspace)
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "smix capsule down");
    assert_eq!(said["oldRecord"], record.display().to_string(), "{said}");
}
