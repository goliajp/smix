//! `capsule down` that did not finish says whose failure it is by its
//! first failed step, and lists every failed step with its own cause and
//! its own sentence, so a later step's cause is not lost.

use super::a_capsule_failure_says_whose_it_is::{
    a_capsule_capturing_at, down, with_a_capsule_recorded,
};
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_runner_failure_says_whose_it_is::{SIMULATOR, leases};
use super::a_scope_is_taken_in_turn::text;

const UNFINISHED: &str = "capsule down did not finish, its record is kept: ";
const NO_HTTP: &str = "capture: only http:// supported, got ftp://made-up/api/capture/stop";
const REFUSED: &str = "the stand-in simctl refuses to shut it down";

/// The simulator's ledger says smix booted it, and the process that wrote
/// it is gone: `capsule down` may shut it down.
fn booted_by_smix_and_left(host: &Host) {
    let leases = leases(host);
    smix_lease::store::record_boot(&leases, SIMULATOR, true).expect("record the boot");
    let mut lease = smix_lease::store::read(&leases, SIMULATOR)
        .expect("the ledger reads")
        .expect("the ledger is there");
    lease.holder.started_at = "a process that is gone".into();
    // the boot the capsule's record names as its own
    lease.acquired_at = "2026-01-01T00:00:00Z".into();
    smix_lease::store::write(&leases, &lease).expect("write the ledger");
}

#[test]
fn a_capsule_down_with_two_failed_steps_keeps_each_step_s_cause() {
    let record = a_capsule_capturing_at(22974, "ftp://made-up");
    let host = with_a_capsule_recorded("capsule-down-two-steps", record.as_bytes());
    booted_by_smix_and_left(&host);
    host.xcrun(&format!(
        "simctl\\ list\\ devices*) echo '{{\"devices\":{{}}}}';;\n\
         simctl\\ shutdown*) echo '{REFUSED}' >&2; exit 3;;"
    ));
    let out = down(&host, "sim-a");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "capsule down");
    assert_eq!(said["ok"], false, "{said}");
    // the object's cause is the first failed step's: the capture endpoint
    // the capsule was brought up with is no http address
    assert_eq!(said["cause"], "flow", "{said}");
    let steps = said["steps"].as_array();
    assert_eq!(
        steps.map(Vec::len),
        Some(2),
        "two failed steps listed: {said}"
    );
    let steps = steps.expect("listed");
    let (capture, shutdown) = (&steps[0], &steps[1]);
    assert_eq!(capture["step"], "capture", "{said}");
    assert_eq!(capture["cause"], "flow", "{said}");
    assert_eq!(capture["message"], NO_HTTP, "{said}");
    // simctl refused with words smix has no type for
    assert_eq!(shutdown["step"], "shutdown", "{said}");
    assert_eq!(shutdown["cause"], "unknown", "{said}");
    let shutdown_said = shutdown["message"]
        .as_str()
        .expect("the shutdown's sentence");
    assert!(shutdown_said.starts_with("shutdown: "), "{said}");
    assert!(shutdown_said.contains(REFUSED), "{said}");
    let message = format!("{UNFINISHED}{NO_HTTP}; {shutdown_said}");
    assert_eq!(said["message"], message.as_str(), "{said}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(&format!("error: {message}")), "{stderr}");
}
