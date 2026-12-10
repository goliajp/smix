//! `runner down` on a recorded runner whose port still answers `/health`
//! after the stop does not exit 0.
//!
//! The command's read-back afterwards reports what it read and judges
//! nothing; the failure rests on the teardown's own question to the port.
//! The runner here is a stand-in on a port this test bound, recorded in a
//! machine directory of the test's own with a process that has ended, so
//! nothing is signalled.

use super::a_json_answer_is_one_object::object;
use super::a_runner_or_a_capsule_changed_is_read_back::a_runner_that_hangs_up;
use super::a_scope_is_taken_in_turn::{smix, text};
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;

const STOPPED: &str = "0D0D0D0D-1111-2222-3333-444444444444";

#[test]
fn a_recorded_runner_that_still_answers_after_its_stop_is_a_failed_down() {
    let (m, _) = a_workspace("down-still-answers");
    let (port, asked) = a_runner_that_hangs_up();
    let leases = LeaseDir::at(m.join("leases"));
    let launcher = a_process_that_has_ended();
    smix_lease::store::add_resource(
        &leases,
        STOPPED,
        Resource::Runner {
            port,
            proc: launcher.clone(),
            bundle: None,
            log: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, STOPPED, launcher).expect("name its holder");

    let port_text = port.to_string();
    let mut c = smix(
        &m,
        &["runner", "down", "--runner-port", &port_text, "--json"],
    );
    c.env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .current_dir(&*m);
    let out = c.output().expect("smix runs");
    let said = text(&out);

    // the recorded runner was walked: its row is gone from the ledger
    assert!(
        smix_lease::store::read(&leases, STOPPED)
            .expect("the ledger reads")
            .is_none_or(|ledger| ledger.resources.is_empty()),
        "the recorded runner was not taken down: {said}"
    );
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert_eq!(out.status.code(), Some(1), "{said}");
    let result = object(&out, "smix runner down --json");
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(result["cause"], "host", "{result}");
    assert_eq!(
        result["device"],
        serde_json::json!({ "id": STOPPED, "kind": "simulator" }),
        "{result}"
    );
    assert_eq!(result["verified"], false, "{result}");
    assert_eq!(result["after"]["answers"], true, "{result}");
    assert_eq!(result["after"]["recorded"], false, "{result}");
    assert!(
        result["why"].as_str().is_some_and(
            |why| why.contains(&format!("port {port} still answers /health after teardown"))
        ),
        "{result}"
    );
    let asked = asked.lock().expect("the request log").clone();
    assert!(
        asked.iter().all(|a| a == "GET /health") && !asked.is_empty(),
        "the stand-in was sent more than a question, or nothing: {asked:?}"
    );
}
