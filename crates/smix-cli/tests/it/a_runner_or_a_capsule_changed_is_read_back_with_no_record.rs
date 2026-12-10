//! `capsule down` where its records do not settle what happened: no
//! record to compare a typed port against, and a recorded runner that
//! still answers after the down. Every port is one this test bound.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_runner_or_a_capsule_changed_is_read_back::{a_capsule, a_runner_that_hangs_up};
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
