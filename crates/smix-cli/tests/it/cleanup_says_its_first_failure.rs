//! `cleanup --owner` and `cleanup --orphans` that could not close
//! everything say the cause of the first thing they could not close, as
//! every command that fails for several reasons does. They said `unknown`
//! for any of them.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::status_answers_for_one_device::Machine;

const UNREADABLE: &str = "00000000-0000-4000-8000-00000000C1E5";

#[test]
fn a_ledger_cleanup_could_not_read_is_the_hosts() {
    let machine = Machine::new();
    std::fs::write(machine.ledger_path(UNREADABLE), "{ not a ledger").expect("write");
    let out = machine.smix(&["cleanup", "--owner", "a-task", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "cleanup");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(
        said["message"],
        "a-task: 1 resource(s) could not be closed; each is listed in steps \
         with its own cause and words",
        "{said}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let line = stderr
        .lines()
        .find(|l| l.starts_with(&format!("{UNREADABLE}: its ledger could not be read")))
        .unwrap_or_else(|| panic!("the ledger's line is not on stderr: {stderr}"));
    let step = serde_json::json!([{ "step": "ledger", "cause": "host", "message": line }]);
    assert_eq!(said["steps"], step, "{said}");
}

#[test]
fn a_ledger_cleanup_orphans_could_not_read_is_the_hosts() {
    let machine = Machine::new();
    std::fs::write(machine.ledger_path(UNREADABLE), "{ not a ledger").expect("write");
    let out = machine.smix(&["cleanup", "--orphans", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "cleanup --orphans");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    // once for the settings, once for the devices left behind
    assert_eq!(
        said["why"], "2 thing(s) could not be closed or put back; each is said above",
        "{said}"
    );
}
