//! `record start` whose recorder ends before it is written into the
//! device's ledger, and `sim lock` whose lock button cannot be pressed,
//! say whose failure it is.
//!
//! Both printed `cause: "unknown"`: the recorder's end reached the command
//! as a sentence inside an exit of `io recordVideo`, and the lock button's
//! reason as a sentence inside an exit of `lock`.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};

/// `out` exited 1 with a result that is not ok; the result.
fn failed(out: &std::process::Output, what: &str) -> serde_json::Value {
    assert_eq!(out.status.code(), Some(1), "{what}: {}", text(out));
    let said = object(out, what);
    assert_eq!(said["ok"], false, "{what}: {said}");
    said
}

/// The recorder, a process of this machine, ended before the ledger could
/// name it: the machine's, as the same end is judged where the command
/// hands the holder role to the recorder.
#[test]
fn a_recorder_that_ends_before_the_ledger_names_it_is_the_machine_s() {
    let host = Host::new("record-start-ends");
    // the simulator is on: one that is off is refused before any recorder
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    host.xcrun(&format!(
        "simctl\\ io*recordVideo*) exit 1;;\n{}",
        simulator(&host)
    ));
    let output = host.at("run.mp4");
    let out = host.run(&[
        "record", "start", "--device", SIMULATOR, "--output", &output, "--json",
    ]);
    let said = failed(&out, "smix record start");
    assert_eq!(said["cause"], "host", "{said}");
    let message = said["message"].as_str().expect("a sentence");
    let words = with_its_pid_as_a_hash(message);
    assert_eq!(
        words,
        "io recordVideo exited -1 (0ms): recording started but could not be written to the \
         ledger (pid # exited before it could be recorded in the ledger); stopped it again \
         rather than leave one nobody finds",
        "{said}"
    );
}

/// The message with its one pid written as `#`.
fn with_its_pid_as_a_hash(message: &str) -> String {
    let start = message.find("(pid ").expect("the sentence names a pid") + "(pid ".len();
    let end = start
        + message[start..]
            .find(' ')
            .expect("the pid is followed by words");
    assert!(
        message[start..end].bytes().all(|b| b.is_ascii_digit()),
        "{message}"
    );
    format!("{}#{}", &message[..start], &message[end..])
}

/// The lock button needs SimulatorKit, which a machine without macOS does
/// not have: this machine's.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_lock_button_this_machine_cannot_press_is_the_machine_s() {
    let host = Host::new("lock-no-simulatorkit");
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    host.xcrun(&format!(
        "simctl\\ spawn*notifyutil*) echo 'com.apple.springboard.lockstate 0'; exit 0;;\n{}",
        simulator(&host)
    ));
    let out = host.run(&["sim", "lock", "--device", SIMULATOR, "--json"]);
    let said = failed(&out, "smix sim lock");
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(
        said["message"], "lock exited 1 (0ms): a simulator's lock button needs macOS",
        "{said}"
    );
}
