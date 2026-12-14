//! A runner that took a request and closed the connection without
//! answering it stopped mid-request: the command exits 6, as for a port
//! no runner answered on. Measured on an Android emulator by killing the
//! runner during `smix tap`: the runs whose request reached the runner
//! before it died got no answer and exited 1, with the sentence "the
//! request was sent and no answer came back". The code is read from the
//! runner client's error, never from that sentence.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{BUTTON, android_runner, android_screen, button};
use super::plain_runner::Answer;

/// The code for a runner that is not there to answer.
const NO_RUNNER: i32 = 6;

#[test]
fn a_tap_the_runner_hung_up_on_is_exit_6_with_the_sentence_that_says_so() {
    let m = machine("hung-up-tap");
    let (port, asked) = android_runner(&[
        ("/tree", android_screen(serde_json::json!([button()]))),
        ("/tap-at-norm-coord", Answer::new("200 OK", "").hangs_up()),
    ]);
    let port = port.to_string();
    let target = format!("id:{BUTTON}");
    let line = [
        "tap",
        &target,
        "--platform",
        "android",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(&m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    let what = format!("smix {}", line.join(" "));
    // the runner answered before it hung up: the client met a runner that
    // was there, not a port nothing ever answered on
    let methods = asked.methods();
    assert!(
        methods.iter().any(|m| m == "GET /tree"),
        "the runner answered nothing before the tap: {methods:?}"
    );
    assert_eq!(
        methods
            .iter()
            .filter(|m| *m == "POST /tap-at-norm-coord")
            .count(),
        1,
        "the tap went out once and was not sent again: {methods:?}"
    );
    assert_eq!(
        out.status.code(),
        Some(NO_RUNNER),
        "`{what}`: the runner hung up on the tap: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["code"], "DRIVER_ERROR", "{said}");
    let message = said["message"].as_str().expect("a sentence");
    assert!(
        message.contains("the request was sent and no answer came back"),
        "{said}"
    );
    assert!(
        !message.contains(smix_runner_client::NEVER_ANSWERED),
        "a runner that answered is not said never to have: {said}"
    );
    // a connection closed with no answer does not say whose failure it is
    assert_eq!(said["cause"], "unknown", "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}
